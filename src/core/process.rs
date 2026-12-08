//! Win32 行程記憶體存取與 PE 區段解析。
//!
//! 完全不用外部 crate 做 Win32 存取，直接 FFI `kernel32`。
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::time::Duration;

pub const PROC_NAME: &str = "prospi-Win64-Shipping.exe";

/// 模組大小無法從 Toolhelp 取得時的保底跨度（1 GB）。
/// 2026-11-12 主程式 `SizeOfImage = 0x3365B000`（~822 MB），舊版 `0x3000_0000`（768 MB）已不足。
pub const DEFAULT_MODULE_SPAN: usize = 0x4000_0000;

// ─────────────────────────────────────────────── Win32 FFI

type HANDLE = *mut c_void;
type BOOL = i32;

const TH32CS_SNAPPROCESS: u32 = 0x2;
const TH32CS_SNAPMODULE: u32 = 0x8;
const TH32CS_SNAPMODULE32: u32 = 0x10;
const MEM_COMMIT: u32 = 0x1000;
const MEM_PRIVATE: u32 = 0x20000;
const PROCESS_QUERY_INFORMATION: u32 = 0x400;
const PROCESS_VM_READ: u32 = 0x10;
const PROCESS_VM_WRITE: u32 = 0x20;
const PROCESS_VM_OPERATION: u32 = 0x8;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct MEMORY_BASIC_INFORMATION {
    BaseAddress: usize,
    AllocationBase: usize,
    AllocationProtect: u32,
    __a1: u32,
    RegionSize: usize,
    State: u32,
    Protect: u32,
    Type: u32,
    __a2: u32,
}

#[repr(C)]
struct PROCESSENTRY32W {
    dwSize: u32,
    cntUsage: u32,
    th32ProcessID: u32,
    th32DefaultHeapID: usize,
    th32ModuleID: u32,
    cntThreads: u32,
    th32ParentProcessID: u32,
    pcPriClassBase: i32,
    dwFlags: u32,
    szExeFile: [u16; 260],
}

#[repr(C)]
struct MODULEENTRY32W {
    dwSize: u32,
    th32ModuleID: u32,
    th32ProcessID: u32,
    GlblcntUsage: u32,
    ProccntUsage: u32,
    modBaseAddr: usize,
    modBaseSize: u32,
    hModule: usize,
    szModule: [u16; 256],
    szExePath: [u16; 260],
}

extern "system" {
    fn CreateToolhelp32Snapshot(f: u32, pid: u32) -> HANDLE;
    fn Process32FirstW(h: HANDLE, e: *mut PROCESSENTRY32W) -> BOOL;
    fn Process32NextW(h: HANDLE, e: *mut PROCESSENTRY32W) -> BOOL;
    fn Module32FirstW(h: HANDLE, e: *mut MODULEENTRY32W) -> BOOL;
    fn Module32NextW(h: HANDLE, e: *mut MODULEENTRY32W) -> BOOL;
    fn OpenProcess(a: u32, i: BOOL, pid: u32) -> HANDLE;
    fn CloseHandle(h: HANDLE) -> BOOL;
    fn VirtualQueryEx(
        h: HANDLE,
        a: *const c_void,
        b: *mut MEMORY_BASIC_INFORMATION,
        l: usize,
    ) -> usize;
    fn ReadProcessMemory(
        h: HANDLE,
        a: *const c_void,
        b: *mut c_void,
        s: usize,
        r: *mut usize,
    ) -> BOOL;
    fn WriteProcessMemory(
        h: HANDLE,
        a: *mut c_void,
        b: *const c_void,
        s: usize,
        w: *mut usize,
    ) -> BOOL;
    fn VirtualProtectEx(h: HANDLE, a: *mut c_void, s: usize, new: u32, old: *mut u32) -> BOOL;
}

fn wide_to_string(w: &[u16]) -> String {
    let n = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..n])
}

pub fn find_pid(name: &str) -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let want = name.to_lowercase();
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            if wide_to_string(&e.szExeFile).to_lowercase() == want {
                let pid = e.th32ProcessID;
                CloseHandle(snap);
                return Some(pid);
            }
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        None
    }
}

/// 取得指定模組的 `(base, size)`。
///
/// 行程啟動初期 `CreateToolhelp32Snapshot(TH32CS_SNAPMODULE)` 常因 `ERROR_BAD_LENGTH`
/// 暫時失敗，依 MSDN 規範自動重試最多 5 次。
pub fn module_info(pid: u32, name: &str) -> Option<(usize, usize)> {
    let want = name.to_lowercase();
    for attempt in 0..5 {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
            if snap.is_null() || snap as isize == -1 {
                if attempt < 4 {
                    std::thread::sleep(Duration::from_millis(10));
                }
                continue;
            }
            let mut e: MODULEENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
            let mut ok = Module32FirstW(snap, &mut e);
            while ok != 0 {
                if wide_to_string(&e.szModule).to_lowercase() == want {
                    let b = e.modBaseAddr;
                    let s = e.modBaseSize as usize;
                    CloseHandle(snap);
                    return Some((b, s));
                }
                ok = Module32NextW(snap, &mut e);
            }
            CloseHandle(snap);
            return None;
        }
    }
    None
}

pub fn module_base(pid: u32, name: &str) -> Option<usize> {
    module_info(pid, name).map(|(b, _)| b)
}

/// 解析 PE Header 中的所有區段：`(name, rva, vsize, characteristics)`（純函式，含溢位防呆）。
pub fn parse_pe_sections(hdr: &[u8]) -> Vec<(String, usize, usize, u32)> {
    if hdr.len() < 0x40 || &hdr[0..2] != b"MZ" {
        return Vec::new();
    }
    let pe_off = u32::from_le_bytes([hdr[0x3C], hdr[0x3D], hdr[0x3E], hdr[0x3F]]) as usize;
    let Some(pe_end) = pe_off.checked_add(24) else {
        return Vec::new();
    };
    if pe_end > hdr.len() || &hdr[pe_off..pe_off + 4] != b"PE\0\0" {
        return Vec::new();
    }
    let num_sec = u16::from_le_bytes([hdr[pe_off + 6], hdr[pe_off + 7]]) as usize;
    let opt_sz = u16::from_le_bytes([hdr[pe_off + 20], hdr[pe_off + 21]]) as usize;
    let Some(sec_off) = pe_end.checked_add(opt_sz) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(num_sec.min(64));
    for i in 0..num_sec {
        let Some(delta) = i.checked_mul(40) else {
            break;
        };
        let Some(o) = sec_off.checked_add(delta) else {
            break;
        };
        let Some(end) = o.checked_add(40) else {
            break;
        };
        if end > hdr.len() {
            break;
        }
        let s = &hdr[o..end];
        let name_end = s[..8].iter().position(|&c| c == 0).unwrap_or(8);
        let name = String::from_utf8_lossy(&s[..name_end]).into_owned();
        let vsize = u32::from_le_bytes([s[8], s[9], s[10], s[11]]) as usize;
        let vaddr = u32::from_le_bytes([s[12], s[13], s[14], s[15]]) as usize;
        let chars = u32::from_le_bytes([s[36], s[37], s[38], s[39]]);
        out.push((name, vaddr, vsize, chars));
    }
    out
}

/// 從記憶體中的 PE Header（前 4 KB）解析「原生可執行區段」（**嚴格排除 `.xcode` Denuvo VM**）。
///
/// 回傳 `(區段名, RVA, VirtualSize)`，優先把 `.xdata` 與 `.text` 排前面。
pub fn parse_pe_exec_sections(hdr: &[u8]) -> Vec<(String, usize, usize)> {
    const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
    let mut out: Vec<(String, usize, usize)> = parse_pe_sections(hdr)
        .into_iter()
        .filter(|(name, _, vsize, chars)| {
            (chars & IMAGE_SCN_MEM_EXECUTE) != 0
                && *vsize > 0
                && !name.eq_ignore_ascii_case(".xcode")
        })
        .map(|(name, vaddr, vsize, _)| (name, vaddr, vsize))
        .collect();
    out.sort_by_key(|(name, _, _)| match name.as_str() {
        ".xdata" => 0,
        ".text" => 1,
        _ => 2,
    });
    out
}

/// 從 PE Header 取得 `.xcode`（Denuvo VM）區段的 `(rva, vsize)`。
pub fn parse_pe_xcode_section(hdr: &[u8]) -> Option<(usize, usize)> {
    parse_pe_sections(hdr)
        .into_iter()
        .find(|(name, _, vsize, _)| name.eq_ignore_ascii_case(".xcode") && *vsize > 0)
        .map(|(_, rva, vsize, _)| (rva, vsize))
}

/// 從記憶體中的 PE Header（前 4 KB）解析「非執行唯讀資料段」（如 `.debug` / `.rdata`，
/// **嚴格排除任何具 `IMAGE_SCN_MEM_EXECUTE` 或 `.xdata`/`.text`/`.xcode` 的程式碼區段**）。
pub fn parse_pe_ro_data_sections(hdr: &[u8]) -> Vec<(String, usize, usize)> {
    const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
    const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
    const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;
    parse_pe_sections(hdr)
        .into_iter()
        .filter(|(name, _, vsize, chars)| {
            *vsize > 0
                && (chars & IMAGE_SCN_MEM_READ) != 0
                && (chars & IMAGE_SCN_MEM_EXECUTE) == 0
                && (chars & IMAGE_SCN_MEM_WRITE) == 0
                && !name.eq_ignore_ascii_case(".xdata")
                && !name.eq_ignore_ascii_case(".text")
                && !name.eq_ignore_ascii_case(".xcode")
        })
        .map(|(name, vaddr, vsize, _)| (name, vaddr, vsize))
        .collect()
}

/// 純函式：將 PE 區段位址範圍與 `VirtualQueryEx` 實際已提交頁取交集，並合併相鄰區段。
///
/// 合併相鄰區段可確保跨兩頁相鄰保護屬性的 AOB 不會因頁邊界被切斷而遺漏；
/// 同時保證回傳的每段皆為 committed + readable，不會因單一 guard 頁使整塊 64 MB 讀取失敗。
pub fn intersect_ranges(
    sections: &[(usize, usize)],
    committed: &[(usize, usize)],
) -> Vec<(usize, usize)> {
    let mut raw = Vec::new();
    for &(sb, ss) in sections {
        let se = sb.saturating_add(ss);
        if se <= sb {
            continue;
        }
        for &(cb, cs) in committed {
            let ce = cb.saturating_add(cs);
            let lo = sb.max(cb);
            let hi = se.min(ce);
            if hi > lo {
                raw.push((lo, hi - lo));
            }
        }
    }
    raw.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(raw.len());
    for (b, s) in raw {
        if let Some(last) = merged.last_mut() {
            let last_end = last.0.saturating_add(last.1);
            if b <= last_end {
                let new_end = last_end.max(b.saturating_add(s));
                last.1 = new_end - last.0;
                continue;
            }
        }
        merged.push((b, s));
    }
    merged
}

pub struct Proc {
    h: HANDLE,
    pub pid: u32,
    pub base: usize,
    pub size: usize,
}

unsafe impl Send for Proc {}
unsafe impl Sync for Proc {}

impl Proc {
    /// 附加到遊戲行程（讀＋寫）。Denuvo 不擋外部 RPM/WPM，免管理員。
    pub fn attach() -> Result<Proc, String> {
        let pid = find_pid(PROC_NAME).ok_or_else(|| format!("找不到行程 {PROC_NAME}"))?;
        let h = unsafe {
            OpenProcess(
                PROCESS_QUERY_INFORMATION
                    | PROCESS_VM_READ
                    | PROCESS_VM_WRITE
                    | PROCESS_VM_OPERATION,
                0,
                pid,
            )
        };
        if h.is_null() {
            return Err(format!("OpenProcess 失敗 (pid {pid})"));
        }
        let Some((base, size)) = module_info(pid, PROC_NAME) else {
            unsafe { CloseHandle(h) };
            return Err(format!("無法取得 {PROC_NAME} 模組基址 (pid {pid})"));
        };
        if base == 0 {
            unsafe { CloseHandle(h) };
            return Err(format!("{PROC_NAME} 模組基址為 0 (pid {pid})"));
        }
        Ok(Proc { h, pid, base, size })
    }

    /// 檢查此 handle 對應的遊戲行程是否仍存活（讀模組基址 `MZ`）。
    pub fn is_alive(&self) -> bool {
        self.base != 0 && matches!(self.read(self.base, 2), Some(b) if b == [0x4D, 0x5A])
    }

    /// 主模組的有效位址跨度（優先用 OS 回報的 `modBaseSize`，否則保底 1 GB）。
    pub fn module_span(&self) -> usize {
        if self.size > 0 {
            self.size
        } else {
            DEFAULT_MODULE_SPAN
        }
    }

    /// 檢查位址是否落在主模組（`[base, base + module_span)`，含 `base` 本身）。
    pub fn in_module(&self, addr: usize) -> bool {
        self.base != 0 && addr >= self.base && addr < self.base.saturating_add(self.module_span())
    }

    /// 檢查 `[addr, addr + len)` 是否與主模組區間重疊（空區間回 `false`；加總溢位回 `true`）。
    pub fn range_overlaps_module(&self, addr: usize, len: usize) -> bool {
        if self.base == 0 || len == 0 {
            return false;
        }
        let Some(end) = addr.checked_add(len) else {
            return true;
        };
        let mod_end = self.base.saturating_add(self.module_span());
        addr < mod_end && end > self.base
    }

    pub fn read(&self, addr: usize, len: usize) -> Option<Vec<u8>> {
        if len == 0 {
            return Some(Vec::new());
        }
        let mut buf = vec![0u8; len];
        let mut got = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                self.h,
                addr as *const c_void,
                buf.as_mut_ptr() as *mut c_void,
                len,
                &mut got,
            )
        };
        if ok == 0 || got == 0 {
            return None;
        }
        buf.truncate(got);
        Some(buf)
    }

    pub fn write(&self, addr: usize, data: &[u8]) -> bool {
        if data.is_empty() {
            return true;
        }
        let mut done = 0usize;
        let ok = unsafe {
            WriteProcessMemory(
                self.h,
                addr as *mut c_void,
                data.as_ptr() as *const c_void,
                data.len(),
                &mut done,
            )
        };
        ok != 0 && done == data.len()
    }

    /// 可辨識失敗的型別化讀取（供 RMW 寫入使用，避免讀取失敗時誤將相鄰 bitfield 歸零）。
    pub fn try_u8_at(&self, a: usize) -> Option<u8> {
        self.read(a, 1).filter(|b| b.len() == 1).map(|b| b[0])
    }

    pub fn try_u16_at(&self, a: usize) -> Option<u16> {
        self.read(a, 2)
            .filter(|b| b.len() == 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn try_u32_at(&self, a: usize) -> Option<u32> {
        self.read(a, 4)
            .filter(|b| b.len() == 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn try_u64_at(&self, a: usize) -> Option<u64> {
        self.read(a, 8)
            .filter(|b| b.len() == 8)
            .map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    pub fn u8_at(&self, a: usize) -> u8 {
        self.try_u8_at(a).unwrap_or(0)
    }

    pub fn u16_at(&self, a: usize) -> u16 {
        self.try_u16_at(a).unwrap_or(0)
    }

    pub fn u32_at(&self, a: usize) -> u32 {
        self.try_u32_at(a).unwrap_or(0)
    }

    pub fn u64_at(&self, a: usize) -> u64 {
        self.try_u64_at(a).unwrap_or(0)
    }

    pub fn regions(&self) -> Vec<(usize, usize, u32, u32)> {
        let mut out = Vec::new();
        let mut addr = 0usize;
        let mut mbi = MEMORY_BASIC_INFORMATION::default();
        let sz = std::mem::size_of::<MEMORY_BASIC_INFORMATION>();
        unsafe {
            while VirtualQueryEx(self.h, addr as *const c_void, &mut mbi, sz) == sz {
                let next = mbi.BaseAddress.wrapping_add(mbi.RegionSize);
                if next <= addr {
                    break;
                }
                if mbi.State == MEM_COMMIT {
                    out.push((mbi.BaseAddress, mbi.RegionSize, mbi.Protect, mbi.Type));
                }
                addr = next;
                if addr > 0x7FFF_FFFF_FFFF {
                    break;
                }
            }
        }
        out
    }

    /// 取得可寫且**絕不涵蓋 `.xcode` 或可執行映像頁**的記憶體區間。
    ///
    /// Denuvo `.xcode` 的 PE 屬性為 `RWX` (`0xE0000020`)，若不排除可執行頁，
    /// 全記憶體可寫掃描會讀進 `.xcode`；此處排除所有可執行頁與 `.xcode` 區間。
    pub fn writable_ranges(&self) -> Vec<(usize, usize)> {
        let xcode = self
            .read(self.base, 0x1000)
            .and_then(|hdr| parse_pe_xcode_section(&hdr))
            .and_then(|(rva, vsz)| Some((self.base.checked_add(rva)?, vsz)));
        self.regions()
            .into_iter()
            .filter(|&(b, s, p, _)| {
                if !writable(p) || executable(p) {
                    return false;
                }
                if let Some((xb, xs)) = xcode {
                    let xe = xb.saturating_add(xs);
                    if b < xe && b.saturating_add(s) > xb {
                        return false;
                    }
                }
                true
            })
            .map(|(b, s, _, _)| (b, s))
            .collect()
    }

    /// 專供選手／栄冠／成長物件掃描的堆積可寫區間：
    /// 僅限 `MEM_PRIVATE`、可寫、**不可執行**，且完全不與主模組重疊（徹底避開 `.xcode` 與 `.srdata`）。
    pub fn heap_writable_ranges(&self) -> Vec<(usize, usize)> {
        self.regions()
            .into_iter()
            .filter(|&(b, s, p, ty)| {
                ty == MEM_PRIVATE
                    && writable(p)
                    && !executable(p)
                    && !self.range_overlaps_module(b, s)
            })
            .map(|(b, s, _, _)| (b, s))
            .collect()
    }

    /// 從主模組 PE Header 取得原生程式碼段（`.xdata` / `.text`，**嚴格排除 `.xcode`**），
    /// 並與 `VirtualQueryEx` 實際已提交且**可讀可執行**頁（排除 `PAGE_EXECUTE = 0x10` 純執行頁）
    /// 取交集＋合併相鄰區段。
    ///
    /// 若 PE Header 無法讀取、解析或交集為空，**一律 fail-closed 回傳空清單**，絕不盲掃未知區段
    /// 以免觸及 Denuvo `.xcode`。
    pub fn pe_code_ranges(&self) -> Vec<(usize, usize)> {
        if self.base == 0 {
            return Vec::new();
        }
        let end = self.base.saturating_add(self.module_span());
        let committed_rx: Vec<(usize, usize)> = self
            .regions()
            .into_iter()
            .filter(|&(b, s, p, _)| {
                readable_executable(p) && b >= self.base && b.saturating_add(s) <= end
            })
            .map(|(b, s, _, _)| (b, s))
            .collect();

        let Some(hdr) = self.read(self.base, 0x1000) else {
            return Vec::new();
        };
        let secs: Vec<(usize, usize)> = parse_pe_exec_sections(&hdr)
            .into_iter()
            .filter_map(|(_, rva, vsz)| Some((self.base.checked_add(rva)?, vsz)))
            .collect();
        if secs.is_empty() {
            return Vec::new();
        }
        intersect_ranges(&secs, &committed_rx)
    }

    /// 取得主模組內「已提交、可讀、非執行之唯讀資料段」（`.debug` / `.rdata`）位址範圍。
    /// 若 PE Header 讀取或解析失敗，fail-closed 回傳空清單。
    pub fn pe_ro_data_ranges(&self) -> Vec<(usize, usize)> {
        if self.base == 0 {
            return Vec::new();
        }
        let end = self.base.saturating_add(self.module_span());
        let committed_ro: Vec<(usize, usize)> = self
            .regions()
            .into_iter()
            .filter(|&(b, s, p, _)| {
                !executable(p)
                    && matches!(p & 0xFF, 0x02 | 0x04 | 0x08)
                    && (p & 0x100) == 0
                    && b >= self.base
                    && b.saturating_add(s) <= end
            })
            .map(|(b, s, _, _)| (b, s))
            .collect();

        let Some(hdr) = self.read(self.base, 0x1000) else {
            return Vec::new();
        };
        let secs: Vec<(usize, usize)> = parse_pe_ro_data_sections(&hdr)
            .into_iter()
            .filter_map(|(_, rva, vsz)| Some((self.base.checked_add(rva)?, vsz)))
            .collect();
        if secs.is_empty() {
            return Vec::new();
        }
        intersect_ranges(&secs, &committed_ro)
    }

    /// 安全寫入主模組的**非執行唯讀資料段**（如 `.debug` / `.rdata` 靜態常數表）。
    ///
    /// 安全契約：
    /// 1. `[addr, addr + data.len())` 必須完整落於 `pe_ro_data_ranges()`，嚴格拒絕 `.xdata` / `.xcode` 與執行頁。
    /// 2. 再次以 `VirtualQueryEx` 確認頁面非可執行後，執行單次 `VirtualProtectEx(PAGE_READWRITE)` → 寫入 →
    ///    **檢查還原 `old_prot`** → 回讀驗證內容完全一致。
    pub fn write_ro_data(&self, addr: usize, data: &[u8]) -> Result<(), String> {
        const PAGE_READWRITE: u32 = 0x04;
        if data.is_empty() {
            return Err("唯讀資料寫入不可為空".into());
        }
        let Some(end) = addr.checked_add(data.len()) else {
            return Err("唯讀資料寫入位址溢位".into());
        };
        let ro_ranges = self.pe_ro_data_ranges();
        let in_ro = ro_ranges
            .iter()
            .any(|&(rb, rs)| addr >= rb && end <= rb.saturating_add(rs));
        if !in_ro {
            return Err(format!(
                "拒絕寫入非唯讀資料段位址 {addr:#x}（已阻斷 .xdata/.xcode 或越界區段）"
            ));
        }

        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let queried = unsafe {
            VirtualQueryEx(
                self.h,
                addr as *const c_void,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 {
            return Err(format!("VirtualQueryEx 查詢 {addr:#x} 失敗"));
        }
        if executable(mbi.Protect) {
            return Err(format!(
                "目標頁 {addr:#x} 具執行權限（prot={:#x}），拒絕改寫",
                mbi.Protect
            ));
        }

        let mut old = 0u32;
        unsafe {
            if VirtualProtectEx(
                self.h,
                addr as *mut c_void,
                data.len(),
                PAGE_READWRITE,
                &mut old,
            ) == 0
            {
                return Err(format!("VirtualProtectEx 開啟 {addr:#x} 寫入權限失敗"));
            }
        }
        let write_ok = self.write(addr, data);
        let mut back = 0u32;
        let restored = unsafe {
            VirtualProtectEx(self.h, addr as *mut c_void, data.len(), old, &mut back) != 0
        };
        if !write_ok && !restored {
            return Err(format!(
                "寫入 {addr:#x} 失敗，且還原頁保護屬性（{old:#x}）亦失敗"
            ));
        }
        if !write_ok {
            return Err(format!("寫入唯讀資料表 {addr:#x} 失敗（頁保護已還原）"));
        }
        if !restored {
            return Err(format!(
                "已寫入 {addr:#x}，但還原頁保護屬性（{old:#x}）失敗"
            ));
        }
        match self.read(addr, data.len()) {
            Some(rb) if rb.as_slice() == data => Ok(()),
            _ => Err(format!("寫入 {addr:#x} 後回讀驗證不符")),
        }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.h) };
    }
}

/// ⚠ 只比對 Protect 的低位元組。這款有 `0x404`（`PAGE_READWRITE + CFG`）的 4.4GB 區段，
/// 寫成 `p == 0x04 || p == 0x40` 會漏掉一半以上的記憶體。
pub fn writable(prot: u32) -> bool {
    matches!(prot & 0xFF, 0x04 | 0x08 | 0x40 | 0x80) && (prot & 0x100) == 0
}

/// 可執行（程式碼）。同樣只看低位元組，並排除 `PAGE_GUARD`。
pub fn executable(prot: u32) -> bool {
    matches!(prot & 0xFF, 0x10 | 0x20 | 0x40 | 0x80) && (prot & 0x100) == 0
}

/// 可讀且可執行（排除 `PAGE_EXECUTE = 0x10` 不可讀純執行頁與 `PAGE_GUARD`）。
pub fn readable_executable(prot: u32) -> bool {
    matches!(prot & 0xFF, 0x20 | 0x40 | 0x80) && (prot & 0x100) == 0
}

/// 合法 64-bit Windows 使用者空間 8-byte 對齊指標。
pub fn is_user_ptr(a: usize) -> bool {
    (0x10000..=0x7FFF_FFFF_FFFF).contains(&a) && a.is_multiple_of(8)
}

/// 推測落在遊戲堆積上的 8-byte 對齊物件指標（排除低位非指標與系統 DLL 高位段）。
pub fn plausible_heap(a: usize) -> bool {
    (0x1000_0000..0x0000_7FF0_0000_0000).contains(&a) && a.is_multiple_of(8)
}

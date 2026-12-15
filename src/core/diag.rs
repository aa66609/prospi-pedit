//! 輕量級診斷日誌（`pedit.log`）與執行環境探測（零外部 crate 相依）。
//!
//! 設計原則：
//! - 每次啟動覆寫重開一份 `pedit.log`（優先放於 `pedit.exe` 同層，若該目錄唯讀則退回 `%TEMP%\pedit.log`），
//!   並同步保留上限 256 KB 的記憶體緩衝，確保即使磁碟不可寫也能從 UI 一鍵複製診斷紀錄。
//! - 嚴格去重連續相同訊息（防止 0.3 秒背景鎖定迴圈或重複附加洗版），且不寫入含 Windows 使用者名稱的完整本機路徑。
//! - 僅於啟動、行程附加／探測、AOB 解析、模式載入、錯誤與 panic 時寫入，不干擾正常熱路徑。
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::{c_char, c_void};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once, OnceLock, TryLockError};

/// 單次執行的診斷日誌上限（256 KB，足夠完整保存多次附加／掃描／錯誤紀錄，同時防止無限膨脹）。
pub const DIAG_LOG_MAX_BYTES: usize = 256 * 1024;
pub const DIAG_LOG_FILENAME: &str = "pedit.log";

/// 診斷日誌目前落盤位置分類（僅記錄分類標籤，不將含使用者名稱的完整路徑寫入 log 本體）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagTargetKind {
    MemoryOnly,
    ExeDir,
    TempDir,
}

impl DiagTargetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DiagTargetKind::MemoryOnly => "memory_only",
            DiagTargetKind::ExeDir => "exe_dir",
            DiagTargetKind::TempDir => "temp_dir",
        }
    }

    pub fn user_label(self) -> Option<&'static str> {
        match self {
            DiagTargetKind::MemoryOnly => None,
            DiagTargetKind::ExeDir => Some("pedit.log"),
            DiagTargetKind::TempDir => Some("%TEMP%\\pedit.log"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct DiagInitInfo {
    pub target_kind: DiagTargetKind,
    pub path: Option<PathBuf>,
}

/// 可獨立單元測試的診斷緩衝與檔案寫入器。
pub struct DiagBuffer {
    buf: Vec<u8>,
    max_bytes: usize,
    file: Option<File>,
    path: Option<PathBuf>,
    target_kind: DiagTargetKind,
    initialized: bool,
    truncated: bool,
    last_key: Option<(String, String)>,
    suppressed_repeats: u32,
}

impl DiagBuffer {
    pub fn new_memory(max_bytes: usize) -> Self {
        Self {
            buf: Vec::with_capacity(4096),
            max_bytes,
            file: None,
            path: None,
            target_kind: DiagTargetKind::MemoryOnly,
            initialized: false,
            truncated: false,
            last_key: None,
            suppressed_repeats: 0,
        }
    }

    /// 掛接實體 log 檔案（覆寫清空），並把掛接前已在記憶體累積的紀錄一併補寫進磁碟。
    pub fn attach_file(&mut self, path: PathBuf, kind: DiagTargetKind) -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)?;
        if !self.buf.is_empty() {
            f.write_all(&self.buf)?;
            f.flush()?;
        }
        self.file = Some(f);
        self.path = Some(path);
        self.target_kind = kind;
        Ok(())
    }

    pub fn target_kind(&self) -> DiagTargetKind {
        self.target_kind
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn is_truncated(&self) -> bool {
        self.truncated
    }

    /// 寫入一筆單行診斷紀錄（自動替換換行字元、折疊連續相同訊息並執行大小上限保護）。
    pub fn log(&mut self, ts: &str, tag: &str, msg: &str) {
        if self.truncated {
            return;
        }
        let clean_tag = sanitize_single_line(tag);
        let clean_msg = sanitize_single_line(msg);
        if let Some((ref lt, ref lm)) = self.last_key {
            if lt == &clean_tag && lm == &clean_msg {
                self.suppressed_repeats = self.suppressed_repeats.saturating_add(1);
                return;
            }
        }
        if self.suppressed_repeats > 0 {
            let n = self.suppressed_repeats;
            self.suppressed_repeats = 0;
            let note = format!("[{ts}] [diag] (上述訊息重複省略 {n} 次)\n");
            self.push_raw(ts, &note);
            if self.truncated {
                return;
            }
        }
        let line = format!("[{ts}] [{clean_tag}] {clean_msg}\n");
        self.push_raw(ts, &line);
        if !self.truncated {
            self.last_key = Some((clean_tag, clean_msg));
        }
    }

    /// 若尾端尚有折疊中的重複次數，將其補寫至緩衝與磁碟（關閉程式或 panic 時呼叫）。
    pub fn flush_pending(&mut self, ts: &str) {
        if self.suppressed_repeats > 0 && !self.truncated {
            let n = self.suppressed_repeats;
            self.suppressed_repeats = 0;
            let note = format!("[{ts}] [diag] (上述訊息重複省略 {n} 次)\n");
            self.push_raw(ts, &note);
        }
        if let Some(ref mut f) = self.file {
            let _ = f.flush();
        }
    }

    /// 取得目前完整診斷紀錄文字快照（純唯讀，不更動去重狀態）。
    pub fn snapshot(&self) -> String {
        let mut out = String::from_utf8_lossy(&self.buf).into_owned();
        if self.suppressed_repeats > 0 {
            out.push_str(&format!(
                "[diag] (上述訊息重複省略 {} 次)\n",
                self.suppressed_repeats
            ));
        }
        out
    }

    fn push_raw(&mut self, ts: &str, line: &str) {
        if self.truncated {
            return;
        }
        let bytes = line.as_bytes();
        if self.buf.len().saturating_add(bytes.len()) > self.max_bytes {
            self.truncated = true;
            let kb = self.max_bytes.div_ceil(1024);
            let marker = format!("[{ts}] [diag] (已達日誌上限 {kb} KB，後續訊息略過)\n");
            self.buf.extend_from_slice(marker.as_bytes());
            if let Some(ref mut f) = self.file {
                let _ = f.write_all(marker.as_bytes());
                let _ = f.flush();
            }
            return;
        }
        self.buf.extend_from_slice(bytes);
        if let Some(ref mut f) = self.file {
            let _ = f.write_all(bytes);
            let _ = f.flush();
        }
    }
}

/// 將輸入文字正規化為單行（把 `\r` / `\n` / `\0` 轉為空白），防止多行錯版。
pub fn sanitize_single_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\r' | '\n' | '\0' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out.trim().to_string()
}

/// 將訊息中的使用者個人目錄前綴（不分 ASCII 大小寫）替換為 `%USERPROFILE%`，避免外洩帳號名稱。
///
/// 同時處理：
/// 1. 明確傳入的 `user_dir`（含 `\`、`/` 與 Debug 跳脫 `\\` 三種分隔符變體，並檢查目錄邊界）。
/// 2. 通用 Windows `<Drive>:\Users\<name>` / `<Drive>:/Users/<name>` / `<Drive>:\\Users\\<name>` 樣式
///    （涵蓋跨帳號提權、8.3 短路徑與依賴 crate panic 來源路徑）。
pub fn redact_user_dir(s: &str, user_dir: &str) -> String {
    // 先套用通用 `<Drive>:<sep>Users<sep><segment>` 脫敏，避免短前綴 `USERPROFILE` 截斷同名延伸帳號（如 John vs John Smith）。
    let mut cur = redact_generic_windows_users(s);
    let trimmed = user_dir.trim_end_matches(['\\', '/']);
    if !trimmed.is_empty() {
        let backslash = trimmed.replace('/', "\\");
        let slash = trimmed.replace('\\', "/");
        let escaped = backslash.replace('\\', "\\\\");
        for variant in [&escaped, &backslash, &slash] {
            if !variant.is_empty() && cur.len() >= variant.len() {
                cur = redact_literal_prefix(&cur, variant);
            }
        }
    }
    cur
}

fn redact_literal_prefix(s: &str, needle: &str) -> String {
    if needle.is_empty() || s.len() < needle.len() {
        return s.to_string();
    }
    // `to_ascii_lowercase()` 僅改動單 byte ASCII A-Z，保證位元組長度與 UTF-8 邊界完全等價。
    let hay_lc = s.to_ascii_lowercase();
    let needle_lc = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut cursor = 0usize;
    while let Some(rel) = hay_lc[cursor..].find(&needle_lc) {
        let start = cursor + rel;
        let end = start + needle_lc.len();
        let boundary_ok = match s[end..].chars().next() {
            None => true,
            Some(ch) => !ch.is_alphanumeric() && !matches!(ch, '_' | '-' | '.'),
        };
        if boundary_ok {
            out.push_str(&s[cursor..start]);
            out.push_str("%USERPROFILE%");
            cursor = end;
        } else {
            let step = s[start..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&s[cursor..start + step]);
            cursor = start + step;
        }
    }
    out.push_str(&s[cursor..]);
    out
}

fn is_illegal_win_segment_char(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '"' | '<' | '>' | ':' | '|' | '?' | '*' | '\\' | '/' | ',' | ';' | '=' | '，' | '。' | '：' | '；'
        )
}

fn redact_generic_windows_users(s: &str) -> String {
    let bytes = s.as_bytes();
    if bytes.len() < 10 {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut cursor = 0usize;
    let mut i = 0usize;

    while i + 9 <= bytes.len() {
        let prev_ascii_alnum = i > 0 && bytes[i - 1].is_ascii_alphanumeric();
        if !prev_ascii_alnum && bytes[i].is_ascii_alphabetic() && bytes[i + 1] == b':' {
            let rest_after_colon = &s[i + 2..];
            let matched = ["\\\\", "\\", "/"].into_iter().find_map(|sep| {
                let after_sep1 = rest_after_colon.strip_prefix(sep)?;
                if after_sep1.len() < 5 + sep.len()
                    || !after_sep1.is_char_boundary(5)
                    || !after_sep1[..5].eq_ignore_ascii_case("users")
                {
                    return None;
                }
                let after_users = &after_sep1[5..];
                let after_sep2 = after_users.strip_prefix(sep)?;
                let seg_start = s.len() - after_sep2.len();
                Some((sep, seg_start))
            });

            if let Some((sep, seg_start)) = matched {
                let tail = &s[seg_start..];
                let seg_len = if let Some(sep_pos) = tail.find(sep) {
                    let cand = &tail[..sep_pos];
                    if !cand.is_empty() && !cand.chars().any(is_illegal_win_segment_char) {
                        sep_pos
                    } else {
                        tail.find(|ch: char| {
                            ch.is_whitespace() || matches!(ch, ',' | ';') || is_illegal_win_segment_char(ch)
                        })
                        .unwrap_or(tail.len())
                    }
                } else {
                    tail.find(|ch: char| {
                        ch.is_whitespace() || matches!(ch, ',' | ';') || is_illegal_win_segment_char(ch)
                    })
                    .unwrap_or(tail.len())
                };

                if seg_len > 0 {
                    out.push_str(&s[cursor..i]);
                    out.push_str("%USERPROFILE%");
                    let seg_end = seg_start + seg_len;
                    cursor = seg_end;
                    i = seg_end;
                    continue;
                }
            }
        }
        let step = s[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
    }

    out.push_str(&s[cursor..]);
    out
}

fn current_user_profile() -> &'static str {
    static PROFILE: OnceLock<String> = OnceLock::new();
    PROFILE
        .get_or_init(|| std::env::var("USERPROFILE").unwrap_or_default())
        .as_str()
}

/// 判斷執行檔路徑是否位於系統暫存目錄底下（常見原因：直接於壓縮檔檢視器雙擊執行未解壓）。
///
/// 採不分大小寫的路徑區段（component）比對，避免 `C:\Temp` 誤匹配 `C:\Temp2\pedit.exe`。
pub fn is_path_in_temp(exe: &Path, temp: &Path) -> bool {
    let norm = |p: &Path| -> Vec<String> {
        p.components()
            .map(|c| {
                let raw = c.as_os_str().to_string_lossy().to_ascii_lowercase();
                raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
            })
            .filter(|s| !s.is_empty() && s != "\\" && s != "/")
            .collect()
    };
    let exe_parts = norm(exe);
    let temp_parts = norm(temp);
    !temp_parts.is_empty()
        && exe_parts.len() > temp_parts.len()
        && exe_parts[..temp_parts.len()] == temp_parts[..]
}

// ─────────────────────────────────────────────── Win32 環境探測 FFI

type HANDLE = *mut c_void;
type BOOL = i32;

const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_ELEVATION_CLASS: u32 = 20;

#[repr(C)]
#[derive(Default)]
struct SYSTEMTIME {
    wYear: u16,
    wMonth: u16,
    wDayOfWeek: u16,
    wDay: u16,
    wHour: u16,
    wMinute: u16,
    wSecond: u16,
    wMilliseconds: u16,
}

#[repr(C)]
#[derive(Default)]
struct TOKEN_ELEVATION {
    TokenIsElevated: u32,
}

#[repr(C)]
struct RTL_OSVERSIONINFOW {
    dwOSVersionInfoSize: u32,
    dwMajorVersion: u32,
    dwMinorVersion: u32,
    dwBuildNumber: u32,
    dwPlatformId: u32,
    szCSDVersion: [u16; 128],
}

extern "system" {
    fn GetLocalTime(lpSystemTime: *mut SYSTEMTIME);
    fn GetCurrentProcess() -> HANDLE;
    fn CloseHandle(h: HANDLE) -> BOOL;
    fn GetModuleHandleA(lpModuleName: *const c_char) -> HANDLE;
    fn GetProcAddress(hModule: HANDLE, lpProcName: *const c_char) -> *const c_void;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: HANDLE, desired_access: u32, token: *mut HANDLE) -> BOOL;
    fn GetTokenInformation(
        token: HANDLE,
        token_info_class: u32,
        token_info: *mut c_void,
        token_info_len: u32,
        return_len: *mut u32,
    ) -> BOOL;
}

fn local_time_hms() -> String {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
    )
}

fn local_date_ymd() -> String {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
}

/// 查詢目前 `pedit.exe` 是否以系統管理員（Elevated Token）身分執行。
pub fn is_elevated() -> Option<bool> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 || token.is_null() {
            return None;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            (&mut elev as *mut TOKEN_ELEVATION).cast::<c_void>(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        if ok == 0 {
            None
        } else {
            Some(elev.TokenIsElevated != 0)
        }
    }
}

/// 透過 `ntdll!RtlGetVersion` 取得真實 Windows 版本號（不受 manifest 版本偽裝影響）。
pub fn windows_version_string() -> String {
    type RtlGetVersionFn = unsafe extern "system" fn(*mut RTL_OSVERSIONINFOW) -> i32;
    unsafe {
        let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr());
        if ntdll.is_null() {
            return "Windows (unknown)".to_string();
        }
        let sym = GetProcAddress(ntdll, c"RtlGetVersion".as_ptr());
        if sym.is_null() {
            return "Windows (unknown)".to_string();
        }
        let rtl_get_version: RtlGetVersionFn = std::mem::transmute(sym);
        let mut info = RTL_OSVERSIONINFOW {
            dwOSVersionInfoSize: std::mem::size_of::<RTL_OSVERSIONINFOW>() as u32,
            dwMajorVersion: 0,
            dwMinorVersion: 0,
            dwBuildNumber: 0,
            dwPlatformId: 0,
            szCSDVersion: [0; 128],
        };
        if rtl_get_version(&mut info) == 0 {
            format!(
                "Windows {}.{}.{}",
                info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
            )
        } else {
            "Windows (unknown)".to_string()
        }
    }
}

fn running_from_temp_dir() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_canon = std::fs::canonicalize(&exe).unwrap_or(exe);
    let temp = std::env::temp_dir();
    let temp_canon = std::fs::canonicalize(&temp).unwrap_or(temp);
    is_path_in_temp(&exe_canon, &temp_canon)
}

// ─────────────────────────────────────────────── 全域單例 API

static DIAG: OnceLock<Mutex<DiagBuffer>> = OnceLock::new();
static PANIC_HOOK_ONCE: Once = Once::new();

fn global_diag() -> &'static Mutex<DiagBuffer> {
    DIAG.get_or_init(|| Mutex::new(DiagBuffer::new_memory(DIAG_LOG_MAX_BYTES)))
}

/// 初始化 `pedit.log` 檔案並寫入啟動環境摘要（冪等，多次呼叫僅首次建立檔案）。
pub fn init_diag_log() -> DiagInitInfo {
    let mut g = global_diag().lock().unwrap_or_else(|e| e.into_inner());
    if g.initialized {
        return DiagInitInfo {
            target_kind: g.target_kind(),
            path: g.path().map(Path::to_path_buf),
        };
    }
    g.initialized = true;

    let exe_candidate = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(DIAG_LOG_FILENAME)));
    let temp_candidate = std::env::temp_dir().join(DIAG_LOG_FILENAME);

    let mut attached = false;
    if let Some(p) = exe_candidate {
        if g.attach_file(p, DiagTargetKind::ExeDir).is_ok() {
            attached = true;
        }
    }
    if !attached {
        let _ = g.attach_file(temp_candidate, DiagTargetKind::TempDir);
    }

    let ts = local_time_hms();
    let date = local_date_ymd();
    let admin = match is_elevated() {
        Some(true) => "true",
        Some(false) => "false",
        None => "unknown",
    };
    let os_ver = windows_version_string();
    let in_temp = running_from_temp_dir();
    let target = g.target_kind().as_str();
    let boot_line = format!(
        "date={date} pedit=v{} arch={} os=\"{os_ver}\" is_admin={admin} running_from_temp={in_temp} log_target={target}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
    );
    g.log(&ts, "boot", &boot_line);

    DiagInitInfo {
        target_kind: g.target_kind(),
        path: g.path().map(Path::to_path_buf),
    }
}

/// 寫入一筆診斷紀錄（執行緒安全；未呼叫 `init_diag_log` 時僅寫入記憶體緩衝，不汙染磁碟）。
pub fn diag_log(tag: &str, msg: impl AsRef<str>) {
    let ts = local_time_hms();
    let redacted = redact_user_dir(msg.as_ref(), current_user_profile());
    let mut g = global_diag().lock().unwrap_or_else(|e| e.into_inner());
    g.log(&ts, tag, &redacted);
}

/// 取得完整診斷日誌內容（供 UI 一鍵複製回報使用）。
pub fn read_diag_log() -> String {
    let g = global_diag().lock().unwrap_or_else(|e| e.into_inner());
    g.snapshot()
}

/// 取得 `pedit.log` 面向使用者的位置標籤（不含使用者名稱）。
pub fn diag_log_target_label() -> Option<&'static str> {
    let g = global_diag().lock().unwrap_or_else(|e| e.into_inner());
    g.target_kind().user_label()
}

/// 取得目前實體日誌檔案路徑（若已落盤）。
pub fn diag_log_path() -> Option<PathBuf> {
    let g = global_diag().lock().unwrap_or_else(|e| e.into_inner());
    g.path().map(Path::to_path_buf)
}

/// 將折疊中的尾端重複摘要與磁碟緩衝強制刷出（程式關閉或 panic 時呼叫）。
pub fn flush_diag_log() {
    let ts = local_time_hms();
    let mut g = global_diag().lock().unwrap_or_else(|e| e.into_inner());
    g.flush_pending(&ts);
}

/// 安裝全域 panic hook（冪等），程式異常閃退時把 panic 訊息與位置寫進 `pedit.log`。
///
/// 使用 `try_lock()` 避免於持有 `DIAG` 鎖期間發生 panic 時自我死鎖，確保原有 panic hook 永遠能執行。
pub fn install_panic_hook() {
    PANIC_HOOK_ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "<non-string panic payload>".to_string()
            };
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "<unknown>".to_string());
            let ts = local_time_hms();
            let redacted = redact_user_dir(&format!("at {loc}: {payload}"), current_user_profile());
            let locked = match global_diag().try_lock() {
                Ok(g) => Some(g),
                Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
                Err(TryLockError::WouldBlock) => None,
            };
            if let Some(mut g) = locked {
                g.log(&ts, "panic", &redacted);
                g.flush_pending(&ts);
            }
            prev(info);
        }));
    });
}

//! 指令特徵碼（AOB）掃描、RIP-relative 位址自動解析與跨版本靜態全域快取。
//!
//! 設計原則：
//! 1. **AOB 優先、候選表保底**：每個靜態全域指標先在主模組原生程式碼段（`.xdata`，
//!    嚴格排除 `.xcode` 與系統 DLL）掃描經 707.58 MB 磁碟 `.xdata` 驗證 `count == 1` 的
//!    唯一指令特徵碼，再以 `RIP + disp32` 自動解析出實際靜態位址。
//! 2. **完整覆蓋才認定唯一並寫入快取**：`resolve_globals()` 要求所有 `.xdata` chunk
//!    均完整讀取成功（`all_reads_ok`），才承認 `count == 1` 並快取結果，絕不在局部讀取
//!    失敗時快取殘缺判斷。
//! 3. **純 slice 解析可獨立單元測試**：所有 pattern 比對、chunk 邊界切分與 RIP/CALL
//!    目標解碼均拆為純函式。

use crate::process::Proc;
use std::collections::HashSet;
use std::sync::Mutex;

// ─────────────────────────────────────────────── 2026-11-12 驗證靜態指標候選與 AOB

pub const KOSHIEN_STATIC_CANDS: [usize; 3] = [0x141C4568, 0x139C5EA0, 0x13626518];
pub const KOSHIEN_STATIC: usize = KOSHIEN_STATIC_CANDS[0];

/// 栄冠 singleton getter 唯一指令特徵碼（2026-11-12 `.xdata` 磁碟驗證 **`count == 1`**，RVA `0x5CF0220`）。
pub const KOSHIEN_GETTER_AOB: &str =
    "48 8B 05 ?? ?? ?? ?? 48 85 C0 75 05 48 83 C4 28 C3 48 8B 40 70";

/// 舊版（2026-08-27 無 null-check 分支）栄冠 getter 備用特徵碼。
pub const KOSHIEN_GETTER_LEGACY_AOB: &str = "48 8B 05 ?? ?? ?? ?? 48 8B 40 70";

/// 明星模式根 singleton 靜態位址候選（`[STAR_ROOT_STATIC] -> +0x620 = owner`）。
pub const STAR_ROOT_CANDS: [usize; 1] = [0x141C42B8];
pub const STAR_ROOT_STATIC: usize = STAR_ROOT_CANDS[0];

/// 明星模式「道具使用次數」陣列靜態指標候選（**新版本在前**）。
pub const STAR_USE_PTR_CANDS: [usize; 4] = [0x1A19A878, 0x1999C138, 0x195FC798, 0x195FFA98];
pub const STAR_USE_PTR: usize = STAR_USE_PTR_CANDS[0];

/// 明星模式全域初始化函式唯一特徵碼（2026-11-12 `.xdata` 磁碟驗證 **`count == 1`**，RVA `0x5CAF1F0`）。
pub const STAR_GLOBALS_AOB: &str = concat!(
    "48 8B 05 ?? ?? ?? ?? ",          // +0:  mov rax, [STAR_ROOT_STATIC]
    "48 89 05 ?? ?? ?? ?? ",          // +7:  mov [rip+...], rax
    "48 8B 88 20 06 00 00 ",          // +14: mov rcx, [rax+0x620]
    "48 89 0D ?? ?? ?? ?? ",          // +21: mov [rip+...], rcx
    "48 8D 81 A0 B6 0A 00 ",          // +28: lea rax, [rcx+0xab6a0]
    "48 89 05 ?? ?? ?? ?? ",          // +35: mov [rip+...], rax
    "48 8D 81 88 0E 00 00 ",          // +42: lea rax, [rcx+0xe88]
    "48 89 05 ?? ?? ?? ??"            // +49: mov [STAR_USE_PTR], rax
);
pub const STAR_GLOBALS_USE_PTR_OFF: usize = 49;

/// 跨模式共用道具表（i32 × 49）靜態位址候選（**新版本在前**）。
pub const SHARED_ITEMS_CANDS: [usize; 3] = [0x1A2EC170, 0x19AECCE0, 0x1974D280];
pub const SHARED_ITEMS: usize = SHARED_ITEMS_CANDS[0];

/// 共用道具表兩段式解析（Step 1：呼叫端迴圈，2026-11-12 `.xdata` 磁碟驗證 **`count == 1`**，RVA `0x5B68380`）。
pub const SHARED_ITEMS_CALLER_AOB: &str =
    "E8 ?? ?? ?? ?? 8B D3 48 8B C8 E8 ?? ?? ?? ?? 89 07 FF C3 48 8D 7F 04 83 FB 6F 7C E4";

/// 共用道具表兩段式解析（Step 2：Meyer's singleton 內的 `lea rax,[rip+disp32]; add rsp,0x28; ret`）。
pub const SHARED_ITEMS_LEA_AOB: &str = "48 8D 05 ?? ?? ?? ?? 48 83 C4 28 C3";

/// 栄冠新生招募成功率基礎表（`.debug`，i32 × 6：`[0, 50, 60, 70, 80, 90]`）靜態 RVA 候選（新在前）。
pub const RECRUIT_RATE_BASE_CANDS: [usize; 2] = [0x0B8E61E8, 0x0B18A3E8];
/// 栄冠新生招募成功率加減分表（`.debug`，6 組 `(threshold, bonus)` = i32 × 12）靜態 RVA 候選（新在前）。
pub const RECRUIT_RATE_BONUS_CANDS: [usize; 2] = [0x0B8E6200, 0x0B18A400];

/// 栄冠新生招募抽籤函式唯一指令特徵碼（2026-11-12 `.xdata` 磁碟驗證 **`count == 1`**，RVA `0x66888DE`）。
/// `+10` 解析基礎表（`0x0B8E61E8`），`+34` 解析加減分表（`0x0B8E6200`）。
pub const RECRUIT_RATE_TABLES_AOB: &str = concat!(
    "48 83 FD 06 0F 83 ?? ?? ?? ?? ",
    "48 8D 05 ?? ?? ?? ?? ",
    "48 89 74 24 50 8B 34 A8 ",
    "4C 8D 05 ?? ?? ?? ?? ",
    "03 F7 ",
    "48 8D 05 ?? ?? ?? ??"
);
pub const RECRUIT_RATE_BASE_INSN_OFF: usize = 10;
pub const RECRUIT_RATE_BONUS_INSN_OFF: usize = 34;

// ─────────────────────────────────────────────── 純記憶體特徵碼比對引擎

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    bytes: Vec<Option<u8>>,
    anchor: (usize, u8),
}

impl Pattern {
    pub fn parse(pat_str: &str) -> Result<Self, String> {
        let mut bytes = Vec::new();
        for tok in pat_str.split_whitespace() {
            if tok == "?" || tok == "??" {
                bytes.push(None);
            } else if tok.len() == 2 && tok.bytes().all(|b| b.is_ascii_hexdigit()) {
                let v = u8::from_str_radix(tok, 16)
                    .map_err(|_| format!("無效的 AOB 十六進位 token: {tok}"))?;
                bytes.push(Some(v));
            } else {
                return Err(format!("無效的 AOB token: {tok}"));
            }
        }
        if bytes.is_empty() {
            return Err("AOB pattern 不可為空".into());
        }
        let Some(anchor) = bytes.iter().enumerate().find_map(|(i, b)| b.map(|v| (i, v))) else {
            return Err("AOB pattern 不可全為萬用位元組".into());
        };
        Ok(Self { bytes, anchor })
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    #[inline]
    pub fn matches_at(&self, hay: &[u8], off: usize) -> bool {
        let n = self.bytes.len();
        let Some(end) = off.checked_add(n) else {
            return false;
        };
        if end > hay.len() {
            return false;
        }
        let (ai, av) = self.anchor;
        if hay[off + ai] != av {
            return false;
        }
        self.bytes
            .iter()
            .enumerate()
            .all(|(i, x)| x.is_none_or(|v| hay[off + i] == v))
    }

    pub fn find_first(&self, hay: &[u8]) -> Option<usize> {
        let n = self.bytes.len();
        if n == 0 || hay.len() < n {
            return None;
        }
        let limit = hay.len() - n;
        let (ai, av) = self.anchor;
        (0..=limit).find(|&pos| hay[pos + ai] == av && self.matches_at(hay, pos))
    }

    pub fn find_all(&self, hay: &[u8]) -> Vec<usize> {
        let n = self.bytes.len();
        if n == 0 || hay.len() < n {
            return Vec::new();
        }
        let limit = hay.len() - n;
        let (ai, av) = self.anchor;
        let mut out = Vec::new();
        for pos in 0..=limit {
            if hay[pos + ai] == av && self.matches_at(hay, pos) {
                out.push(pos);
            }
        }
        out
    }

    pub fn find_unique(&self, hay: &[u8]) -> Option<usize> {
        let hits = self.find_all(hay);
        if hits.len() == 1 {
            Some(hits[0])
        } else {
            None
        }
    }
}

/// 共用的分段重疊掃描器（同時服務純測試與行程讀取，零重複切塊邏輯）。
///
/// 回傳 `(hits, all_reads_ok)`：若任意 chunk 讀取失敗或短讀，`all_reads_ok` 為 `false`。
fn for_each_chunk<F, R>(
    total_len: usize,
    chunk_size: usize,
    overlap: usize,
    mut read_chunk: R,
    mut on_chunk: F,
) -> bool
where
    R: FnMut(usize, usize) -> Option<Vec<u8>>,
    F: FnMut(usize, &[u8], bool) -> bool,
{
    if chunk_size == 0 || total_len == 0 {
        return false;
    }
    let mut all_ok = true;
    let mut off = 0usize;
    while off < total_len {
        let want = (total_len - off).min(chunk_size.saturating_add(overlap));
        let is_last = off.saturating_add(chunk_size) >= total_len;
        match read_chunk(off, want) {
            Some(buf) if buf.len() == want => {
                if !on_chunk(off, &buf, is_last) {
                    return all_ok;
                }
            }
            _ => {
                all_ok = false;
            }
        }
        off = off.saturating_add(chunk_size);
    }
    all_ok
}

/// 純函式：以固定 `chunk_size` 分段掃描完整 buffer，驗證跨 chunk 邊界零遺漏、零重複。
pub fn scan_chunked_all(hay: &[u8], pat: &Pattern, chunk_size: usize) -> Vec<usize> {
    if hay.len() < pat.len() || chunk_size == 0 {
        return Vec::new();
    }
    let overlap = pat.len().saturating_sub(1);
    let mut out = Vec::new();
    for_each_chunk(
        hay.len(),
        chunk_size,
        overlap,
        |off, want| Some(hay[off..off + want].to_vec()),
        |off, buf, is_last| {
            for q in pat.find_all(buf) {
                if is_last || q < chunk_size {
                    out.push(off + q);
                }
            }
            true
        },
    );
    out
}

// ─────────────────────────────────────────────── RIP-relative / CALL 目標解碼（純函式）

pub fn resolve_rip_in_slice(
    base_addr: usize,
    buf: &[u8],
    insn_off: usize,
    insn_len: usize,
    disp_off: usize,
) -> Option<usize> {
    let d_start = insn_off.checked_add(disp_off)?;
    let d_end = d_start.checked_add(4)?;
    if d_end > buf.len() || insn_off.checked_add(insn_len)? > buf.len() {
        return None;
    }
    let disp = i32::from_le_bytes([
        buf[d_start],
        buf[d_start + 1],
        buf[d_start + 2],
        buf[d_start + 3],
    ]) as isize;
    let next_rip = base_addr.checked_add(insn_off.checked_add(insn_len)?)?;
    let target = next_rip.checked_add_signed(disp)?;
    (target != 0).then_some(target)
}

pub fn resolve_rip_mov_or_lea(base_addr: usize, buf: &[u8], insn_off: usize) -> Option<usize> {
    resolve_rip_in_slice(base_addr, buf, insn_off, 7, 3)
}

pub fn resolve_call_rel32(base_addr: usize, buf: &[u8], insn_off: usize) -> Option<usize> {
    if buf.get(insn_off).copied() != Some(0xE8) {
        return None;
    }
    resolve_rip_in_slice(base_addr, buf, insn_off, 5, 1)
}

/// 在函式開頭 slice 中截斷至 MSVC 函式結尾填充：
/// 優先匹配 `[0xC3, 0xCC]`（`ret; int3`，保留 `ret`），避免誤切指令 `disp32` 內的 `0xCC 0xCC`
/// 亦能處理單一 byte `0xCC` 對齊填充；若無 `[0xC3, 0xCC]` 則退回 `[0xCC, 0xCC]`。
pub fn truncate_at_func_padding(sub: &[u8]) -> &[u8] {
    if let Some(pos) = sub.windows(2).position(|w| w == [0xC3, 0xCC]) {
        &sub[..=pos]
    } else if let Some(pos) = sub.windows(2).position(|w| w == [0xCC, 0xCC]) {
        &sub[..pos]
    } else {
        sub
    }
}

/// 兩段式解析（純 slice 版）：
/// 1. 在 `buf` 中唯一匹配 `caller_pat`，從 `call_off` 解出 5-byte `E8 rel32` callee 位址；
/// 2. 截斷至函式結尾填充後，在 callee 前 `callee_window` bytes 中匹配 `lea_pat`，
///    解出 7-byte `LEA RAX, [rip+disp32]` 目標位址。
pub fn resolve_call_then_lea_in_slice(
    base_addr: usize,
    buf: &[u8],
    caller_pat: &Pattern,
    call_off: usize,
    lea_pat: &Pattern,
    callee_window: usize,
) -> Option<usize> {
    let hit = caller_pat.find_unique(buf)?;
    let call_insn = hit.checked_add(call_off)?;
    let callee_addr = resolve_call_rel32(base_addr, buf, call_insn)?;
    let callee_off = callee_addr.checked_sub(base_addr)?;
    if callee_off >= buf.len() {
        return None;
    }
    let end = callee_off.saturating_add(callee_window).min(buf.len());
    let sub = truncate_at_func_padding(&buf[callee_off..end]);
    let lea_rel = lea_pat.find_first(sub)?;
    resolve_rip_mov_or_lea(callee_addr, sub, lea_rel)
}

pub fn resolve_rip_proc(
    p: &Proc,
    insn_addr: usize,
    insn_len: usize,
    disp_off: usize,
) -> Option<usize> {
    let b = p.read(insn_addr, insn_len)?;
    resolve_rip_in_slice(insn_addr, &b, 0, insn_len, disp_off)
}

// ─────────────────────────────────────────────── 行程程式碼段掃描（嚴格避開 `.xcode`）

fn find_code_in_ranges(
    p: &Proc,
    ranges: &[(usize, usize)],
    pat: &Pattern,
    first_only: bool,
) -> (Vec<usize>, bool) {
    const CHUNK: usize = 64 << 20;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if pat.is_empty() || ranges.is_empty() {
        return (out, false);
    }
    let overlap = pat.len().saturating_sub(1);
    let mut all_ok = true;
    for &(b, sz) in ranges {
        let mut found_first = false;
        let ok = for_each_chunk(
            sz,
            CHUNK,
            overlap,
            |off, want| p.read(b + off, want),
            |off, buf, is_last| {
                if first_only {
                    if let Some(q) = pat.find_first(buf) {
                        out.push(b + off + q);
                        found_first = true;
                        return false;
                    }
                } else {
                    for q in pat.find_all(buf) {
                        if is_last || q < CHUNK {
                            let a = b + off + q;
                            if seen.insert(a) {
                                out.push(a);
                            }
                        }
                    }
                }
                true
            },
        );
        if !ok {
            all_ok = false;
        }
        if found_first {
            return (out, all_ok);
        }
    }
    (out, all_ok)
}

pub fn find_in_module_code(p: &Proc, pat_str: &str) -> Vec<usize> {
    let Ok(pat) = Pattern::parse(pat_str) else {
        return Vec::new();
    };
    let ranges = p.pe_code_ranges();
    find_code_in_ranges(p, &ranges, &pat, false).0
}

pub fn find_unique_in_module(p: &Proc, pat_str: &str) -> Option<usize> {
    let pat = Pattern::parse(pat_str).ok()?;
    let ranges = p.pe_code_ranges();
    let (hits, all_ok) = find_code_in_ranges(p, &ranges, &pat, false);
    (all_ok && hits.len() == 1).then(|| hits[0])
}

// ─────────────────────────────────────────────── 跨版本全域指標解析快取（單次串流＋完整覆蓋驗證）

#[derive(Clone, Debug, Default)]
pub struct ResolvedGlobals {
    pub pid: u32,
    pub base: usize,
    pub koshien_statics: Vec<usize>,
    pub shared_items: Vec<usize>,
    pub star_roots: Vec<usize>,
    pub star_use_ptrs: Vec<usize>,
    pub recruit_rate_bases: Vec<usize>,
    pub recruit_rate_bonuses: Vec<usize>,
    pub koshien_from_aob: bool,
    pub shared_from_aob: bool,
    pub star_root_from_aob: bool,
    pub star_use_from_aob: bool,
    pub star_from_aob: bool,
    pub recruit_rate_from_aob: bool,
}

static RESOLVED_CACHE: Mutex<Option<ResolvedGlobals>> = Mutex::new(None);

pub fn aob_cache_clear() {
    *RESOLVED_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn push_unique(v: &mut Vec<usize>, addr: usize) {
    if addr != 0 && !v.contains(&addr) {
        v.push(addr);
    }
}

fn push_fallback_rvas(v: &mut Vec<usize>, p: &Proc, rvas: &[usize]) {
    for &rva in rvas {
        if let Some(a) = p.base.checked_add(rva) {
            if p.in_module(a) {
                push_unique(v, a);
            }
        }
    }
}

/// 取得（或單次掃描建立）目前行程的靜態全域位址解析結果。
///
/// - **完整覆蓋驗證（`all_reads_ok`）**：僅在所有 `.xdata` 區段皆完整讀取成功時，
///   才認定 `count == 1` 並寫入 PID 快取；若有任一 chunk 讀取失敗或短讀，絕不誤判唯一性亦不快取。
/// - **精準優先**：AOB 唯一解析成功時僅保留該精確位址（不混入歷史版本 RVA 造成誤探或誤寫）；
///   僅在 AOB 未命中時才退回模組範圍內的歷史候選表。
pub fn resolve_globals(p: &Proc) -> ResolvedGlobals {
    if p.base == 0 {
        return ResolvedGlobals::default();
    }
    {
        let g = RESOLVED_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref cached) = *g {
            if cached.pid == p.pid && cached.base == p.base {
                return cached.clone();
            }
        }
    }

    let pat_koshien = Pattern::parse(KOSHIEN_GETTER_AOB).expect("valid KOSHIEN_GETTER_AOB");
    let pat_koshien_legacy =
        Pattern::parse(KOSHIEN_GETTER_LEGACY_AOB).expect("valid KOSHIEN_GETTER_LEGACY_AOB");
    let pat_star = Pattern::parse(STAR_GLOBALS_AOB).expect("valid STAR_GLOBALS_AOB");
    let pat_shared_caller =
        Pattern::parse(SHARED_ITEMS_CALLER_AOB).expect("valid SHARED_ITEMS_CALLER_AOB");
    let pat_shared_lea = Pattern::parse(SHARED_ITEMS_LEA_AOB).expect("valid SHARED_ITEMS_LEA_AOB");
    let pat_recruit =
        Pattern::parse(RECRUIT_RATE_TABLES_AOB).expect("valid RECRUIT_RATE_TABLES_AOB");

    let max_overlap = pat_koshien
        .len()
        .max(pat_koshien_legacy.len())
        .max(pat_star.len())
        .max(pat_shared_caller.len())
        .max(pat_recruit.len())
        .saturating_sub(1);

    let mut koshien_hits = Vec::new();
    let mut koshien_legacy_hits = Vec::new();
    let mut star_hits = Vec::new();
    let mut shared_caller_hits = Vec::new();
    let mut recruit_hits = Vec::new();

    const CHUNK: usize = 64 << 20;
    let ranges = p.pe_code_ranges();
    let mut all_reads_ok = !ranges.is_empty();
    for &(b, sz) in &ranges {
        let range_ok = for_each_chunk(
            sz,
            CHUNK,
            max_overlap,
            |off, want| p.read(b + off, want),
            |off, buf, is_last| {
                for q in pat_koshien.find_all(buf) {
                    if is_last || q < CHUNK {
                        push_unique(&mut koshien_hits, b + off + q);
                    }
                }
                for q in pat_koshien_legacy.find_all(buf) {
                    if is_last || q < CHUNK {
                        push_unique(&mut koshien_legacy_hits, b + off + q);
                    }
                }
                for q in pat_star.find_all(buf) {
                    if is_last || q < CHUNK {
                        push_unique(&mut star_hits, b + off + q);
                    }
                }
                for q in pat_shared_caller.find_all(buf) {
                    if is_last || q < CHUNK {
                        push_unique(&mut shared_caller_hits, b + off + q);
                    }
                }
                for q in pat_recruit.find_all(buf) {
                    if is_last || q < CHUNK {
                        push_unique(&mut recruit_hits, b + off + q);
                    }
                }
                true
            },
        );
        if !range_ok {
            all_reads_ok = false;
        }
    }

    let in_allowed_code = |addr: usize, len: usize| -> bool {
        let Some(end) = addr.checked_add(len) else {
            return false;
        };
        ranges
            .iter()
            .any(|&(rb, rs)| addr >= rb && end <= rb.saturating_add(rs))
    };

    let mut res = ResolvedGlobals {
        pid: p.pid,
        base: p.base,
        ..Default::default()
    };

    // 1. KOSHIEN_STATIC
    if all_reads_ok && koshien_hits.len() == 1 {
        match resolve_rip_proc(p, koshien_hits[0], 7, 3) {
            Some(t) if p.in_module(t) => {
                push_unique(&mut res.koshien_statics, t);
                res.koshien_from_aob = true;
            }
            None => all_reads_ok = false,
            _ => {}
        }
    }
    if !res.koshien_from_aob {
        for insn in koshien_hits {
            if let Some(t) = resolve_rip_proc(p, insn, 7, 3) {
                if p.in_module(t) {
                    push_unique(&mut res.koshien_statics, t);
                }
            }
        }
        for insn in koshien_legacy_hits {
            if let Some(t) = resolve_rip_proc(p, insn, 7, 3) {
                if p.in_module(t) {
                    push_unique(&mut res.koshien_statics, t);
                }
            }
        }
        push_fallback_rvas(&mut res.koshien_statics, p, &KOSHIEN_STATIC_CANDS);
    }

    // 2. STAR_ROOT_STATIC + STAR_USE_PTR
    if all_reads_ok && star_hits.len() == 1 {
        let base_insn = star_hits[0];
        match resolve_rip_proc(p, base_insn, 7, 3) {
            Some(root) if p.in_module(root) => {
                push_unique(&mut res.star_roots, root);
                res.star_root_from_aob = true;
            }
            None => all_reads_ok = false,
            _ => {}
        }
        if let Some(use_insn) = base_insn.checked_add(STAR_GLOBALS_USE_PTR_OFF) {
            match resolve_rip_proc(p, use_insn, 7, 3) {
                Some(use_ptr) if p.in_module(use_ptr) => {
                    push_unique(&mut res.star_use_ptrs, use_ptr);
                    res.star_use_from_aob = true;
                }
                None => all_reads_ok = false,
                _ => {}
            }
        }
    }
    res.star_from_aob = res.star_root_from_aob && res.star_use_from_aob;
    if !res.star_root_from_aob {
        push_fallback_rvas(&mut res.star_roots, p, &STAR_ROOT_CANDS);
    }
    if !res.star_use_from_aob {
        push_fallback_rvas(&mut res.star_use_ptrs, p, &STAR_USE_PTR_CANDS);
    }

    // 3. SHARED_ITEMS（callee 必須完整落在合法 `.xdata` 區段內）
    if all_reads_ok && shared_caller_hits.len() == 1 {
        match resolve_rip_proc(p, shared_caller_hits[0], 5, 1) {
            Some(callee) if in_allowed_code(callee, 128) => match p.read(callee, 128) {
                Some(raw_sub) if raw_sub.len() == 128 => {
                    let sub = truncate_at_func_padding(&raw_sub);
                    if let Some(lea_off) = pat_shared_lea.find_first(sub) {
                        if let Some(target) = resolve_rip_mov_or_lea(callee, sub, lea_off) {
                            if p.in_module(target) {
                                push_unique(&mut res.shared_items, target);
                                res.shared_from_aob = true;
                            }
                        }
                    }
                }
                _ => all_reads_ok = false,
            },
            None => all_reads_ok = false,
            _ => {}
        }
    }
    if !res.shared_from_aob {
        push_fallback_rvas(&mut res.shared_items, p, &SHARED_ITEMS_CANDS);
    }

    // 4. RECRUIT_RATE_BASE / BONUS（`.debug` 唯讀資料表）
    if all_reads_ok && recruit_hits.len() == 1 {
        let m = recruit_hits[0];
        let base_t = m
            .checked_add(RECRUIT_RATE_BASE_INSN_OFF)
            .and_then(|a| resolve_rip_proc(p, a, 7, 3));
        let bonus_t = m
            .checked_add(RECRUIT_RATE_BONUS_INSN_OFF)
            .and_then(|a| resolve_rip_proc(p, a, 7, 3));
        match (base_t, bonus_t) {
            (Some(b_addr), Some(bn_addr)) if p.in_module(b_addr) && p.in_module(bn_addr) => {
                push_unique(&mut res.recruit_rate_bases, b_addr);
                push_unique(&mut res.recruit_rate_bonuses, bn_addr);
                res.recruit_rate_from_aob = true;
            }
            (None, _) | (_, None) => all_reads_ok = false,
            _ => {}
        }
    }
    if !res.recruit_rate_from_aob {
        push_fallback_rvas(&mut res.recruit_rate_bases, p, &RECRUIT_RATE_BASE_CANDS);
        push_fallback_rvas(&mut res.recruit_rate_bonuses, p, &RECRUIT_RATE_BONUS_CANDS);
    }

    if all_reads_ok {
        *RESOLVED_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(res.clone());
    }
    res
}

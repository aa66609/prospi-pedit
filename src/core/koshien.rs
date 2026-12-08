//! 栄冠（高中）模式：靜態指標鏈、部員名單驗證、道具／練習天數／使用上限／全隊批量修改與跨模式共用道具表。

use crate::aob::{aob_cache_clear, resolve_globals};
use crate::player::{
    ball_sig_ok, name_from, read_name, sane_name, write_academic, Player, OFF_BALL, OFF_ITEM,
    OFF_MOOD, OFF_STATS, PLAYER_READ,
};
use crate::process::{plausible_heap, Proc};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

// ─────────────────────────────────────────────── 栄冠結構偏移（2026-11-12 靜態驗證全數未變）

/// `modeobj + 0x185448` ＝ 部員數 (`u32`)
pub const KOSHIEN_COUNT: usize = 0x185448;
/// `modeobj + 0x185450` ＝ 部員 `Player*` 指標陣列起點
pub const KOSHIEN_ARRAY: usize = 0x185450;
/// `modeobj + 0x185438` ＝ 栄冠道具物件指標；物件 `+0x0C` 起為 221 格 `i32` 道具陣列
pub const KOSHIEN_ITEMOBJ: usize = 0x185438;
pub const KOSHIEN_ITEM_N: usize = 221;
/// 道具物件 `+0x382` ＝ 「練習效果提升中」剩餘天數 (`i16`)
pub const KOSHIEN_PRACBUFF: usize = 0x382;
pub const KOSHIEN_PRACBUFF_DAYS: i16 = 9999;

/// 跨模式共用道具表長度（`0..=48`，避開 `0x32`/`0x33` 貨幣格）。
pub const SHARED_ITEM_N: usize = 49;
/// 原生 setter (`0x5FCD350 -> 0x5FCD1C0`) 對 `0..=48` 每格的原生持有上限。
pub const SHARED_ITEM_MAX: u32 = 99;

// ─────────────────────────────────────────────── 栄冠新生招募（49 地區 × 10 候選，2026-11-12 靜態驗證）

pub const RECRUIT_REGION_BASE: usize = 0x185F78;
pub const RECRUIT_REGION_STRIDE: usize = 0x60;
pub const RECRUIT_REGION_N: usize = 49;
pub const RECRUIT_CANDIDATE_N: usize = 10;
pub const RECRUIT_PLAYER_FROM_CANDIDATE: usize = 0x18;
/// `Candidate + 0x10` (`i8`)：`-1` 為尚未球探，`>= 0` 為球探反應層級（`FUN_146688c50`）。
pub const RECRUIT_CAND_STATUS_OFF: usize = 0x10;
/// `Candidate + 0x11` (`u8`)：非 0 表示招募成功（`FUN_146688880`）。
pub const RECRUIT_CAND_SUCCESS_OFF: usize = 0x11;
/// `*(region_base + 0x00) + 0x05` (`u8`)：原生「地區已探索」布林旗標（`FUN_145eedb70`）。
pub const RECRUIT_REGION_EXPLORED_OFF: usize = 0x05;

pub const RECRUIT_REGION_NAMES: [&str; RECRUIT_REGION_N] = [
    "北北海道", "南北海道", "青森", "岩手", "秋田", "山形", "宮城", "福島",
    "茨城", "栃木", "群馬", "埼玉", "千葉", "神奈川", "山梨", "東東京", "西東京",
    "新潟", "長野", "富山", "石川", "福井", "静岡", "愛知", "岐阜", "三重", "滋賀",
    "京都", "大阪", "兵庫", "奈良", "和歌山", "岡山", "廣島", "鳥取", "島根", "山口",
    "香川", "徳島", "愛媛", "高知", "福岡", "佐賀", "長崎", "熊本", "大分", "宮崎",
    "鹿児島", "沖縄",
];

pub fn recruit_region_label(index: usize) -> String {
    RECRUIT_REGION_NAMES
        .get(index)
        .map(|name| format!("{index:02}. {name}"))
        .unwrap_or_else(|| format!("{index:02}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecruitStatus {
    Unscouted,
    Scouted(i8),
    Recruited,
}

impl RecruitStatus {
    pub fn from_raw(status: i8, success: u8) -> Self {
        if success != 0 {
            Self::Recruited
        } else if status >= 0 {
            Self::Scouted(status)
        } else {
            Self::Unscouted
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Recruited => "已招募",
            Self::Scouted(_) => "已球探",
            Self::Unscouted => "未球探",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecruitRegionInfo {
    pub region: usize,
    pub explored: bool,
    pub candidate_count: usize,
}

#[derive(Clone, Debug)]
pub struct RecruitCandidate {
    pub index: usize,
    pub candidate_addr: usize,
    pub status: RecruitStatus,
    pub player: Player,
}

/// 招募成功率 100% 純 `.debug` 資料表原始值（6 個基礎值 + 12 個 `(門檻, 加減分)`）。
pub const RECRUIT_RATE_BASE_ORIG: [i32; 6] = [0, 50, 60, 70, 80, 90];
pub const RECRUIT_RATE_BONUS_ORIG: [i32; 12] = [
    0, 20, 100, 10, 140, 0, 180, -10, 220, -20, 260, -30,
];
pub const RECRUIT_RATE_BASE_PATCHED: [i32; 6] = [0, 100, 100, 100, 100, 100];
pub const RECRUIT_RATE_BONUS_PATCHED: [i32; 12] = [
    0, 20, 100, 10, 140, 10, 180, 10, 220, 10, 260, 10,
];

const ROSTER_MAX: usize = 64;

/// 栄冠 singleton 靜態位址候選清單（AOB 唯一解析成功時僅含精確位址，否則為歷史版本候選表）。
pub fn koshien_static_candidates(p: &Proc) -> Vec<usize> {
    resolve_globals(p).koshien_statics
}

/// 清除 AOB 靜態指標解析快取（重新附加時呼叫）。
pub fn koshien_cache_clear() {
    aob_cache_clear();
}

static MODEOBJ_SCAN: Mutex<Option<(u32, Option<usize>)>> = Mutex::new(None);

/// 清除全記憶體掃描 modeobj 快取（重新附加或主動重掃時呼叫）。
pub fn roster_cache_clear() {
    *MODEOBJ_SCAN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// 僅當快取為「找不到（None）」時清除，讓使用者稍後進入栄冠模式後可重新掃描。
pub fn clear_negative_roster_cache(pid: u32) {
    let mut g = MODEOBJ_SCAN.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(*g, Some((p, None)) if p == pid) {
        *g = None;
    }
}

/// 純函式驗證栄冠道具陣列（221 × `i32`）與練習天數（`i16`）是否落在合理值域。
pub fn koshien_item_obj_buf_valid(items: &[u8], pracbuff_days: i16) -> bool {
    if items.len() < KOSHIEN_ITEM_N * 4 {
        return false;
    }
    let sane_counts = items[..KOSHIEN_ITEM_N * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .all(|c| {
            let v = i32::from_le_bytes(*c);
            (0..=9999).contains(&v)
        });
    sane_counts && (-1..=30_000).contains(&pracbuff_days)
}

/// 驗證 `item_obj` 確實是栄冠道具物件（同時防護 `find_koshien_modeobj` 誤認與 `koshien_item_obj` 指標失效）。
fn koshien_item_obj_valid(p: &Proc, item_obj: usize) -> bool {
    if !plausible_heap(item_obj) || p.in_module(item_obj) {
        return false;
    }
    let Some(items_off) = item_obj.checked_add(0x0C) else {
        return false;
    };
    let Some(prac_off) = item_obj.checked_add(KOSHIEN_PRACBUFF) else {
        return false;
    };
    let Some(items) = p.read(items_off, KOSHIEN_ITEM_N * 4) else {
        return false;
    };
    let Some(days) = p.try_u16_at(prac_off).map(|v| v as i16) else {
        return false;
    };
    koshien_item_obj_buf_valid(&items, days)
}

/// modeobj 的合理性檢查：堆積位址合法、部員數在 `1..=512`，且第一位部員讀得出合法姓名。
fn koshien_modeobj_valid(p: &Proc, m: usize) -> bool {
    if !plausible_heap(m) || p.in_module(m) {
        return false;
    }
    let Some(cnt_addr) = m.checked_add(KOSHIEN_COUNT) else {
        return false;
    };
    let Some(arr_addr) = m.checked_add(KOSHIEN_ARRAY) else {
        return false;
    };
    let Some(n) = p.try_u32_at(cnt_addr).map(|v| v as usize) else {
        return false;
    };
    if n == 0 || n > 512 {
        return false;
    }
    let Some(first) = p.try_u64_at(arr_addr).map(|v| v as usize) else {
        return false;
    };
    if !plausible_heap(first) || p.range_overlaps_module(first, PLAYER_READ) {
        return false;
    }
    sane_name(&read_name(p, first))
}

/// 栄冠的 mode 物件（`[KOSHIEN_STATIC] -> +0x70`），道具與練習效果都掛在它底下。
/// 離開該模式時回傳 `0` 屬正常。**絕不觸發全記憶體掃描**（僅讀取既有快取）。
pub fn koshien_modeobj(p: &Proc) -> usize {
    if p.base == 0 {
        return 0;
    }
    for st in koshien_static_candidates(p) {
        let Some(l1) = p.try_u64_at(st).map(|v| v as usize) else {
            continue;
        };
        if !plausible_heap(l1) || p.in_module(l1) {
            continue;
        }
        let Some(m_ptr) = l1.checked_add(0x70) else {
            continue;
        };
        let Some(m) = p.try_u64_at(m_ptr).map(|v| v as usize) else {
            continue;
        };
        if koshien_modeobj_valid(p, m) {
            return m;
        }
    }
    let cached = *MODEOBJ_SCAN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((pid, Some(m))) = cached {
        if pid == p.pid && koshien_modeobj_valid(p, m) {
            return m;
        }
    }
    0
}

fn looks_like_player(p: &Proc, obj: usize) -> bool {
    if !plausible_heap(obj) {
        return false;
    }
    let Some(raw) = p.read(obj, PLAYER_READ) else {
        return false;
    };
    if raw.len() < PLAYER_READ {
        return false;
    }
    if !ball_sig_ok(&raw[OFF_BALL..OFF_BALL + 36]) {
        return false;
    }
    if !raw[OFF_STATS..OFF_STATS + 8]
        .iter()
        .all(|&v| (1..=127).contains(&v))
    {
        return false;
    }
    sane_name(&name_from(&raw))
}

/// 支援中途取消的全記憶體掃描 `modeobj`（僅掃 `heap_writable_ranges()`，絕不觸及 `.xcode`）。
pub fn find_koshien_modeobj_cancellable(p: &Proc, cancel: &AtomicBool) -> Option<usize> {
    const CHUNK: usize = 64 << 20;
    for (base, size) in p.heap_writable_ranges() {
        let mut off = 0usize;
        while off < size {
            if cancel.load(Ordering::Acquire) {
                return None;
            }
            let want = (size - off).min(CHUNK + ROSTER_MAX * 8 + 16);
            if let Some(buf) = p.read(base + off, want) {
                let rd = |i: usize| u64::from_le_bytes(buf[i..i + 8].try_into().unwrap()) as usize;
                let mut q = 8usize;
                while q + 8 <= buf.len() {
                    let n = u32::from_le_bytes(buf[q - 8..q - 4].try_into().unwrap()) as usize;
                    q += 8;
                    if n == 0 || n > ROSTER_MAX || q - 8 + n * 8 > buf.len() {
                        continue;
                    }
                    let start = q - 8;
                    if !(0..n).all(|i| plausible_heap(rd(start + i * 8))) {
                        continue;
                    }
                    if !(0..n.min(2)).all(|i| looks_like_player(p, rd(start + i * 8))) {
                        continue;
                    }
                    if !(2..n).all(|i| looks_like_player(p, rd(start + i * 8))) {
                        continue;
                    }
                    let Some(m) = (base + off + start).checked_sub(KOSHIEN_ARRAY) else {
                        continue;
                    };
                    if !plausible_heap(m) {
                        continue;
                    }
                    let Some(item_obj) = p.try_u64_at(m + KOSHIEN_ITEMOBJ).map(|v| v as usize)
                    else {
                        continue;
                    };
                    if !koshien_item_obj_valid(p, item_obj) {
                        continue;
                    }
                    return Some(m);
                }
            }
            off += CHUNK;
        }
    }
    None
}

/// 掃描全記憶體找出栄冠的 `modeobj`（指標鏈完全失效時的最後逃生口）。
pub fn find_koshien_modeobj(p: &Proc) -> Option<usize> {
    let never = AtomicBool::new(false);
    find_koshien_modeobj_cancellable(p, &never)
}

/// 指標鏈失效時的逃生口：掃描找 modeobj，結果依 pid 快取（若中途取消則不寫入負快取）。
pub fn koshien_modeobj_scanned_cancellable(p: &Proc, cancel: &AtomicBool) -> usize {
    if p.base == 0 {
        return 0;
    }
    let cached = *MODEOBJ_SCAN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((pid, r)) = cached {
        if pid == p.pid {
            if let Some(m) = r {
                if koshien_modeobj_valid(p, m) {
                    return m;
                }
            } else {
                return 0;
            }
        }
    }
    let r = find_koshien_modeobj_cancellable(p, cancel);
    if !cancel.load(Ordering::Acquire) {
        *MODEOBJ_SCAN.lock().unwrap_or_else(|e| e.into_inner()) = Some((p.pid, r));
    }
    r.unwrap_or(0)
}

pub fn koshien_modeobj_scanned(p: &Proc) -> usize {
    let never = AtomicBool::new(false);
    koshien_modeobj_scanned_cancellable(p, &never)
}

fn koshien_roster_wrapper(p: &Proc) -> usize {
    for root in koshien_static_candidates(p) {
        let Some(mut o) = p.try_u64_at(root).map(|v| v as usize) else {
            continue;
        };
        if !plausible_heap(o) || p.in_module(o) {
            continue;
        }
        let mut ok = true;
        for off in [0x60usize, 0x20, 0x78, 0x08] {
            let Some(ptr_addr) = o.checked_add(off) else {
                ok = false;
                break;
            };
            let Some(next) = p.try_u64_at(ptr_addr).map(|v| v as usize) else {
                ok = false;
                break;
            };
            if !plausible_heap(next) || p.in_module(next) {
                ok = false;
                break;
            }
            o = next;
        }
        if !ok {
            continue;
        }
        let (Some(n_addr), Some(f_addr)) = (o.checked_add(0x08), o.checked_add(0x10)) else {
            continue;
        };
        let Some(n) = p.try_u64_at(n_addr).map(|v| v as usize) else {
            continue;
        };
        if n == 0 || n > 128 {
            continue;
        }
        let Some(first) = p.try_u64_at(f_addr).map(|v| v as usize) else {
            continue;
        };
        if plausible_heap(first)
            && !p.range_overlaps_module(first, PLAYER_READ)
            && sane_name(&read_name(p, first))
        {
            return o;
        }
    }
    0
}

/// 嚴格讀取一個連續指標陣列：任一格讀取失敗或為 0 立即回報 `Err`，避免靜默縮短分母。
fn read_roster_array_strict(p: &Proc, base: usize, n: usize) -> Result<Vec<usize>, String> {
    let Some(bytes_len) = n.checked_mul(8) else {
        return Err("roster 長度溢位".into());
    };
    let Some(raw) = p.read(base, bytes_len) else {
        return Err(format!("讀取 roster 指標陣列 {base:#x} 失敗"));
    };
    if raw.len() < bytes_len {
        return Err(format!("讀取 roster 指標陣列短讀（{}/{bytes_len}）", raw.len()));
    }
    let mut out = Vec::with_capacity(n);
    for (i, c) in raw.as_chunks::<8>().0.iter().enumerate() {
        let ptr = u64::from_le_bytes(*c) as usize;
        if ptr == 0 {
            return Err(format!("榮冠 roster #{i} 的 Player Object 為 0"));
        }
        out.push(ptr);
    }
    Ok(out)
}

/// 僅走高速靜態指標鏈（與既有快取，**絕不觸發 30 秒全記憶體掃描**）讀取栄冠部員名單。
pub fn koshien_roster_fast(p: &Proc) -> Vec<usize> {
    let modeobj = koshien_modeobj(p);
    if modeobj != 0 {
        let n = p.u32_at(modeobj + KOSHIEN_COUNT) as usize;
        if n > 0 && n <= 512 {
            if let Ok(v) = read_roster_array_strict(p, modeobj + KOSHIEN_ARRAY, n) {
                if !v.is_empty() {
                    return v;
                }
            }
        }
    }
    let w = koshien_roster_wrapper(p);
    if w != 0 {
        let n = p.u64_at(w + 0x08) as usize;
        if n > 0 && n <= 128 {
            if let Ok(v) = read_roster_array_strict(p, w + 0x10, n) {
                if !v.is_empty() {
                    return v;
                }
            }
        }
    }
    Vec::new()
}

/// 栄冠模式的部員名單（三層 fallback：`modeobj` → wrapper 鏈 → 可取消全掃描）。
pub fn koshien_roster_cancellable(p: &Proc, cancel: &AtomicBool) -> Vec<usize> {
    let fast = koshien_roster_fast(p);
    if !fast.is_empty() {
        return fast;
    }
    let m = koshien_modeobj_scanned_cancellable(p, cancel);
    if m == 0 {
        return Vec::new();
    }
    let n = p.u32_at(m + KOSHIEN_COUNT) as usize;
    if n == 0 || n > 512 {
        return Vec::new();
    }
    read_roster_array_strict(p, m + KOSHIEN_ARRAY, n).unwrap_or_default()
}

pub fn koshien_roster(p: &Proc) -> Vec<usize> {
    let never = AtomicBool::new(false);
    koshien_roster_cancellable(p, &never)
}

/// 純結構檢查（抽離方便單元測試）：確認 roster 非空、不超過 128、無 0、無重複。
pub fn validate_roster_addrs_basic(list: &[usize]) -> Result<(), String> {
    if list.is_empty() {
        return Err("榮冠球員名單尚未就緒（未在栄冠模式中，或指標鏈尚未就緒）".into());
    }
    if list.len() > 128 {
        return Err(format!("榮冠球員人數異常：{}", list.len()));
    }
    let mut seen = HashSet::with_capacity(list.len());
    for (i, &obj) in list.iter().enumerate() {
        if obj == 0 {
            return Err(format!("榮冠 roster #{i} 的 Player Object 為 0"));
        }
        if !seen.insert(obj) {
            return Err(format!("榮冠 roster #{i} 出現重複 Player Object {obj:#x}"));
        }
    }
    Ok(())
}

fn validate_roster_list(p: &Proc, list: Vec<usize>) -> Result<Vec<usize>, String> {
    validate_roster_addrs_basic(&list)?;
    for (i, &obj) in list.iter().enumerate() {
        if !plausible_heap(obj) || p.range_overlaps_module(obj, PLAYER_READ) {
            return Err(format!("榮冠 roster #{i} 的 Player Object 位址不合法 ({obj:#x})"));
        }
        let name = read_name(p, obj);
        if !sane_name(&name) {
            return Err(format!("榮冠 roster #{i} 的 Player Object 驗證失敗 ({obj:#x})"));
        }
    }
    Ok(list)
}

/// 高速版安全 roster 驗證（僅走指標鏈＋既有快取，**不觸發 30 秒全掃描**）。
pub fn validated_koshien_roster_fast(p: &Proc) -> Result<Vec<usize>, String> {
    validate_roster_list(p, koshien_roster_fast(p))
}

/// 取得「可安全進行全隊修改」的栄冠 roster（含全記憶體掃描 fallback）。
pub fn validated_koshien_roster(p: &Proc) -> Result<Vec<usize>, String> {
    validate_roster_list(p, koshien_roster(p))
}

// ─────────────────────────────────────────────── 栄冠道具／練習天數／共用道具表

/// 栄冠道具物件本體（通過結構驗證才放行，防指標異動時誤寫 884 bytes）。
pub fn koshien_item_obj(p: &Proc) -> Option<usize> {
    let modeobj = koshien_modeobj(p);
    if modeobj == 0 {
        return None;
    }
    let obj = p.try_u64_at(modeobj + KOSHIEN_ITEMOBJ)? as usize;
    koshien_item_obj_valid(p, obj).then_some(obj)
}

pub fn koshien_item_array(p: &Proc) -> Option<usize> {
    koshien_item_obj(p).map(|o| o + 0x0C)
}

pub fn koshien_pracbuff_days(p: &Proc) -> Option<i16> {
    let o = koshien_item_obj(p)?;
    p.try_u16_at(o + KOSHIEN_PRACBUFF).map(|v| v as i16)
}

pub fn set_koshien_pracbuff(p: &Proc, days: i16) -> bool {
    let clamped = days.clamp(-1, 30_000);
    match koshien_item_obj(p) {
        Some(o) => p.write(o + KOSHIEN_PRACBUFF, &clamped.to_le_bytes()),
        None => false,
    }
}

pub fn set_koshien_items(p: &Proc, val: u32) -> bool {
    let clamped = val.min(9999);
    match koshien_item_array(p) {
        Some(a) => {
            let buf: Vec<u8> = (0..KOSHIEN_ITEM_N)
                .flat_map(|_| clamped.to_le_bytes())
                .collect();
            p.write(a, &buf)
        }
        None => false,
    }
}

/// 純函式驗證共用道具表 49 格內容是否合理：
/// - `trusted_aob == true`：允許 49 格皆 `<= 999`（含全 0，相容舊紀錄）。
/// - `trusted_aob == false`（保底 RVA）：要求全部落在原生上限 `0..=99` 且至少 2 格 `> 0`，防誤認無關全域資料。
pub fn shared_items_buf_valid(b: &[u8], trusted_aob: bool) -> bool {
    if b.len() < SHARED_ITEM_N * 4 {
        return false;
    }
    let max_val = if trusted_aob { 999 } else { SHARED_ITEM_MAX };
    let mut nz_count = 0usize;
    for chunk in b[..SHARED_ITEM_N * 4].as_chunks::<4>().0 {
        let v = u32::from_le_bytes(*chunk);
        if v > max_val {
            return false;
        }
        if v > 0 {
            nz_count += 1;
        }
    }
    trusted_aob || nz_count >= 2
}

/// 挑出目前有效的跨模式共用道具表位址。
pub fn shared_items_addr(p: &Proc) -> Option<usize> {
    if p.base == 0 {
        return None;
    }
    let res = resolve_globals(p);
    let cands: &[usize] = if res.shared_from_aob {
        &res.shared_items[..res.shared_items.len().min(1)]
    } else {
        &res.shared_items
    };
    for &a in cands {
        let Some(b) = p.read(a, SHARED_ITEM_N * 4) else {
            continue;
        };
        if shared_items_buf_valid(&b, res.shared_from_aob) {
            return Some(a);
        }
    }
    None
}

/// 跨模式共用道具 49 格全部設成 `val`（自動夾在原生 setter `0x5FCD1C0` 上限 **`0..=99`**）。
pub fn set_shared_items(p: &Proc, val: u32) -> bool {
    if p.base == 0 {
        return false;
    }
    let Some(a) = shared_items_addr(p) else {
        return false;
    };
    let clamped = val.min(SHARED_ITEM_MAX);
    let buf: Vec<u8> = (0..SHARED_ITEM_N)
        .flat_map(|_| clamped.to_le_bytes())
        .collect();
    p.write(a, &buf)
}

/// 直接對已驗證的 roster 切片執行道具／書籍使用次數歸零（無二次讀取 TOCTOU）。
pub fn clear_koshien_roster_use_limits(p: &Proc, roster: &[usize]) -> usize {
    roster
        .iter()
        .filter(|&&o| o.checked_add(OFF_ITEM).is_some_and(|a| p.write(a, &[0, 0])))
        .count()
}

pub fn write_koshien_roster_mood(p: &Proc, roster: &[usize], mood: u8) -> usize {
    if mood > 3 {
        return 0;
    }
    roster
        .iter()
        .filter(|&&o| o.checked_add(OFF_MOOD).is_some_and(|a| p.write(a, &[mood])))
        .count()
}

pub fn write_koshien_roster_academic(p: &Proc, roster: &[usize], val: u8) -> usize {
    roster
        .iter()
        .filter(|&&o| write_academic(p, o, val))
        .count()
}

pub fn clear_koshien_use_limits(p: &Proc) -> usize {
    let Ok(roster) = validated_koshien_roster_fast(p) else {
        return 0;
    };
    clear_koshien_roster_use_limits(p, &roster)
}

pub fn set_koshien_all_mood(p: &Proc, mood: u8) -> usize {
    if mood > 3 {
        return 0;
    }
    let Ok(roster) = validated_koshien_roster_fast(p) else {
        return 0;
    };
    write_koshien_roster_mood(p, &roster, mood)
}

pub fn set_koshien_all_academic(p: &Proc, val: u8) -> usize {
    let Ok(roster) = validated_koshien_roster_fast(p) else {
        return 0;
    };
    write_koshien_roster_academic(p, &roster, val)
}

// ─────────────────────────────────────────────── 栄冠新生招募候選人讀取與 `.debug` 招募表安全控制

/// 讀取指定地區（`0..49`）目前已生成的新生招募候選人（含原生已招募／已球探／未球探狀態）。
/// 沿用現有 AOB＋fallback `koshien_modeobj(p)`，未進入栄冠或未生成（「未初期化」）時回傳空清單。
pub fn recruit_candidates(p: &Proc, region: usize) -> Vec<RecruitCandidate> {
    if region >= RECRUIT_REGION_N || p.base == 0 {
        return Vec::new();
    }
    let m = koshien_modeobj(p);
    if m == 0 {
        return Vec::new();
    }
    let Some(region_base) = m
        .checked_add(RECRUIT_REGION_BASE)
        .and_then(|b| b.checked_add(region * RECRUIT_REGION_STRIDE))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..RECRUIT_CANDIDATE_N {
        let Some(slot_ptr) = region_base.checked_add((i + 1) * 8) else {
            continue;
        };
        let Some(cand) = p.try_u64_at(slot_ptr).map(|v| v as usize) else {
            continue;
        };
        if !plausible_heap(cand) || p.in_module(cand) {
            continue;
        }
        let Some(obj) = cand.checked_add(RECRUIT_PLAYER_FROM_CANDIDATE) else {
            continue;
        };
        if p.range_overlaps_module(obj, PLAYER_READ) {
            continue;
        }
        let Some(player) = Player::load(p, obj) else {
            continue;
        };
        if !sane_name(&player.name) || player.name.trim() == "未初期化" {
            continue;
        }
        let raw_status = cand
            .checked_add(RECRUIT_CAND_STATUS_OFF)
            .and_then(|a| p.try_u8_at(a))
            .map(|b| b as i8)
            .unwrap_or(-1);
        let raw_success = cand
            .checked_add(RECRUIT_CAND_SUCCESS_OFF)
            .and_then(|a| p.try_u8_at(a))
            .unwrap_or(0);
        out.push(RecruitCandidate {
            index: i,
            candidate_addr: cand,
            status: RecruitStatus::from_raw(raw_status, raw_success),
            player,
        });
    }
    out
}

/// 列出目前真正已生成候選名單的地區（附帶原生 `*region_ptr + 0x05` 探索旗標與人數）。
pub fn recruit_available_regions(p: &Proc) -> Vec<RecruitRegionInfo> {
    if p.base == 0 {
        return Vec::new();
    }
    let m = koshien_modeobj(p);
    if m == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for region in 0..RECRUIT_REGION_N {
        let Some(region_base) = m
            .checked_add(RECRUIT_REGION_BASE)
            .and_then(|b| b.checked_add(region * RECRUIT_REGION_STRIDE))
        else {
            continue;
        };
        let explored = p
            .try_u64_at(region_base)
            .map(|v| v as usize)
            .filter(|&meta| plausible_heap(meta) && !p.in_module(meta))
            .and_then(|meta| meta.checked_add(RECRUIT_REGION_EXPLORED_OFF))
            .and_then(|a| p.try_u8_at(a))
            .is_some_and(|v| v != 0);

        let mut count = 0usize;
        for i in 0..RECRUIT_CANDIDATE_N {
            let Some(cand) = region_base
                .checked_add((i + 1) * 8)
                .and_then(|a| p.try_u64_at(a))
                .map(|v| v as usize)
            else {
                continue;
            };
            if !plausible_heap(cand) || p.in_module(cand) {
                continue;
            }
            let Some(obj) = cand.checked_add(RECRUIT_PLAYER_FROM_CANDIDATE) else {
                continue;
            };
            let name = read_name(p, obj);
            if sane_name(&name) && name.trim() != "未初期化" {
                count += 1;
            }
        }
        if count > 0 {
            out.push(RecruitRegionInfo {
                region,
                explored,
                candidate_count: count,
            });
        }
    }
    out
}

fn encode_i32_slice(vals: &[i32]) -> Vec<u8> {
    vals.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn read_i32_table(p: &Proc, addr: usize, count: usize) -> Option<Vec<i32>> {
    let raw = p.read(addr, count * 4)?;
    if raw.len() != count * 4 {
        return None;
    }
    Some(
        raw.as_chunks::<4>()
            .0
            .iter()
            .map(|c| i32::from_le_bytes(*c))
            .collect(),
    )
}

/// 由 `prospi-worker` 獨佔持有的 `.debug` 招募成功率表狀態機：
/// - 首次寫入前即記錄 `(pid, base_addr, bonus_addr)`，即使半途寫入或回滾失敗仍保留 dirty 追蹤。
/// - 寫入與還原皆透過 `Proc::write_ro_data`（嚴格限定非執行唯讀段、檢查保護還原＋回讀驗證）。
#[derive(Clone, Debug, Default)]
pub struct RecruitRatePatchState {
    active: Option<(u32, usize, usize)>,
}

impl RecruitRatePatchState {
    pub fn is_active_for(&self, pid: u32) -> bool {
        matches!(self.active, Some((p, _, _)) if p == pid)
    }

    pub fn active_pid(&self) -> Option<u32> {
        self.active.map(|(pid, _, _)| pid)
    }

    pub fn clear_for_dead_proc(&mut self) {
        self.active = None;
    }

    fn table_state_valid(cur: &[i32], orig: &[i32], patched: &[i32]) -> bool {
        cur.len() == orig.len()
            && cur
                .iter()
                .zip(orig.iter().zip(patched.iter()))
                .all(|(&c, (&o, &pt))| c == o || c == pt)
    }

    /// 解析招募機率表位址；允許原始值、已修補 100% 值或兩者合法部分狀態（支援跨工作階段復原）。
    fn resolve_table_pair(p: &Proc) -> Result<(usize, usize, Vec<i32>, Vec<i32>), String> {
        let res = resolve_globals(p);
        for (&base, &bonus) in res
            .recruit_rate_bases
            .iter()
            .zip(res.recruit_rate_bonuses.iter())
        {
            if let (Some(b), Some(bn)) = (read_i32_table(p, base, 6), read_i32_table(p, bonus, 12)) {
                if Self::table_state_valid(&b, &RECRUIT_RATE_BASE_ORIG, &RECRUIT_RATE_BASE_PATCHED)
                    && Self::table_state_valid(
                        &bn,
                        &RECRUIT_RATE_BONUS_ORIG,
                        &RECRUIT_RATE_BONUS_PATCHED,
                    )
                {
                    return Ok((base, bonus, b, bn));
                }
            }
        }
        Err("招募機率資料表驗證失敗：18 格數值與遊戲原始表或 100% 表皆不符（可能版本已變動或已被外部工具修改）".into())
    }

    /// 附加行程時主動偵測是否存在前一次異常中止遺留的 100% 狀態；若有則接管追蹤以便關閉時自動還原。
    pub fn detect_existing_patch(&mut self, p: &Proc) -> bool {
        if let Ok((base, bonus, b, bn)) = Self::resolve_table_pair(p) {
            let is_patched =
                b.as_slice() != RECRUIT_RATE_BASE_ORIG || bn.as_slice() != RECRUIT_RATE_BONUS_ORIG;
            if is_patched {
                self.active = Some((p.pid, base, bonus));
                return true;
            }
        }
        false
    }

    pub fn enable(&mut self, p: &Proc) -> Result<(), String> {
        if let Some((pid, base, bonus)) = self.active {
            if pid == p.pid {
                let b = read_i32_table(p, base, 6).ok_or("讀不到招募機率基礎表")?;
                let bn = read_i32_table(p, bonus, 12).ok_or("讀不到招募機率加減分表")?;
                if b.as_slice() == RECRUIT_RATE_BASE_PATCHED
                    && bn.as_slice() == RECRUIT_RATE_BONUS_PATCHED
                {
                    return Ok(());
                }
            } else {
                self.active = None;
            }
        }

        let (base, bonus, cur_b, cur_bn) = Self::resolve_table_pair(p)?;
        // 首次寫入前即記錄 dirty 追蹤，避免中途失敗後失去還原能力
        self.active = Some((p.pid, base, bonus));
        if cur_b.as_slice() == RECRUIT_RATE_BASE_PATCHED
            && cur_bn.as_slice() == RECRUIT_RATE_BONUS_PATCHED
        {
            return Ok(());
        }

        let base_bytes = encode_i32_slice(&RECRUIT_RATE_BASE_PATCHED);
        let bonus_bytes = encode_i32_slice(&RECRUIT_RATE_BONUS_PATCHED);
        if cur_b.as_slice() != RECRUIT_RATE_BASE_PATCHED {
            if let Err(e) = p.write_ro_data(base, &base_bytes) {
                if read_i32_table(p, base, 6).as_deref() == Some(&RECRUIT_RATE_BASE_ORIG)
                    && cur_bn.as_slice() == RECRUIT_RATE_BONUS_ORIG
                {
                    self.active = None;
                }
                return Err(format!("寫入招募機率基礎表失敗：{e}"));
            }
        }
        if cur_bn.as_slice() != RECRUIT_RATE_BONUS_PATCHED {
            if let Err(e) = p.write_ro_data(bonus, &bonus_bytes) {
                let orig_base = encode_i32_slice(&RECRUIT_RATE_BASE_ORIG);
                if p.write_ro_data(base, &orig_base).is_ok()
                    && read_i32_table(p, bonus, 12).as_deref() == Some(&RECRUIT_RATE_BONUS_ORIG)
                {
                    self.active = None;
                    return Err(format!("寫入招募機率加減分表失敗（已回滾基礎表）：{e}"));
                }
                return Err(format!(
                    "寫入招募機率加減分表失敗且回滾未完整（已保留還原追蹤，請點恢復原始）：{e}"
                ));
            }
        }
        Ok(())
    }

    pub fn restore(&mut self, p: &Proc) -> Result<bool, String> {
        let (base, bonus, cur_b, cur_bn) = match self.active {
            Some((pid, base, bonus)) if pid == p.pid => {
                let cur_b = read_i32_table(p, base, 6).ok_or("還原前讀不到招募機率基礎表")?;
                let cur_bn =
                    read_i32_table(p, bonus, 12).ok_or("還原前讀不到招募機率加減分表")?;
                (base, bonus, cur_b, cur_bn)
            }
            _ => {
                self.active = None;
                // 無狀態跨工作階段復原：若先前異常結束遺留 100% 表，主動識別並還原
                let Ok((base, bonus, cur_b, cur_bn)) = Self::resolve_table_pair(p) else {
                    return Ok(false);
                };
                if cur_b.as_slice() == RECRUIT_RATE_BASE_ORIG
                    && cur_bn.as_slice() == RECRUIT_RATE_BONUS_ORIG
                {
                    return Ok(false);
                }
                (base, bonus, cur_b, cur_bn)
            }
        };

        if !Self::table_state_valid(&cur_b, &RECRUIT_RATE_BASE_ORIG, &RECRUIT_RATE_BASE_PATCHED)
            || !Self::table_state_valid(
                &cur_bn,
                &RECRUIT_RATE_BONUS_ORIG,
                &RECRUIT_RATE_BONUS_PATCHED,
            )
        {
            return Err("招募機率資料表已被其他外部工具變更，拒絕覆寫還原".into());
        }

        let orig_b = encode_i32_slice(&RECRUIT_RATE_BASE_ORIG);
        let orig_bn = encode_i32_slice(&RECRUIT_RATE_BONUS_ORIG);
        if cur_b.as_slice() != RECRUIT_RATE_BASE_ORIG {
            p.write_ro_data(base, &orig_b)
                .map_err(|e| format!("還原招募機率基礎表失敗：{e}"))?;
        }
        if cur_bn.as_slice() != RECRUIT_RATE_BONUS_ORIG {
            p.write_ro_data(bonus, &orig_bn)
                .map_err(|e| format!("還原招募機率加減分表失敗：{e}"))?;
        }
        self.active = None;
        Ok(true)
    }
}

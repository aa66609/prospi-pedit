//! 明星選手（Star Player）模式：靜態根指標鏈、道具使用次數清零、成長經驗值正反算與同步寫入。

use crate::aob::resolve_globals;
use crate::player::{
    ball_sig_ok, name_from, read_name, sane_name, write_ball, write_pack, write_stat, Ball,
    BALL_EMPTY, N_BALL, OFF_BALL, OFF_DEF, OFF_PACK, OFF_STATS, PLAYER_READ, SPEED_UI_MAX,
};
use crate::process::{plausible_heap, Proc};
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};

// ─────────────────────────────────────────────── 明星模式靜態指標鏈與道具次數

/// `[STAR_ROOT_STATIC] + 0x620` ＝ 明星模式主管理物件 `owner`（`FUN_145caf1e0` 驗證）。
pub const STAR_OWNER_OFF: usize = 0x620;
/// `owner + 0x0E88` ＝ 272-byte 道具使用次數陣列（與 `*[STAR_USE_PTR]` 同址）。
pub const STAR_OWNER_USE_OFF: usize = 0x0E88;
/// `owner + 0x1230` ＝ 明星主角即時 `Player` 物件。
pub const STAR_OWNER_PLAYER_OFF: usize = 0x1230;
/// `owner + 0xC244` ＝ 明星主角 `Growth` 結構（`0xC244 - 0x1230 = 0xB014`）。
pub const STAR_OWNER_GROWTH_OFF: usize = 0xC244;

/// 使用次數陣列長度（`cmp ebx, 0x110`）。
pub const STAR_USE_N: usize = 0x110;
/// 使用次數陣列裡道具佔的區間（index ＝ 道具 ID）。
pub const STAR_USE_RANGE: RangeInclusive<usize> = 3..=9;

fn valid_heap_obj(p: &Proc, a: usize) -> bool {
    plausible_heap(a) && !p.in_module(a)
}

/// 解析明星模式主管理物件 `owner = [[STAR_ROOT_STATIC] + 0x620]`（零掃描）。
///
/// ⚠ **存活與結構雙重驗證**：
/// 離開明星模式時遊戲會在 `0x1459BACB3` 將 `[STAR_ROOT_STATIC]` 歸零，因此此函式一定
/// 驗證 `[STAR_ROOT_STATIC] != 0`、指向合法堆積，且 `owner + 0xC244` 通過 `growth_struct_ok`
/// （無論走 AOB 還是保底路徑），徹底防範離場後的懸空指標與非明星物件誤判。
pub fn star_owner_addr(p: &Proc) -> Option<usize> {
    if p.base == 0 {
        return None;
    }
    let res = resolve_globals(p);
    let cands: &[usize] = if res.star_root_from_aob {
        &res.star_roots[..res.star_roots.len().min(1)]
    } else {
        &res.star_roots
    };
    for &st in cands {
        let Some(root) = p.try_u64_at(st).map(|v| v as usize) else {
            continue;
        };
        if !valid_heap_obj(p, root) {
            continue;
        }
        let Some(owner_ptr) = root.checked_add(STAR_OWNER_OFF) else {
            continue;
        };
        let Some(owner) = p.try_u64_at(owner_ptr).map(|v| v as usize) else {
            continue;
        };
        if !valid_heap_obj(p, owner) {
            continue;
        }
        let Some(g) = owner.checked_add(STAR_OWNER_GROWTH_OFF) else {
            continue;
        };
        if !growth_struct_ok(p, g) {
            continue;
        }
        return Some(owner);
    }
    None
}

fn live_protagonist_valid(p: &Proc, player_addr: usize) -> bool {
    let Some(raw) = p.read(player_addr, PLAYER_READ) else {
        return false;
    };
    raw.len() >= PLAYER_READ
        && ball_sig_ok(&raw[OFF_BALL..OFF_BALL + 36])
        && sane_name(&name_from(&raw))
}

/// 透過靜態指標鏈直接定位明星主角的成長結構（`owner + 0xC244`），零全記憶體掃描。
pub fn star_live_growth(p: &Proc) -> Option<usize> {
    let owner = star_owner_addr(p)?;
    let g = owner.checked_add(STAR_OWNER_GROWTH_OFF)?;
    let pl = g.checked_sub(GROWTH_FROM_PLAYER)?;
    live_protagonist_valid(p, pl).then_some(g)
}

/// 透過靜態指標鏈直接定位明星主角的 `Player` 物件（`owner + 0x1230`），零全記憶體掃描。
pub fn star_live_player(p: &Proc) -> Option<usize> {
    let owner = star_owner_addr(p)?;
    let pl = owner.checked_add(STAR_OWNER_PLAYER_OFF)?;
    live_protagonist_valid(p, pl).then_some(pl)
}

/// 目前有效的明星模式「道具使用次數」陣列位址。
///
/// ⚠ **防 UAF（懸空指標）保護**：
/// 反組譯確認 `STAR_USE_PTR` (`0x1A19A878`) 僅在進入模式時由 `FUN_145caf1e0` 寫入且**永不清除**，
/// 唯有 `STAR_ROOT_STATIC` (`0x141C42B8`) 會在模式卸載（`0x1459BACB3`）時清零。
/// 因此本函式**強制先取得存活且通過 `growth_struct_ok` 驗證的 `owner = star_owner_addr(p)?`**，
/// 算出 `expected = owner + 0x0E88`，再交叉核對 `STAR_USE_PTR`（若非 0 必須與 `expected` 吻合），
/// 徹底根除離開明星模式後寫入已釋放／重用堆積的風險。
pub fn star_use_array(p: &Proc) -> Option<usize> {
    if p.base == 0 {
        return None;
    }
    let owner = star_owner_addr(p)?;
    let expected = owner.checked_add(STAR_OWNER_USE_OFF)?;
    if !valid_heap_obj(p, expected)
        || p.read(expected, STAR_USE_N)
            .is_none_or(|b| b.len() != STAR_USE_N)
    {
        return None;
    }
    let res = resolve_globals(p);
    if res.star_use_from_aob {
        let ptr_slot = *res.star_use_ptrs.first()?;
        let cached = p.try_u64_at(ptr_slot)? as usize;
        if cached != 0 && cached != expected {
            return None;
        }
    }
    Some(expected)
}

/// 明星選手的道具使用次數歸零（只清道具的 `3..=9` 共 7 格，不影響其餘計數器）。
pub fn clear_star_item_uses(p: &Proc) -> bool {
    if p.base == 0 {
        return false;
    }
    let Some(arr) = star_use_array(p) else {
        return false;
    };
    let n = STAR_USE_RANGE.end() - STAR_USE_RANGE.start() + 1;
    let Some(off) = arr.checked_add(*STAR_USE_RANGE.start()) else {
        return false;
    };
    p.write(off, &vec![0u8; n])
}

// ─────────────────────────────────────────────── 成長經驗值常數與純運算公式（2026-11-12 全數驗證未變）

pub const GROWTH_THRESH_OFF: usize = 0x118;
pub const GROWTH_THRESHOLDS: [i32; 8] = [51000, 30000, 16000, 8000, 4000, 2000, 400, 0];
pub const GROWTH_THRESH_OFF2: usize = 0x138;

pub const GROWTH_BASE: [i32; 8] = [90, 80, 70, 60, 50, 40, 20, 0];
pub const GROWTH_DENOM: [i32; 8] = [2400, 2100, 1400, 800, 400, 200, 80, 20];

/// 經驗值 → 能力值（2026-11-12 `FUN_1463c62a0` 的等價實作）。
pub fn stat_for_exp(exp: i32) -> i32 {
    let l = GROWTH_THRESHOLDS.iter().position(|&t| exp >= t).unwrap_or(7);
    let delta = (exp as i64 - GROWTH_THRESHOLDS[l] as i64) / GROWTH_DENOM[l] as i64;
    (GROWTH_BASE[l] as i64 + delta).clamp(0, 99) as i32
}

/// 能力值 → 需要的經驗值（上面那條的反解）。
pub fn exp_for_stat(v: i32) -> i32 {
    let v = v.clamp(0, 99);
    let l = GROWTH_BASE.iter().position(|&b| v >= b).unwrap_or(7);
    GROWTH_THRESHOLDS[l] + (v - GROWTH_BASE[l]) * GROWTH_DENOM[l]
}

pub const GROWTH_EXP_OFF: usize = 0x40;
pub const GROWTH_EXP_N: usize = 10;
pub const GROWTH_EXP_NAMES: [&str; GROWTH_EXP_N] = [
    "對右打擊", "對左打擊", "力量", "速度", "接球",
    "傳球", "臂力", "球速", "耐力", "投手適性",
];
pub const GROWTH_EXP_MAX: i32 = 223600;
pub const GROWTH_FROM_PLAYER: usize = 0xB014;

pub const GROWTH_RESULT_STAT: u8 = 99;
pub const GROWTH_RESULT_SPEED: u16 = 175;
pub const GROWTH_RESULT_STAMINA: u16 = 99;

pub const GROWTH_FIELD_OFF: usize = 0x68;
pub const GROWTH_FIELD_N: usize = 8;
pub const GROWTH_FIELD_MAX: i32 = 72600;

pub const GROWTH_EXTRA_LO: usize = 0x88;
pub const GROWTH_EXTRA_HI: usize = 0x114;
pub const GROWTH_EXTRA_MAX: i32 = 51000;
pub const GROWTH_BALL_OFF: usize = 0x88;
pub const GROWTH_BALL_STRIDE: usize = 12;

pub const STAT_TO_EXP: [i8; 8] = [0, 1, 2, 3, 6, 5, 4, -1];
pub const EXP_IDX_PITCHER_DEF: usize = 9;
pub const EXP_IDX_SPEED: usize = 7;
pub const EXP_IDX_STAMINA: usize = 8;

pub const SPEED_THRESH_OFF: usize = 0x158;
pub const SPEED_THRESHOLDS: [i32; 8] = [70600, 49600, 36100, 28100, 24100, 21600, 20100, 0];
pub const SPEED_BASE: [i32; 8] = [158, 155, 152, 148, 144, 139, 134, 0];
pub const SPEED_DENOM: [i32; 8] = [9000, 7000, 4500, 2000, 1000, 500, 300, 150];
pub const SPEED_MIN: i32 = 80;

/// 純函式：以給定球速門檻表計算目標球速需要的經驗值（i64 中間運算防溢位）。
pub fn exp_for_speed_with_thresholds(th: &[i32; 8], v: i32) -> i32 {
    let v = v.max(SPEED_MIN) as i64;
    let l = SPEED_BASE
        .iter()
        .position(|&b| v >= b as i64)
        .unwrap_or(7);
    let exp = th[l] as i64 + (v - SPEED_BASE[l] as i64) * SPEED_DENOM[l] as i64;
    exp.clamp(0, i32::MAX as i64) as i32
}

/// 純函式：以給定球速門檻表計算經驗值換算後的原生球速（`80..=175`，對齊 `FUN_1463c5270`）。
pub fn speed_for_exp_with_thresholds(th: &[i32; 8], exp: i32) -> i32 {
    let l = th.iter().position(|&t| exp >= t).unwrap_or(7);
    let spd = SPEED_BASE[l] as i64 + (exp as i64 - th[l] as i64) / SPEED_DENOM[l] as i64;
    spd.clamp(SPEED_MIN as i64, SPEED_UI_MAX as i64) as i32
}

/// 單次 RPM 讀取成長結構內的 8 格球速門檻表；若讀取失敗或非單調遞減則回 `None`。
pub fn read_speed_thresholds(p: &Proc, base: usize) -> Option<[i32; 8]> {
    let off = base.checked_add(SPEED_THRESH_OFF)?;
    let b = p.read(off, 32)?;
    if b.len() < 32 {
        return None;
    }
    let mut th = [0i32; 8];
    for (i, slot) in th.iter_mut().enumerate() {
        *slot = i32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
    }
    let monotonic = th.windows(2).all(|w| w[0] > w[1]) && th[7] == 0;
    monotonic.then_some(th)
}

pub fn exp_for_speed(p: &Proc, base: usize, v: i32) -> i32 {
    let th = read_speed_thresholds(p, base).unwrap_or(SPEED_THRESHOLDS);
    exp_for_speed_with_thresholds(&th, v)
}

pub fn speed_for_exp(p: &Proc, base: usize, exp: i32) -> i32 {
    let th = read_speed_thresholds(p, base).unwrap_or(SPEED_THRESHOLDS);
    speed_for_exp_with_thresholds(&th, exp)
}

pub fn exp_for_ball_grade(g: u8) -> i32 {
    GROWTH_THRESHOLDS[7 - g.min(7) as usize]
}

// ─────────────────────────────────────────────── 成長結構驗證與讀寫

pub fn growth_struct_ok(p: &Proc, base: usize) -> bool {
    let want: Vec<u8> = GROWTH_THRESHOLDS
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    for off in [GROWTH_THRESH_OFF, GROWTH_THRESH_OFF2] {
        let Some(addr) = base.checked_add(off) else {
            return false;
        };
        match p.read(addr, want.len()) {
            Some(b) if b == want => {}
            _ => return false,
        }
    }
    true
}

pub fn growth_struct_for(p: &Proc, player: usize) -> Option<usize> {
    let base = player.checked_add(GROWTH_FROM_PLAYER)?;
    growth_struct_ok(p, base).then_some(base)
}

pub fn growth_exp_array(p: &Proc, base: usize) -> Option<[i32; GROWTH_EXP_N]> {
    let off = base.checked_add(GROWTH_EXP_OFF)?;
    let b = p.read(off, GROWTH_EXP_N * 4)?;
    if b.len() < GROWTH_EXP_N * 4 {
        return None;
    }
    let mut out = [0i32; GROWTH_EXP_N];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = i32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
    }
    Some(out)
}

pub fn growth_exp(p: &Proc, base: usize) -> Vec<i32> {
    growth_exp_array(p, base)
        .map(|a| a.to_vec())
        .unwrap_or_else(|| vec![0; GROWTH_EXP_N])
}

pub fn set_growth_exp(p: &Proc, base: usize, val: i32) -> bool {
    if !growth_struct_ok(p, base) {
        return false;
    }
    (0..GROWTH_EXP_N).all(|i| p.write(base + GROWTH_EXP_OFF + i * 4, &val.to_le_bytes()))
}

/// 依原生上限分別灌滿 10 格能力經驗值：一般能力／耐力／投手適性寫 `72600`，球速寫 `223600`。
pub fn set_growth_exp_native_caps(p: &Proc, base: usize) -> bool {
    if !growth_struct_ok(p, base) {
        return false;
    }
    (0..GROWTH_EXP_N).all(|i| {
        let v = if i == EXP_IDX_SPEED {
            GROWTH_EXP_MAX
        } else {
            GROWTH_FIELD_MAX
        };
        p.write(base + GROWTH_EXP_OFF + i * 4, &v.to_le_bytes())
    })
}

pub fn apply_growth_result(p: &Proc, player: usize) -> bool {
    if !sane_name(&read_name(p, player)) {
        return false;
    }
    let Some(pack_off) = player.checked_add(OFF_PACK) else {
        return false;
    };
    let Some(pack) = p.try_u16_at(pack_off) else {
        return false;
    };
    let hi = pack & 0xC000;
    let ok1 = p.write(player + OFF_STATS, &[GROWTH_RESULT_STAT; 8]);
    let ok2 = write_pack(p, player, GROWTH_RESULT_SPEED, GROWTH_RESULT_STAMINA, hi);
    let ok3 = p.write(player + OFF_DEF, &[GROWTH_RESULT_STAT]);
    let ok4 = p.write(player + 0x18, &[GROWTH_RESULT_STAT; 8]);
    ok1 && ok2 && ok3 && ok4
}

pub fn set_field_exp(p: &Proc, base: usize) -> bool {
    if !growth_struct_ok(p, base) {
        return false;
    }
    (0..GROWTH_FIELD_N).all(|i| {
        p.write(
            base + GROWTH_FIELD_OFF + i * 4,
            &GROWTH_FIELD_MAX.to_le_bytes(),
        )
    })
}

pub fn set_ball_exp(p: &Proc, base: usize, slot: usize) -> bool {
    if slot >= N_BALL || !growth_struct_ok(p, base) {
        return false;
    }
    let off = base + GROWTH_BALL_OFF + slot * GROWTH_BALL_STRIDE;
    let n = if slot % 6 == 5 { 2 } else { 3 };
    (0..n).all(|k| p.write(off + k * 4, &GROWTH_EXTRA_MAX.to_le_bytes()))
}

pub fn raise_growth_extra(p: &Proc, base: usize) -> usize {
    if !growth_struct_ok(p, base) {
        return 0;
    }
    let val = GROWTH_EXTRA_MAX;
    let mut n = 0;
    let mut off = GROWTH_EXTRA_LO;
    while off <= GROWTH_EXTRA_HI {
        let Some(cur) = p.try_u32_at(base + off).map(|v| v as i32) else {
            off += 4;
            continue;
        };
        if cur > 0 && cur < val && p.write(base + off, &val.to_le_bytes()) {
            n += 1;
        }
        off += 4;
    }
    n
}

pub fn write_stat_synced(p: &Proc, obj: usize, idx: usize, v: u8) -> bool {
    if idx >= 8 {
        return false;
    }
    let ok = write_stat(p, obj, idx, v);
    if !ok {
        return false;
    }
    if let Some(g) = growth_struct_for(p, obj) {
        let e = STAT_TO_EXP[idx];
        if e >= 0 {
            let exp = exp_for_stat(v as i32);
            return p.write(g + GROWTH_EXP_OFF + e as usize * 4, &exp.to_le_bytes());
        }
    }
    true
}

pub fn write_pack_synced(p: &Proc, obj: usize, speed: u16, stam: u16, hi: u16) -> bool {
    if !write_pack(p, obj, speed, stam, hi) {
        return false;
    }
    if let Some(g) = growth_struct_for(p, obj) {
        let ok_stam = p.write(
            g + GROWTH_EXP_OFF + EXP_IDX_STAMINA * 4,
            &exp_for_stat(stam as i32).to_le_bytes(),
        );
        let ok_spd = p.write(
            g + GROWTH_EXP_OFF + EXP_IDX_SPEED * 4,
            &exp_for_speed(p, g, speed as i32).to_le_bytes(),
        );
        return ok_stam && ok_spd;
    }
    true
}

pub fn write_def_synced(p: &Proc, obj: usize, v: u8) -> bool {
    let Some(off) = obj.checked_add(OFF_DEF) else {
        return false;
    };
    if !p.write(off, &[v]) {
        return false;
    }
    if let Some(g) = growth_struct_for(p, obj) {
        let exp = exp_for_stat(v as i32);
        return p.write(
            g + GROWTH_EXP_OFF + EXP_IDX_PITCHER_DEF * 4,
            &exp.to_le_bytes(),
        );
    }
    true
}

pub fn write_field_synced(p: &Proc, obj: usize, i: usize, v: u8) -> bool {
    if i >= GROWTH_FIELD_N {
        return false;
    }
    let Some(off) = obj.checked_add(0x18 + i) else {
        return false;
    };
    if !p.write(off, &[v]) {
        return false;
    }
    if let Some(g) = growth_struct_for(p, obj) {
        let exp = exp_for_stat(v as i32);
        return p.write(g + GROWTH_FIELD_OFF + i * 4, &exp.to_le_bytes());
    }
    true
}

pub fn write_ball_synced_partial(
    p: &Proc,
    obj: usize,
    slot: usize,
    b: &Ball,
    sync_pw_ct: bool,
    sync_mv: bool,
) -> bool {
    if slot >= N_BALL {
        return false;
    }
    if !write_ball(p, obj, slot, b) {
        return false;
    }
    if b.id == BALL_EMPTY {
        return true;
    }
    if let Some(g) = growth_struct_for(p, obj) {
        let off = g + GROWTH_BALL_OFF + slot * GROWTH_BALL_STRIDE;
        // 非空球種不可寫 0 進稀疏經驗值區（0 代表「項目不存在」），G 級保底寫 1
        let ok1 = if sync_pw_ct {
            let p_exp = exp_for_ball_grade(b.power).max(1);
            let c_exp = exp_for_ball_grade(b.control).max(1);
            p.write(off, &p_exp.to_le_bytes()) && p.write(off + 4, &c_exp.to_le_bytes())
        } else {
            true
        };
        let ok2 = if sync_mv && slot % 6 != 5 {
            let m_exp = exp_for_ball_grade(b.move_).max(1);
            p.write(off + 8, &m_exp.to_le_bytes())
        } else {
            true
        };
        return ok1 && ok2;
    }
    true
}

pub fn write_ball_synced(p: &Proc, obj: usize, slot: usize, b: &Ball) -> bool {
    write_ball_synced_partial(p, obj, slot, b, true, true)
}

pub fn set_growth_target(p: &Proc, base: usize, target: i32) -> bool {
    if !growth_struct_ok(p, base) {
        return false;
    }
    let exp = exp_for_stat(target);
    let ok_stat = (0..GROWTH_EXP_N).all(|i| {
        let v = if i == EXP_IDX_SPEED {
            GROWTH_EXP_MAX
        } else {
            exp
        };
        p.write(base + GROWTH_EXP_OFF + i * 4, &v.to_le_bytes())
    });
    let ok_field =
        (0..GROWTH_FIELD_N).all(|i| p.write(base + GROWTH_FIELD_OFF + i * 4, &exp.to_le_bytes()));
    ok_stat && ok_field
}

// ─────────────────────────────────────────────── 成長結構定位（僅掃堆積，支援取消）

pub const GROWTH_HOT_ZONES: [(usize, usize); 2] =
    [(0x1_0000_0000, 0x1_3000_0000), (0xd000_0000, 0xf000_0000)];

/// 僅走熱區 → 堆積掃描，支援中途取消且絕不碰 `.xcode`。
pub fn find_growth_structs_hot_or_full_cancellable(p: &Proc, cancel: &AtomicBool) -> Vec<usize> {
    let all = p.heap_writable_ranges();
    for (lo, hi) in GROWTH_HOT_ZONES {
        if cancel.load(Ordering::Acquire) {
            return Vec::new();
        }
        let hot: Vec<(usize, usize)> = all
            .iter()
            .copied()
            .filter(|&(b, s)| b.saturating_add(s) > lo && b < hi)
            .collect();
        if hot.is_empty() {
            continue;
        }
        let r = find_growth_in(p, &hot, cancel);
        if !r.is_empty() {
            return r;
        }
    }
    find_growth_in(p, &all, cancel)
}

pub fn find_growth_structs_hot_or_full(p: &Proc) -> Vec<usize> {
    let never = AtomicBool::new(false);
    find_growth_structs_hot_or_full_cancellable(p, &never)
}

pub fn find_growth_structs_fast(p: &Proc) -> Vec<usize> {
    if let Some(g) = star_live_growth(p) {
        return vec![g];
    }
    find_growth_structs_hot_or_full(p)
}

pub fn find_growth_structs(p: &Proc) -> Vec<usize> {
    let never = AtomicBool::new(false);
    find_growth_in(p, &p.heap_writable_ranges(), &never)
}

fn find_growth_in(p: &Proc, ranges: &[(usize, usize)], cancel: &AtomicBool) -> Vec<usize> {
    const CHUNK: usize = 64 << 20;
    let pat: Vec<u8> = GROWTH_THRESHOLDS
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let mut out = Vec::new();
    'outer: for &(base, size) in ranges {
        let mut off = 0usize;
        while off < size {
            if cancel.load(Ordering::Acquire) {
                break 'outer;
            }
            let want = (size - off).min(CHUNK + pat.len());
            if let Some(buf) = p.read(base + off, want) {
                if buf.len() >= pat.len() {
                    for q in 0..=buf.len() - pat.len() {
                        if buf[q] == pat[0] && buf[q..q + pat.len()] == pat[..] {
                            let a = base + off + q;
                            if a >= GROWTH_THRESH_OFF {
                                let b = a - GROWTH_THRESH_OFF;
                                if growth_struct_ok(p, b) {
                                    out.push(b);
                                }
                            }
                        }
                    }
                }
            }
            off += CHUNK;
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

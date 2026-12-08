//! 選手物件結構解析、單項讀寫、球種表、90 特殊能力編解碼、`origlib.json` / `teams.json` 與全記憶體掃描。

use crate::process::Proc;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

// ─────────────────────────────────────────────── 球種表

pub const BALL_EMPTY: u8 = 37;
pub const BALL_ORIGINAL: u8 = 36;
pub const N_BALL: usize = 12;
pub const BALL_MAX_ID: u8 = 45;

pub const BALL_NAMES: &[(u8, &str)] = &[
    (0, "直球"), (1, "飄移快速球"), (2, "二縫線快速球"), (3, "慢速直球"),
    (4, "滑球"), (5, "高速滑球"), (6, "卡特球"), (7, "慢速滑球"),
    (8, "曲球"), (9, "慢速曲球"), (10, "垂直曲球"), (11, "滑曲球"),
    (12, "超慢速曲球"), (13, "彈指曲球"),
    (14, "指叉球"), (15, "掌心球"), (16, "蝴蝶球"), (17, "縱向滑球"),
    (18, "變速球"), (19, "快速指叉球"), (20, "縱向卡特球"), (21, "滑行掌心球"),
    (22, "慢速變速球"),
    (23, "伸卡球"), (24, "螺旋球"), (25, "高速伸卡球"), (26, "高速螺旋球"),
    (27, "慢速伸卡球"), (28, "慢速螺旋球"), (29, "超高速伸卡球"),
    (30, "超高速螺旋球"), (31, "圈指變速球"), (32, "慢速圈指變速球"),
    (33, "噴射球"), (34, "高速噴射球"), (35, "快速下沉球"),
    (36, "原創球種"),
    (38, "真滑球"), (39, "自然噴射球"), (40, "慢速魔球"),
    (41, "強力曲球"), (42, "螺旋指叉球"), (43, "變速指叉球"),
];

const BALL_DIR_RANGES: &[(u8, u8, usize)] = &[
    (0, 3, 5), (4, 7, 0), (8, 13, 1), (14, 22, 2),
    (23, 32, 3), (33, 35, 4), (38, 40, 5),
    (41, 41, 1), (42, 42, 2), (43, 43, 3),
];

pub fn ball_dir(id: u8) -> Option<usize> {
    BALL_DIR_RANGES
        .iter()
        .find(|r| id >= r.0 && id <= r.1)
        .map(|r| r.2)
}

pub fn ball_name(id: u8) -> String {
    if id == BALL_EMPTY {
        return "－（空）".into();
    }
    BALL_NAMES
        .iter()
        .find(|e| e.0 == id)
        .map(|e| e.1.to_string())
        .unwrap_or_else(|| format!("★未知 ID{id}"))
}

pub fn balls_for_dir(dir: usize) -> Vec<u8> {
    let mut v = vec![BALL_EMPTY, BALL_ORIGINAL];
    for &(id, _) in BALL_NAMES {
        if id != BALL_ORIGINAL && ball_dir(id) == Some(dir) {
            v.push(id);
        }
    }
    v
}

pub const JP_ZH: &[(&str, &str)] = &[
    ("カットボール", "卡特球"), ("スイーパー", "橫掃球"), ("スライダー", "滑球"),
    ("ライズカット", "上飄卡特"), ("高速スライダー", "高速滑球"),
    ("縦スライダー", "縱向滑球"),
    ("カーブ", "曲球"), ("高速カーブ", "高速曲球"), ("ナックルカーブ", "彈指曲球"),
    ("マッスルカーブ", "肌肉曲球"), ("オージーカーブ", "OG曲球"),
    ("カツオカーブ", "鰹魚曲球"), ("ジェッスラ", "噴射滑球"), ("スローボール", "慢速球"),
    ("フォーク", "指叉球"), ("フォースラ", "指叉滑球"), ("フォーチェ", "指叉變速"),
    ("ＳＦＦ", "SFF快速指叉"), ("パーム", "掌心球"),
    ("ジャイロスプリット", "螺旋指叉"), ("ジャイロスライダー", "螺旋滑球"),
    ("スプリンカー", "指叉伸卡"), ("河野ボール", "河野球"),
    ("チェンジアップ", "變速球"), ("スプリット", "分指球"),
    ("スプリットチェンジ", "分指變速"), ("スプリーム", "至尊球"),
    ("シンカー", "伸卡球"), ("ツーシーム", "二縫線"), ("ワンシーム", "一縫線"),
    ("こやシン", "小屋伸卡"), ("ツーシームファスト", "二縫線快速球"),
    ("ストレート", "直球"), ("マッスルストレート", "肌肉直球"),
    ("火の玉ストレート", "火球直球"),
];

pub fn zh_name(n: &str) -> String {
    match JP_ZH.iter().find(|e| e.0 == n) {
        Some(e) => format!("{}（{}）", e.1, n),
        None => n.to_string(),
    }
}

pub const LEVELS: [&str; 8] = ["G", "F", "E", "D", "C", "B", "A", "S"];

pub fn lv(n: u8) -> &'static str {
    LEVELS.get(n as usize).copied().unwrap_or("?")
}

pub const DIR_SERIES: [&str; 6] = [
    "滑球系", "曲球系", "指叉球系", "伸卡球系", "噴射球系", "直球系",
];

pub const DIR_UI: [&str; 6] = [
    "右投左 / 左投右",
    "右投左下 / 左投右下",
    "下",
    "右投右下 / 左投左下",
    "右投右 / 左投左",
    "上",
];

pub const DIR_ORDER: [usize; 6] = [5, 0, 1, 2, 3, 4];

// ─────────────────────────────────────────────── 選手物件偏移

pub const OFF_ABIL2: usize = 0x08;
pub const OFF_STATS: usize = 0x20;
pub const OFF_DEF: usize = 0x28;
pub const OFF_PACK: usize = 0x29;
pub const OFF_BALL: usize = 0x30;
pub const OFF_ORIG: usize = 0x54;
pub const OFF_NAME: usize = 0x914;
/// 栄冠／新生候選人「天才」旗標所在 DWORD（`+0xE3C bit1` = `0x0000_0002`；2026-11-12 `FUN_1466772c0`/`3b0` 驗證）。
pub const OFF_TALENT_FLAGS: usize = 0xE3C;
pub const TALENT_FLAG_MASK: u32 = 0x0000_0002;
pub const OFF_GRADE: usize = 0xE50;
pub const OFF_TRUST: usize = 0xE80;
pub const OFF_PERSONALITY: usize = 0xE81;
pub const OFF_MOOD: usize = 0xE82;
pub const OFF_ENERGY: usize = 0xE86;

/// 栄冠球員學力（u8，合法值域 **`25..=75`** / `0x19..=0x4B`）。
pub const OFF_ACADEMIC: usize = 0xE88;
pub const ACADEMIC_MIN: u8 = 25;
pub const ACADEMIC_MAX: u8 = 75;
pub const ACADEMIC_RANKS: [&str; 5] = ["E", "D", "C", "B", "A"];
pub const ACADEMIC_RANK_THRESHOLDS: [u8; 5] = [10, 20, 30, 40, 50];
pub const ACADEMIC_RANK_MIN_VALS: [u8; 5] = [25, 36, 46, 56, 66];
pub const ACADEMIC_MAX_BOOKS: [u8; 5] = [1, 2, 3, 4, 5];

pub fn academic_rank(val: u8) -> u8 {
    let diff = val.wrapping_sub(ACADEMIC_MIN);
    for (r, &th) in ACADEMIC_RANK_THRESHOLDS.iter().enumerate() {
        if diff <= th {
            return r as u8;
        }
    }
    0
}

pub fn academic_rank_name(val: u8) -> &'static str {
    ACADEMIC_RANKS[academic_rank(val) as usize]
}

pub fn academic_max_books(val: u8) -> u8 {
    ACADEMIC_MAX_BOOKS[academic_rank(val) as usize]
}

pub fn academic_for_rank(rank: u8) -> u8 {
    match rank.min(4) {
        0 => 25,
        1 => 36,
        2 => 46,
        3 => 56,
        _ => ACADEMIC_MAX,
    }
}

pub fn write_academic(p: &Proc, obj: usize, val: u8) -> bool {
    let Some(off) = obj.checked_add(OFF_ACADEMIC) else {
        return false;
    };
    let clamped = val.clamp(ACADEMIC_MIN, ACADEMIC_MAX);
    p.write(off, &[clamped])
}

/// 讀取選手「天才」旗標（`+0xE3C bit1`）。
pub fn player_is_talent(p: &Proc, obj: usize) -> bool {
    let Some(off) = obj.checked_add(OFF_TALENT_FLAGS) else {
        return false;
    };
    p.try_u32_at(off)
        .is_some_and(|v| (v & TALENT_FLAG_MASK) != 0)
}

/// 安全寫入選手「天才」旗標（`+0xE3C bit1`）：使用 `try_u32_at` 防讀取失敗時誤抹其餘 31 個旗標位元。
pub fn write_player_talent(p: &Proc, obj: usize, talent: bool) -> bool {
    let Some(off) = obj.checked_add(OFF_TALENT_FLAGS) else {
        return false;
    };
    let Some(old) = p.try_u32_at(off) else {
        return false;
    };
    let new = if talent {
        old | TALENT_FLAG_MASK
    } else {
        old & !TALENT_FLAG_MASK
    };
    p.write(off, &new.to_le_bytes())
}

/// 2026-11-12 實機 `.debug 0x148569810` 能力 S~G 等級門檻：`[90, 80, 70, 60, 50, 40, 20, 0]`。
pub fn stat_grade(v: u8) -> &'static str {
    match v {
        90.. => "S",
        80..=89 => "A",
        70..=79 => "B",
        60..=69 => "C",
        50..=59 => "D",
        40..=49 => "E",
        20..=39 => "F",
        _ => "G",
    }
}

/// 2026-11-12 實機 `.debug 0x14B6DEF48` 招募評價星等門檻（`0..=511` → `1..=5` 星）。
pub fn recruit_eval_stars(v: u16) -> u8 {
    match v {
        0..=39 => 1,
        40..=79 => 2,
        80..=159 => 3,
        160..=239 => 4,
        _ => 5,
    }
}

pub const OFF_RECRUIT_EVAL: usize = 0xE8C;
pub const OFF_ITEM: usize = 0x1511;
pub const OFF_BOOK: usize = 0x1512;

pub const REC: usize = 0xB8;
pub const N_REC: usize = 12;
pub const REC_SLOT: usize = 0x00;
pub const REC_NAME: usize = 0x04;
pub const REC_NAME_MAX: usize = 0x64;
pub const REC_KANA: usize = 0x68;
pub const REC_OFFICIAL: usize = 0x91;
pub const REC_BASE: usize = 0xB4;
pub const REC_UNUSED_SLOT: u32 = 12;

// ─────────────────────────────────────────────── 90 特殊能力（14 bytes = 28 nibbles）

pub const ABIL_OFF: usize = OFF_ABIL2;
pub const ABIL_BYTES: usize = 14;
pub const ABIL_NIBBLES: usize = ABIL_BYTES * 2;
pub const ABIL_LEVELS: [&str; 8] = ["D", "C", "B", "A", "⚠無效", "G", "F", "E"];

pub const ABIL_KNOWN: &[(usize, &str)] = &[
    (0, "短打"), (1, "得分機會"), (2, "犀利度"), (3, "尾勁"),
    (4, "對危機"), (5, "快速投球"),
    (6, "抗壓性"), (7, "對左打者"), (8, "跑壘"), (9, "盜壘"), (10, "抗傷能力"),
];

pub const ABIL_GRADED_BIT3: &[(usize, &str)] = &[
    (0, "巧打型打者"), (1, "壞球追擊"), (2, "高速擊球"), (3, "機會創造者"),
    (4, "界外球纏鬥"), (5, "代打"),
    (6, "逆境"), (7, "觸身球"), (8, "出人意料"), (9, "安打高手"), (10, "滿壘男"),
];

pub const ABIL_GRADED_OPTIONAL: &[usize] = &[2, 3];

pub const ABIL_BITS: &[(usize, u8, &str)] = &[
    (11, 0, "致勝一擊"), (11, 1, "全力的致勝一擊"),
    (11, 2, "對變化球○"), (11, 3, "對直球○"),
    (12, 0, "存在感"), (12, 1, "威壓感[野手]"),
    (12, 2, "廣角打法"), (12, 3, "拉打型打者"),
    (13, 0, "纏鬥"), (13, 1, "三振"),
    (13, 2, "連續開轟"), (13, 3, "再來一發"),
    (14, 0, "擊球反應○"), (14, 1, "擊球反應▼"),
    (14, 2, "短打衝刺○"), (14, 3, "短打衝刺▼"),
    (15, 0, "雷射肩"), (15, 1, "高速雷射肩"),
    (15, 2, "拉鋸戰"), (15, 3, "拉鋸戰✕"),
    (16, 0, "飛球型投手"), (16, 1, "滾地球型投手"),
    (16, 2, "援護○"), (16, 3, "援護✕"),
    (17, 0, "存在感"), (17, 1, "威壓感[投手]"),
    (17, 2, "牽制○"), (17, 3, "牽制◎"),
    (18, 0, "逃遁球"), (18, 1, "容易挨轟"),
    (18, 2, "動搖(輕)"), (18, 3, "動搖(重)"),
    (19, 0, "出手"), (19, 1, "狂野球"),
    (19, 2, "對跑者○"), (19, 3, "對跑者✕"),
    (20, 0, "四壞球(輕)"), (20, 1, "四壞球(重)"),
    (20, 2, "噴射球旋轉(輕)"), (20, 3, "噴射球旋轉(重)"),
    (21, 0, "慢熱型(輕)"), (21, 1, "慢熱型(重)"),
    (21, 2, "球速穩定○"), (21, 3, "球速穩定✕"),
    (22, 0, "近勝情怯(輕)"), (22, 1, "近勝情怯(重)"),
    (22, 2, "內野安打○"), (22, 3, "內野安打✕"),
    (23, 0, "午場比賽"), (23, 1, "晚場比賽"),
    (23, 2, "推打"), (23, 3, "再見英雄"),
    (24, 0, "第一球"), (24, 1, "死守本壘"),
    (24, 2, "守備職人"), (24, 3, "奪三振"),
    (25, 0, "變換檔位"), (25, 1, "攻擊內角"),
    (25, 2, "緊急登板○"), (25, 3, "漸入佳境"),
    (26, 0, "藏球"), (26, 1, "力量分配"),
    (26, 2, "頭部滑壘"), (26, 3, "神之手"),
    (27, 0, "盜壘頭部滑壘"), (27, 1, "衝回本壘"),
    (27, 2, "大場面"), (27, 3, "哥吉拉"),
];

pub fn abil_variant_desc(n: usize, v: u8) -> String {
    let mut out = Vec::new();
    for b in 0..4u8 {
        if v >> b & 1 == 0 {
            continue;
        }
        match ABIL_BITS.iter().find(|e| e.0 == n && e.1 == b) {
            Some(e) => out.push(e.2.to_string()),
            None => out.push(format!("bit{b}?")),
        }
    }
    if out.is_empty() {
        "－".into()
    } else {
        out.join(" + ")
    }
}

pub fn abil_missing(n: usize) -> Vec<u8> {
    (0..4u8)
        .filter(|&b| !ABIL_BITS.iter().any(|e| e.0 == n && e.1 == b))
        .collect()
}

pub const ABIL_UNUSED: &[usize] = &[];

pub const ABIL_SEEN_VALS: [u16; ABIL_NIBBLES] = [
    0x03EF, 0x8BCF, 0x01EF, 0x01EF, // n0..n3
    0x01CF, 0x81EF, 0x01CF, 0x01CF, // n4..n7
    0x038F, 0xCFCF, 0x01EF, 0x5157, // n8..n11
    0xD05F, 0x93BB, 0x903B, 0x101F, // n12..n15
    0xB0BB, 0x0317, 0xB10B, 0xB0FF, // n16..n19
    0x900B, 0x9099, 0x1019, 0x311B, // n20..n23
    0x0337, 0x1FFF, 0x111F, 0x00DD, // n24..n27
];

pub const GRADE_ORDER: [u8; 7] = [3, 2, 1, 0, 7, 6, 5];

pub fn set_nib_buf(b: &mut [u8], n: usize, v: u8) {
    let i = n / 2;
    if i >= b.len() {
        return;
    }
    b[i] = if n.is_multiple_of(2) {
        (b[i] & 0xF0) | (v & 0xF)
    } else {
        (b[i] & 0x0F) | ((v & 0xF) << 4)
    };
}

pub fn compute_max_abil_grades(buf: &mut [u8; ABIL_BYTES]) -> usize {
    let mut n_changed = 0;
    for &n in ABIL_GRADED {
        let cur = abil_nib(buf, n);
        if ABIL_GRADED_OPTIONAL.contains(&n) && cur & 7 == 0 && cur & 8 == 0 {
            continue;
        }
        let bit3 = cur & 8;
        let legal = abil_legal_vals(n);
        for &g in GRADE_ORDER.iter() {
            let want = bit3 | g;
            if want == cur {
                break;
            }
            if want == 0 || legal.contains(&want) {
                set_nib_buf(buf, n, want);
                n_changed += 1;
                break;
            }
        }
    }
    n_changed
}

pub fn max_abil_grades(p: &Proc, obj: usize) -> Option<usize> {
    let off = obj.checked_add(ABIL_OFF)?;
    let raw = p.read(off, ABIL_BYTES)?;
    let mut b: [u8; ABIL_BYTES] = raw.try_into().ok()?;
    let n_changed = compute_max_abil_grades(&mut b);
    p.write(off, &b).then_some(n_changed)
}

pub fn abil_legal_vals(n: usize) -> Vec<u8> {
    if n >= ABIL_NIBBLES {
        return Vec::new();
    }
    (1..16u8)
        .filter(|&v| ABIL_SEEN_VALS[n] >> v & 1 == 1)
        .collect()
}

pub fn abil_illegal_vals(v: &[u8]) -> Vec<(usize, u8)> {
    abil_nibbles(v)
        .iter()
        .enumerate()
        .filter(|&(i, &x)| ABIL_SEEN_VALS[i] >> x & 1 == 0)
        .map(|(i, &x)| (i, x))
        .collect()
}

pub const ABIL_GRADED: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

pub fn abil_is_graded(n: usize) -> bool {
    ABIL_GRADED.contains(&n)
}

pub fn abil_name(n: usize) -> &'static str {
    ABIL_KNOWN
        .iter()
        .find(|e| e.0 == n)
        .map(|e| e.1)
        .unwrap_or("（未確認）")
}

pub fn abil_level(v: u8) -> &'static str {
    ABIL_LEVELS[(v & 7) as usize]
}

pub fn abil_nibbles(b: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(ABIL_NIBBLES);
    for &x in b.iter().take(ABIL_BYTES) {
        v.push(x & 0xF);
        v.push(x >> 4);
    }
    v
}

pub fn abil_nib(b: &[u8], n: usize) -> u8 {
    let i = n / 2;
    let Some(&byte) = b.get(i) else {
        return 0;
    };
    (byte >> if n.is_multiple_of(2) { 0 } else { 4 }) & 0xF
}

/// 硬防呆：此 `(nibble, val)` 是否屬於「已知必當機／非法索引」值（越界或等級格 `4`/`0xC`）。
pub fn abil_val_causes_crash(n: usize, v: u8) -> bool {
    n >= ABIL_NIBBLES || v >= 16 || (abil_is_graded(n) && (v & 7) == 4)
}

/// 嚴格觀察白名單檢查（同時滿足不當機且出現在 1,491 位實測樣本 `ABIL_SEEN_VALS` 中）。
pub fn abil_val_is_safe(n: usize, v: u8) -> bool {
    !abil_val_causes_crash(n, v) && ((ABIL_SEEN_VALS[n] >> v) & 1 == 1)
}

pub fn abil_crash_vals(v: &[u8]) -> Vec<(usize, u8)> {
    abil_nibbles(v)
        .into_iter()
        .enumerate()
        .filter(|&(i, x)| abil_val_causes_crash(i, x))
        .collect()
}

pub fn write_abil_nibble(p: &Proc, obj: usize, n: usize, v: u8) -> bool {
    if abil_val_causes_crash(n, v) {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_ABIL2 + n / 2) else {
        return false;
    };
    let Some(cur) = p.try_u8_at(off) else {
        return false;
    };
    let nv = if n.is_multiple_of(2) {
        (cur & 0xF0) | (v & 0xF)
    } else {
        (cur & 0x0F) | ((v & 0xF) << 4)
    };
    p.write(off, &[nv])
}

// ─────────────────────────────────────────────── 選手資料結構

pub const STAT_NAMES: [&str; 8] = [
    "對右打擊", "對左打擊", "力量", "速度", "臂力", "傳球", "接球", "疲勞消除",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ball {
    pub id: u8,
    pub power: u8,
    pub control: u8,
    pub move_: u8,
}

impl Ball {
    /// 編碼成記憶體內的 3 bytes（空球種強制 `[BALL_EMPTY, 0, 0]`，其餘夾在合法範圍防溢位）。
    pub fn encode(&self) -> [u8; 3] {
        if self.id == BALL_EMPTY {
            [BALL_EMPTY, 0, 0]
        } else {
            let pw = self.power.min(7) * 8 + self.move_.min(7);
            [self.id, pw, self.control.min(7)]
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrigRec {
    pub slot: u32,
    pub name: String,
    pub base: u8,
    pub official: bool,
    pub raw: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Player {
    pub addr: usize,
    pub name: String,
    pub stats: [u8; 8],
    pub field: [u8; 8],
    pub defense: u8,
    pub pos: u8,
    pub catcher: u8,
    pub batting_aggression: u8,
    pub plate_discipline: u8,
    pub popularity: bool,
    pub batting_style: u8,
    pub team: u8,
    pub zone: [i8; ZONE_N],
    pub speed: u16,
    pub stamina: u16,
    pub pack_hi: u16,
    /// 投手 3 項投球特性等級（`P+0x28` DWORD bits 22..30，各 3-bit，供 `overall()` 使用）。
    pub pitch_traits: [u8; 3],
    /// 栄冠／新生候選人「天才」旗標（`P+0xE3C bit1`）。
    pub talent: bool,
    pub grade: u8,
    pub trust: u8,
    pub personality: u8,
    pub mood: u8,
    pub energy: u16,
    pub academic: u8,
    pub recruit_eval: u16,
    pub item: u8,
    pub book: u8,
    pub balls: Vec<Ball>,
    pub recs: Vec<OrigRec>,
    pub abil: [u8; ABIL_BYTES],
}

fn cstr(b: &[u8]) -> String {
    let e = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..e]).into_owned()
}

pub const PLAYER_READ: usize = 0x1520;

pub fn name_from(b: &[u8]) -> String {
    let end = (OFF_NAME + 64).min(b.len());
    if OFF_NAME >= end {
        return String::new();
    }
    let parts: Vec<String> = b[OFF_NAME..end]
        .split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .take(2)
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    parts.join(" ")
}

pub fn read_name(p: &Proc, obj: usize) -> String {
    let Some(off) = obj.checked_add(OFF_NAME) else {
        return String::new();
    };
    match p.read(off, 64) {
        Some(b) => {
            let parts: Vec<String> = b
                .split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .take(2)
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect();
            parts.join(" ")
        }
        None => String::new(),
    }
}

fn is_cjk_or_kana(c: char) -> bool {
    ('\u{3040}'..='\u{30FF}').contains(&c)
        || ('\u{4E00}'..='\u{9FFF}').contains(&c)
        || ('\u{FF66}'..='\u{FF9F}').contains(&c)
}

/// 判斷姓名是否像真實選手（供啟發式記憶體掃描與 roster 篩選）。
///
/// 支援日文假名、漢字、半形片假名、拉丁字母與外援符號（`.`、`-`、`・`、`ー`、`'`、
/// Konami PUA 中點 `U+100003`）；純拉丁字串禁止含數字或 `.` 組合（防誤認 `"Mesh-01"`、`"v1.0"`）。
pub fn sane_name(nm: &str) -> bool {
    let s: String = nm.chars().filter(|c| !c.is_whitespace()).collect();
    let count = s.chars().count();
    if count == 0 || count > 16 || s.contains('\u{FFFD}') {
        return false;
    }
    let has_cjk = s.chars().any(is_cjk_or_kana);
    let has_letter = has_cjk || s.chars().any(|c| c.is_alphabetic());
    if !has_letter {
        return false;
    }
    if has_cjk {
        s.chars().all(|c| {
            is_cjk_or_kana(c)
                || c.is_alphabetic()
                || c.is_ascii_digit()
                || matches!(c, '.' | '-' | '\'' | '・' | 'ー' | '．' | '－' | '\u{100003}')
        })
    } else {
        // 純非日文字名（如純英文登錄名）：禁止數字以過濾引擎內部識別符如 "Mesh-01" / "v1.0"
        s.chars()
            .all(|c| c.is_alphabetic() || matches!(c, '.' | '-' | '\'' | '\u{100003}'))
    }
}

impl Player {
    pub fn load(p: &Proc, obj: usize) -> Option<Player> {
        Player::parse(&p.read(obj, PLAYER_READ)?, obj)
    }

    pub fn parse(b: &[u8], obj: usize) -> Option<Player> {
        if b.len() < PLAYER_READ {
            return None;
        }
        let u8a = |o: usize| b[o];
        let u16a = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let pack = u16::from_le_bytes([b[OFF_PACK], b[OFF_PACK + 1]]);
        let def_dword = u32::from_le_bytes(b[OFF_DEF..OFF_DEF + 4].try_into().ok()?);
        let talent_dword =
            u32::from_le_bytes(b[OFF_TALENT_FLAGS..OFF_TALENT_FLAGS + 4].try_into().ok()?);
        let mut pl = Player {
            addr: obj,
            name: name_from(b),
            defense: u8a(OFF_DEF),
            pos: ((u16::from_le_bytes([b[OFF_POS], b[OFF_POS + 1]]) >> POS_SHIFT) & 0xF) as u8,
            catcher: (u8a(OFF_CATCH) >> CATCH_SHIFT) & 7,
            batting_aggression: u8a(OFF_BATTING_AGGRESSION) & 7,
            plate_discipline: (u8a(OFF_PLATE_DISCIPLINE) >> PLATE_DISCIPLINE_SHIFT) & 7,
            popularity: (u8a(OFF_POPULARITY) & POPULARITY_MASK) == POPULARITY_ON,
            batting_style: batting_style_from_raw(
                u8a(OFF_CATCH),
                u8a(OFF_BATTING_STYLE),
                u8a(OFF_BATTING_SYNC),
            )
            .unwrap_or(BATTING_STYLE_UNKNOWN),
            team: u8a(OFF_TEAM),
            speed: (pack & 0x7F) + 80,
            stamina: (pack >> 7) & 0x7F,
            pack_hi: pack & 0xC000,
            pitch_traits: [
                ((def_dword >> 22) & 7) as u8,
                ((def_dword >> 25) & 7) as u8,
                ((def_dword >> 28) & 7) as u8,
            ],
            talent: (talent_dword & TALENT_FLAG_MASK) != 0,
            grade: u8a(OFF_GRADE),
            trust: u8a(OFF_TRUST),
            personality: u8a(OFF_PERSONALITY),
            mood: u8a(OFF_MOOD),
            energy: u16a(OFF_ENERGY),
            academic: u8a(OFF_ACADEMIC),
            recruit_eval: u16a(OFF_RECRUIT_EVAL),
            item: u8a(OFF_ITEM),
            book: u8a(OFF_BOOK),
            ..Default::default()
        };
        pl.stats.copy_from_slice(&b[OFF_STATS..OFF_STATS + 8]);
        pl.field.copy_from_slice(&b[0x18..0x20]);
        pl.abil.copy_from_slice(&b[OFF_ABIL2..OFF_ABIL2 + ABIL_BYTES]);
        let zraw = u32::from_le_bytes(b[OFF_ZONE..OFF_ZONE + 4].try_into().ok()?);
        for (i, zslot) in pl.zone.iter_mut().enumerate() {
            *zslot = zone_get(zraw, i);
        }
        for k in 0..N_BALL {
            let o = OFF_BALL + k * 3;
            let (id, pw, ct) = (b[o], b[o + 1], b[o + 2]);
            pl.balls.push(Ball {
                id,
                power: pw / 8,
                control: ct,
                move_: pw % 8,
            });
        }
        for i in 0..N_REC {
            let r = &b[OFF_ORIG + i * REC..OFF_ORIG + (i + 1) * REC];
            pl.recs.push(OrigRec {
                slot: u32::from_le_bytes([r[0], r[1], r[2], r[3]]),
                name: cstr(&r[REC_NAME..REC_NAME + REC_NAME_MAX]),
                base: r[REC_BASE],
                official: r[REC_OFFICIAL] == 1
                    || r[REC_KANA..REC_KANA + 8].iter().any(|&v| v != 0),
                raw: r.to_vec(),
            });
        }
        Some(pl)
    }

    pub fn rec_for_slot(&self, slot: usize) -> Option<&OrigRec> {
        self.recs.iter().find(|r| r.slot == slot as u32)
    }

    /// 依 2026-11-12 實機反編譯公式在本地計算總評（`0..=999`；對應 `calc_player_overall`
    /// `FUN_145b6f900(..., modifier=null, param_3=0)`，純本地計算、不呼叫遊戲函式）。
    ///
    /// 已對齊 2026-11-12 兩處實機細節：
    /// 1. `FUN_146197b50` 跳表 `0x1461980e8[0x40]` 直接跳至 `0x1461980db`（`xor eax, eax; ret`），
    ///    故 `id == 0x40`（「哥吉拉」）對總評貢獻為 `0`。
    /// 2. 三組特能迴圈皆先判斷 `special_value(a, id) == 0` 才跳過；若 `v != 0` 且 `special_raw(id, v) == 0`
    ///    （如 `n11=3` / `n12=3` / `n17=3`），實機 `q == 0 && raw >= 0` 會加 `+1`。
    pub fn overall(&self) -> i32 {
        fn rating(v: i32) -> i32 {
            if v > 89 {
                ((v - 90) * 20) / 10 + 101
            } else if v > 79 {
                ((v - 80) * 18) / 10 + 83
            } else if v > 69 {
                ((v - 70) * 16) / 10 + 67
            } else if v > 59 {
                ((v - 60) * 14) / 10 + 53
            } else if v > 49 {
                ((v - 50) * 12) / 10 + 41
            } else if v > 39 {
                ((v - 40) * 11) / 10 + 30
            } else if v > 19 {
                v - 10
            } else {
                v / 2
            }
        }

        fn speed_rating(v: i32) -> i32 {
            if v > 169 {
                ((v - 170) * 24) / 5 + 151
            } else if v > 164 {
                ((v - 165) * 22) / 5 + 129
            } else if v > 159 {
                ((v - 160) * 20) / 5 + 109
            } else if v > 154 {
                ((v - 155) * 18) / 5 + 91
            } else if v > 149 {
                ((v - 150) * 16) / 5 + 75
            } else if v > 144 {
                ((v - 145) * 15) / 5 + 60
            } else if v > 139 {
                ((v - 140) * 14) / 5 + 46
            } else if v > 134 {
                ((v - 135) * 13) / 5 + 33
            } else if v > 129 {
                ((v - 130) * 12) / 5 + 21
            } else if v > 124 {
                ((v - 125) * 11) / 5 + 10
            } else {
                (v * 2 - 240).max(0)
            }
        }

        fn trait_rating(v: u8) -> i32 {
            match v {
                1 | 2 => 1,
                3..=6 => 2,
                7 => 4,
                _ => 0,
            }
        }

        fn signed_bits(v: u8, shift: u8, bits: u8) -> i32 {
            let mask = (1u16 << bits) - 1;
            let x = ((v as u16 >> shift) & mask) as i32;
            let sign = 1i32 << (bits - 1);
            if x & sign != 0 {
                x - (1i32 << bits)
            } else {
                x
            }
        }

        fn special_value(a: &[u8; ABIL_BYTES], id: usize) -> i32 {
            match id {
                0x00 => ((a[0x0d] >> 6) & 1) as i32,
                0x01 => signed_bits(a[0x0b], 4, 2),
                0x02 => signed_bits(a[0x05], 0, 3),
                0x03 => ((a[0] >> 3) & 1) as i32,
                0x04 => (a[0] >> 7) as i32,
                0x05 => ((a[5] >> 4) & 3) as i32,
                0x06 => ((a[1] >> 3) & 1) as i32,
                0x07 => signed_bits(a[0], 0, 3),
                0x08 => signed_bits(a[0], 4, 3),
                0x09 => (a[1] >> 7) as i32,
                0x0a => ((a[2] >> 3) & 1) as i32,
                0x0b => (a[2] >> 7) as i32,
                0x0c => ((a[3] >> 3) & 1) as i32,
                0x0d => signed_bits(a[5], 6, 2),
                0x0e => (a[3] >> 7) as i32,
                0x0f => (a[6] & 3) as i32,
                0x10 => ((a[4] >> 3) & 1) as i32,
                0x11 => (a[4] >> 7) as i32,
                0x12 => signed_bits(a[6], 2, 2),
                0x13 => ((a[5] >> 3) & 1) as i32,
                0x14 => ((a[0x0b] >> 6) & 1) as i32,
                0x15 => signed_bits(a[6], 4, 2),
                0x16 => (a[0x0b] >> 7) as i32,
                0x17 => (a[0x0c] & 1) as i32,
                0x18 => (a[6] >> 6) as i32,
                0x19 => signed_bits(a[7], 6, 2),
                0x1a => ((a[0x0c] >> 3) & 1) as i32,
                0x1b => signed_bits(a[8], 0, 2),
                0x1c => signed_bits(a[8], 2, 2),
                0x1d => ((a[0x0c] >> 4) & 1) as i32,
                0x1e => ((a[8] >> 4) & 3) as i32,
                0x1f => ((a[0x0c] >> 5) & 1) as i32,
                0x20 => (a[8] >> 6) as i32,
                0x21 => signed_bits(a[1], 0, 3),
                0x22 => signed_bits(a[9], 0, 2),
                0x23 => signed_bits(a[1], 4, 3),
                0x24 => signed_bits(a[9], 2, 2),
                0x25 => signed_bits(a[2], 0, 3),
                0x26 => signed_bits(a[2], 4, 3),
                0x27 => signed_bits(a[9], 4, 2),
                0x28 => signed_bits(a[9], 6, 2),
                0x29 => ((a[0x0c] >> 6) & 1) as i32,
                0x2a => signed_bits(a[10], 0, 2),
                0x2b => (a[0x0c] >> 7) as i32,
                0x2c => signed_bits(a[10], 2, 2),
                0x2d => signed_bits(a[10], 4, 2),
                0x2e => signed_bits(a[10], 6, 2),
                0x2f => signed_bits(a[0x0b], 0, 2),
                0x30 => (a[0x0d] & 1) as i32,
                0x31 => ((a[0x0d] >> 1) & 1) as i32,
                0x32 => signed_bits(a[3], 0, 3),
                0x33 => signed_bits(a[3], 4, 3),
                0x34 => ((a[0x0d] >> 2) & 1) as i32,
                0x35 => ((a[0x0d] >> 3) & 1) as i32,
                0x36 => signed_bits(a[0x0b], 2, 2),
                0x37 => signed_bits(a[4], 0, 3),
                0x38 => signed_bits(a[4], 4, 3),
                0x39 => ((a[0x0d] >> 4) & 1) as i32,
                0x3a => ((a[0x0d] >> 5) & 1) as i32,
                0x3b => signed_bits(a[7], 0, 2),
                0x3c => ((a[0x0c] >> 1) & 1) as i32,
                0x3d => signed_bits(a[7], 2, 2),
                0x3e => ((a[7] >> 4) & 3) as i32,
                0x3f => ((a[0x0c] >> 2) & 1) as i32,
                // 2026-11-12 實機跳表 0x1461980e8[0x40] 直接跳至 0x1461980db (xor eax, eax; ret)
                _ => 0,
            }
        }

        fn special_raw(id: usize, v: i32) -> i32 {
            if v == 0 {
                return 0;
            }
            match id {
                0x00 | 0x01 | 0x0e | 0x1b | 0x31 | 0x34 | 0x39 | 0x3a | 0x3c => 10,
                0x02 | 0x26 => v * 15,
                0x03 | 0x1a | 0x1d | 0x21 | 0x23 | 0x30 | 0x3f => 50,
                0x04 => 20,
                0x05 => match v {
                    1 => 25,
                    2 => 50,
                    _ => 0,
                },
                0x06 | 0x40 => 60,
                0x07 | 0x18 | 0x28 | 0x2e | 0x32 | 0x33 | 0x36 | 0x37 | 0x3e => v * 25,
                0x08 | 0x25 | 0x38 | 0x3b => v * 30,
                0x09 | 0x0b | 0x0c | 0x0d | 0x10 | 0x11 | 0x17 | 0x1f | 0x29 | 0x35 => 25,
                0x0a | 0x13 | 0x14 | 0x16 | 0x2b => 15,
                0x0f | 0x1e => match v {
                    1 => 40,
                    2 => 100,
                    _ => 0,
                },
                0x12 => match v {
                    -1 => 40,
                    1 => 100,
                    _ => 0,
                },
                0x15 | 0x22 => match v {
                    -1 => -30,
                    1 => 25,
                    _ => 0,
                },
                0x19 | 0x24 | 0x2a | 0x2c | 0x2d => -25,
                0x1c => v * 50,
                0x20 | 0x3d => v * 10,
                0x27 => match v {
                    -1 => 20,
                    1 => 60,
                    _ => 0,
                },
                0x2f => -40,
                _ => 0,
            }
        }

        fn special_quarter(id: usize, a: &[u8; ABIL_BYTES]) -> i32 {
            let v = special_value(a, id);
            if v == 0 {
                return 0;
            }
            let raw = special_raw(id, v);
            let q = raw / 4;
            if q == 0 {
                if raw >= 0 {
                    1
                } else {
                    -1
                }
            } else {
                q
            }
        }

        fn pitch_power_rating(v: u8) -> i32 {
            match v & 7 {
                1 => 1,
                2 => 3,
                3 => 6,
                4 => 15,
                5 => 30,
                6 => 60,
                7 => 90,
                _ => 0,
            }
        }
        fn pitch_move_bonus(v: u8) -> i32 {
            match v & 7 {
                1 => 1,
                2 => 3,
                3 => 5,
                4 => 12,
                5 => 18,
                6 => 25,
                7 => 32,
                _ => 0,
            }
        }
        fn pitch_control_bonus(v: u8) -> i32 {
            match v & 7 {
                1 => 1,
                2 => 2,
                3 => 4,
                4 => 6,
                5 => 9,
                6 => 12,
                7 => 18,
                _ => 0,
            }
        }

        let stat = |i: usize| self.stats[i].min(99) as i32;
        let pos_rating = |p: usize| -> i32 {
            if p == 0 {
                if self.pos == 0 {
                    self.defense as i32
                } else {
                    0
                }
            } else {
                self.field.get(p - 1).copied().unwrap_or(0) as i32
            }
        };

        let mut common = rating(stat(7)) * 40 / 100;
        for id in [0usize, 1, 2, 0x3d] {
            common += special_quarter(id, &self.abil);
        }

        let cr = rating(stat(0));
        let cl = rating(stat(1));
        let power = rating(stat(2));
        let speed = rating(stat(3));
        let arm = rating(stat(4));
        let throw_ = rating(stat(5));
        let catch = rating(stat(6));

        let mut field_sum = 0;
        for p in 1..=8usize {
            let mut x = rating(pos_rating(p));
            if p as u8 != self.pos {
                x /= 10;
            }
            field_sum += x;
        }

        let mut fielder = ((cl + cr) * 140) / 200
            + power * 160 / 100
            + speed * 50 / 100
            + field_sum * 50 / 100
            + throw_ * 40 / 100
            + catch * 40 / 100
            + arm * 40 / 100;

        let catcher_fit = pos_rating(1);
        if catcher_fit != 0 {
            let catcher_mul = (catcher_fit / 20).clamp(1, 4);
            let call_bonus = match self.catcher {
                1 => 1,
                2 => 3,
                3 => 5,
                4 => 8,
                5 => 12,
                6 => 17,
                7 => 23,
                _ => 0,
            };
            fielder += ((arm / 3) * catcher_fit) / 100 + call_bonus * catcher_mul;
        }

        if self.batting_style != 1 {
            fielder += 3;
        }

        const FIELDER_SPECIALS: &[usize] = &[
            0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10,
            0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
            0x3a, 0x3c, 0x3e, 0x3f, 0x40,
        ];
        for &id in FIELDER_SPECIALS {
            fielder += special_quarter(id, &self.abil);
        }

        if self.pos != 0 {
            return (common + fielder).clamp(0, 999);
        }

        let mut pitcher_base = speed_rating(self.speed as i32);
        pitcher_base += self
            .pitch_traits
            .iter()
            .copied()
            .map(trait_rating)
            .sum::<i32>();
        pitcher_base += rating(self.stamina as i32) * 50 / 100;
        pitcher_base += rating(pos_rating(0)) * 30 / 100;

        let mut pitch_scores = Vec::with_capacity(N_BALL);
        for (slot, b) in self.balls.iter().take(N_BALL).enumerate() {
            let id = b.id & 0x7f;
            if id == BALL_EMPTY {
                continue;
            }
            let mut score = pitch_power_rating(b.power);
            if slot == 5 || slot == 11 {
                score = score * 150 / 100;
            } else if ball_dir(id) != Some(5) {
                score += pitch_move_bonus(b.move_);
            }
            score += pitch_control_bonus(b.control);
            if matches!(id, 2 | 7 | 12 | 22 | 27 | 28 | 32 | 36 | 38 | 39) {
                score += 3;
            } else if matches!(id, 13 | 16 | 41 | 42 | 43) {
                score += 5;
            }
            pitch_scores.push(score);
        }
        pitch_scores.sort_unstable_by(|a, b| b.cmp(a));
        pitch_scores.truncate(10);

        let mut pitch_total = 0;
        for (i, &score) in pitch_scores.iter().enumerate() {
            if score == 0 {
                continue;
            }
            let weight = if i < 3 {
                100
            } else {
                (120 - (i as i32) * 10).max(10)
            };
            pitch_total += score * weight / 100;
        }
        if pitch_total > 300 {
            pitch_total = 300 + (pitch_total - 300) / 2;
        }

        let mut pitcher = pitcher_base + pitch_total - 4;
        const PITCHER_SPECIALS: &[usize] = &[
            0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26,
            0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x32, 0x33, 0x3b,
        ];
        for &id in PITCHER_SPECIALS {
            pitcher += special_quarter(id, &self.abil);
        }

        let best_field = self.field.iter().copied().max().unwrap_or(0) as i32;
        let batting_sum = stat(0) + stat(1) + stat(2);
        if best_field >= 20 && batting_sum >= 150 {
            let w = (best_field + batting_sum) / 8;
            let hybrid = fielder * w / 100 + pitcher * (100 - w / 3) / 100;
            if hybrid > pitcher {
                return (common + hybrid).clamp(0, 999);
            }
        }

        let overall = common + pitcher + throw_ * 20 / 100 + catch * 20 / 100 + arm * 20 / 100;
        overall.clamp(0, 999)
    }

    pub fn ball_label(&self, slot: usize) -> String {
        let Some(b) = self.balls.get(slot) else {
            return "－（空）".into();
        };
        if b.id == BALL_EMPTY {
            return "－（空）".into();
        }
        if b.id == BALL_ORIGINAL {
            return match self.rec_for_slot(slot) {
                Some(r) if !r.name.is_empty() => format!("原創：{}", zh_name(&r.name)),
                _ => "原創（沒有記錄→只會顯示「原創」）".into(),
            };
        }
        let mut s = ball_name(b.id);
        if ball_dir(b.id) != Some(slot % 6) {
            if let Some(d) = ball_dir(b.id) {
                s.push_str(&format!("  ⚠本屬方向{d}"));
            }
        }
        s
    }
}

// ─────────────────────────────────────────────── 基礎寫入（均含越界與溢位防呆）

pub fn write_stat(p: &Proc, obj: usize, idx: usize, v: u8) -> bool {
    if idx >= 8 {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_STATS + idx) else {
        return false;
    };
    p.write(off, &[v])
}

pub fn write_pack(p: &Proc, obj: usize, speed: u16, stam: u16, hi: u16) -> bool {
    let Some(off) = obj.checked_add(OFF_PACK) else {
        return false;
    };
    let sp = speed.clamp(80, 207) - 80;
    let st = stam.min(127);
    let raw = (sp & 0x7F) | ((st & 0x7F) << 7) | (hi & 0xC000);
    p.write(off, &raw.to_le_bytes())
}

pub fn write_ball(p: &Proc, obj: usize, slot: usize, b: &Ball) -> bool {
    if slot >= N_BALL {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_BALL + slot * 3) else {
        return false;
    };
    p.write(off, &b.encode())
}

pub fn write_rec(p: &Proc, obj: usize, idx: usize, raw: &[u8], slot: usize) -> bool {
    if idx >= N_REC || slot >= N_BALL {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_ORIG + idx * REC) else {
        return false;
    };
    let mut r = raw.to_vec();
    r.resize(REC, 0);
    r[..4].copy_from_slice(&(slot as u32).to_le_bytes());
    p.write(off, &r)
}

pub fn find_rec_index(p: &Proc, obj: usize, slot: usize) -> Option<usize> {
    if slot >= N_BALL {
        return None;
    }
    let mut free = None;
    for i in 0..N_REC {
        let off = obj.checked_add(OFF_ORIG + i * REC + REC_SLOT)?;
        let s = p.try_u32_at(off)?;
        if s == slot as u32 {
            return Some(i);
        }
        if s >= REC_UNUSED_SLOT && free.is_none() {
            free = Some(i);
        }
    }
    free
}

pub fn clear_rec(p: &Proc, obj: usize, idx: usize) -> bool {
    if idx >= N_REC {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_ORIG + idx * REC) else {
        return false;
    };
    let mut r = vec![0u8; REC];
    r[..4].copy_from_slice(&REC_UNUSED_SLOT.to_le_bytes());
    r[REC_BASE] = BALL_EMPTY;
    p.write(off, &r)
}

/// 清除所有指向指定球種 `slot` 的原創球種記錄，並明確區分讀取／寫入錯誤與「無相符記錄」。
pub fn clear_recs_for_slot_checked(p: &Proc, obj: usize, slot: usize) -> Result<usize, String> {
    if slot >= N_BALL {
        return Err(format!("球種 slot 越界：{slot}"));
    }
    let mut cleared = 0;
    for i in 0..N_REC {
        let Some(off) = obj.checked_add(OFF_ORIG + i * REC + REC_SLOT) else {
            return Err("原創球種記錄位址溢位".into());
        };
        let Some(s) = p.try_u32_at(off) else {
            return Err(format!("讀取原創球種記錄格 #{i} 失敗"));
        };
        if s == slot as u32 {
            if !clear_rec(p, obj, i) {
                return Err(format!("清除原創球種記錄格 #{i} 失敗"));
            }
            cleared += 1;
        }
    }
    Ok(cleared)
}

pub fn clear_recs_for_slot(p: &Proc, obj: usize, slot: usize) -> usize {
    clear_recs_for_slot_checked(p, obj, slot).unwrap_or(0)
}

// ─────────────────────────────────────────────── 全記憶體掃描選手物件（僅掃堆積，絕不碰 `.xcode`）

pub fn ball_sig_ok(b: &[u8]) -> bool {
    if b.len() < 36 || b[15] == BALL_EMPTY || b[15] > BALL_MAX_ID {
        return false;
    }
    let mut has_empty = false;
    for k in 0..N_BALL {
        let (id, pw, ct) = (b[k * 3], b[k * 3 + 1], b[k * 3 + 2]);
        if id > BALL_MAX_ID || pw > 63 || ct > 7 {
            return false;
        }
        if id == BALL_EMPTY {
            if pw != 0 || ct != 0 {
                return false;
            }
            has_empty = true;
        }
    }
    if !has_empty {
        return false;
    }
    for k in 0..6 {
        if b[k * 3] == BALL_EMPTY && b[(k + 6) * 3] != BALL_EMPTY {
            return false;
        }
    }
    true
}

pub fn scan_players(p: &Proc, progress: impl FnMut(usize, usize)) -> Vec<Player> {
    let ranges = p.heap_writable_ranges();
    scan_players_in(p, &ranges, progress)
}

pub fn scan_players_in(
    p: &Proc,
    ranges: &[(usize, usize)],
    progress: impl FnMut(usize, usize),
) -> Vec<Player> {
    let never_cancel = AtomicBool::new(false);
    scan_players_in_cancellable(p, ranges, &never_cancel, progress)
}

/// 支援中途取消的堆積選手掃描（嚴格僅掃 `heap_writable_ranges()`，絕不觸及 `.xcode`）。
pub fn scan_players_cancellable(
    p: &Proc,
    cancel: &AtomicBool,
    progress: impl FnMut(usize, usize),
) -> Vec<Player> {
    let ranges = p.heap_writable_ranges();
    scan_players_in_cancellable(p, &ranges, cancel, progress)
}

pub fn scan_players_in_cancellable(
    p: &Proc,
    ranges: &[(usize, usize)],
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
) -> Vec<Player> {
    const CHUNK: usize = 64 << 20;
    const OVER: usize = 0x1000;
    let total: usize = ranges.iter().map(|r| r.1).sum();
    let mut done = 0usize;
    let mut seen: HashSet<usize> = HashSet::new();
    let mut out = Vec::new();

    'outer: for &(base, size) in ranges {
        let mut off = 0usize;
        while off < size {
            if cancel.load(Ordering::Acquire) {
                break 'outer;
            }
            let step = (size - off).min(CHUNK);
            let want = (size - off).min(CHUNK + OVER);
            if let Some(buf) = p.read(base + off, want) {
                if buf.len() >= 36 + OFF_BALL {
                    let lim = buf.len() - 36;
                    for q in OFF_BALL..=lim {
                        if !ball_sig_ok(&buf[q..q + 36]) {
                            continue;
                        }
                        let ob = q - OFF_BALL;
                        if !buf[ob + OFF_STATS..ob + OFF_STATS + 8]
                            .iter()
                            .all(|&v| (1..=127).contains(&v))
                        {
                            continue;
                        }
                        let addr = base + off + ob;
                        if !seen.insert(addr) {
                            continue;
                        }
                        let Some(raw) = p.read(addr, PLAYER_READ) else {
                            continue;
                        };
                        if raw.len() < PLAYER_READ || !sane_name(&name_from(&raw)) {
                            continue;
                        }
                        if let Some(pl) = Player::parse(&raw, addr) {
                            out.push(pl);
                        }
                    }
                }
            }
            off += step;
            done += step;
            progress(done >> 20, total >> 20);
        }
    }
    drop_inner_copies(&mut out);
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn drop_inner_copies(v: &mut Vec<Player>) {
    let by: HashMap<usize, String> = v.iter().map(|p| (p.addr, p.name.clone())).collect();
    v.retain(|p| {
        p.addr < REC_INNER || by.get(&(p.addr - REC_INNER)).is_none_or(|n| *n != p.name)
    });
}

// ─────────────────────────────────────────────── 原創球種庫（origlib.json）

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibEntry {
    pub name: String,
    pub slot: usize,
    pub dir: usize,
    pub base: u8,
    pub kind: String,
    pub holder: String,
    pub raw: Vec<u8>,
}

pub fn merge_recs_into_lib(lib: &mut Vec<LibEntry>, players: &[Player]) -> usize {
    let mut added = 0;
    for pl in players {
        for r in &pl.recs {
            if r.slot as usize >= N_BALL
                || r.raw.len() != REC
                || r.name.is_empty()
                || r.name.contains('\u{FFFD}')
                || lib.iter().any(|e| e.name == r.name)
            {
                continue;
            }
            lib.push(LibEntry {
                name: r.name.clone(),
                slot: r.slot as usize,
                dir: r.slot as usize % 6,
                base: r.base,
                kind: if r.official { "官方" } else { "自訂" }.to_string(),
                holder: pl.name.clone(),
                raw: r.raw.clone(),
            });
            added += 1;
        }
    }
    if added > 0 {
        lib.sort_by(|a, b| a.dir.cmp(&b.dir).then_with(|| a.name.cmp(&b.name)));
    }
    added
}

pub fn parse_lib_json_checked(txt: &str) -> Result<Vec<LibEntry>, String> {
    let v: serde_json::Value =
        serde_json::from_str(txt).map_err(|e| format!("origlib.json 語法解析失敗：{e}"))?;
    let arr = v
        .as_array()
        .ok_or_else(|| "origlib.json 根元素必須是 JSON 陣列".to_string())?;
    let mut out = Vec::new();
    for e in arr {
        let hex = e["hex"].as_str().unwrap_or("").trim();
        let bytes = hex.as_bytes();
        if bytes.len() != REC * 2 || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let mut raw = Vec::with_capacity(REC);
        for chunk in bytes.as_chunks::<2>().0 {
            let s = std::str::from_utf8(chunk).unwrap();
            if let Ok(b) = u8::from_str_radix(s, 16) {
                raw.push(b);
            }
        }
        if raw.len() != REC {
            continue;
        }
        let slot = e["slot"].as_u64().unwrap_or(0) as usize;
        let dir = e["dir"].as_u64().unwrap_or((slot % 6) as u64) as usize;
        if slot >= N_BALL || dir >= 6 {
            continue;
        }
        out.push(LibEntry {
            name: e["name"].as_str().unwrap_or("").to_string(),
            slot,
            dir,
            base: e["base"].as_u64().unwrap_or(0) as u8,
            kind: e["kind"].as_str().unwrap_or("").to_string(),
            holder: e["holder"].as_str().unwrap_or("").to_string(),
            raw,
        });
    }
    out.sort_by(|a, b| a.dir.cmp(&b.dir).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

pub fn parse_lib_json(txt: &str) -> Vec<LibEntry> {
    parse_lib_json_checked(txt).unwrap_or_default()
}

pub fn serialize_lib_json(lib: &[LibEntry]) -> Result<String, String> {
    let arr: Vec<serde_json::Value> = lib
        .iter()
        .map(|e| {
            let hex: String = e.raw.iter().map(|b| format!("{b:02x}")).collect();
            serde_json::json!({
                "name": e.name, "slot": e.slot, "dir": e.dir,
                "base": e.base, "kind": e.kind, "holder": e.holder, "hex": hex,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::Value::Array(arr)).map_err(|e| e.to_string())
}

pub fn save_lib(path: &std::path::Path, lib: &[LibEntry]) -> Result<(), String> {
    let txt = serialize_lib_json(lib)?;
    std::fs::write(path, txt).map_err(|e| format!("寫入 {} 失敗：{e}", path.display()))
}

pub fn origlib_path() -> std::path::PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let cands = [
        exe_dir.join("origlib.json"),
        exe_dir.join("../../origlib.json"),
        exe_dir.join("../../../memtool/origlib.json"),
        std::path::PathBuf::from("origlib.json"),
    ];
    for c in &cands {
        if c.exists() {
            return c.clone();
        }
    }
    cands.into_iter().next().unwrap()
}

pub fn origlib_save_path() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("origlib.json")))
        .unwrap_or_else(|| std::path::PathBuf::from("origlib.json"))
}

pub fn load_lib_checked(path: &std::path::Path) -> Result<Vec<LibEntry>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => parse_lib_json_checked(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("讀取 {} 失敗：{e}", path.display())),
    }
}

pub fn load_lib(path: &std::path::Path) -> Vec<LibEntry> {
    load_lib_checked(path).unwrap_or_default()
}

// ─────────────────────────────────────────────── 隊伍表（teams.json）

pub const OFF_TEAM: usize = 0xA16;
pub const REC_INNER: usize = 0x1CB0;

pub const DEFAULT_TEAMS: [(u8, &str); 38] = [
    (0, "巨人"), (1, "中日"), (2, "廣島"), (3, "養樂多"),
    (4, "DeNA"), (5, "阪神"), (6, "樂天"), (7, "日本火腿"),
    (8, "西武"), (9, "歐力士"), (10, "羅德"), (11, "軟銀"),
    (31, "日本代表"), (32, "韓國"), (35, "古巴"), (36, "墨西哥"),
    (37, "澳洲"), (38, "尼加拉瓜"), (39, "美國"), (40, "加拿大"),
    (41, "委內瑞拉"), (42, "義大利"), (43, "多明尼加"), (44, "波多黎各"),
    (45, "巴拿馬"), (46, "荷蘭"), (47, "哥倫比亞"), (48, "以色列"),
    (49, "捷克"), (50, "英國"), (51, "巴西"), (52, "台灣"),
    (53, "日本代表 2006"), (54, "日本代表 2009"),
    (55, "日本代表 2023"), (56, "日本代表 2026"),
    (65, "栄冠（自校）"), (66, "選手池（非球隊）"),
];

pub fn teams_path() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("teams.json")))
        .unwrap_or_else(|| std::path::PathBuf::from("teams.json"))
}

pub fn load_teams(path: &std::path::Path) -> HashMap<u8, String> {
    let mut out: HashMap<u8, String> = DEFAULT_TEAMS
        .iter()
        .map(|&(k, v)| (k, v.to_string()))
        .collect();
    let Ok(txt) = std::fs::read_to_string(path) else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) else {
        return out;
    };
    for (k, val) in v.as_object().into_iter().flatten() {
        if let (Ok(id), Some(s)) = (k.parse::<u8>(), val.as_str()) {
            if !s.is_empty() {
                out.insert(id, s.to_string());
            }
        }
    }
    out
}

pub fn save_teams(path: &std::path::Path, m: &HashMap<u8, String>) -> Result<(), String> {
    let mut keys: Vec<_> = m.keys().copied().collect();
    keys.sort();
    let obj: serde_json::Map<String, serde_json::Value> = keys
        .iter()
        .map(|k| (k.to_string(), serde_json::Value::String(m[k].clone())))
        .collect();
    let txt = serde_json::to_string_pretty(&serde_json::Value::Object(obj))
        .map_err(|e| e.to_string())?;
    std::fs::write(path, txt).map_err(|e| format!("寫入 {} 失敗：{e}", path.display()))
}

// ─────────────────────────────────────────────── 野手風格／彈道／捕手／九宮格／守備位置

pub const OFF_BATTING_AGGRESSION: usize = 0xA5B;
pub const OFF_BATTING_AGGRESSION_SYNC: usize = 0x10AE;
pub const OFF_PLATE_DISCIPLINE: usize = 0xA53;
pub const PLATE_DISCIPLINE_SHIFT: u32 = 3;
pub const PLATE_DISCIPLINE_MASK: u8 = 0x38;
pub const OFF_PLATE_DISCIPLINE_SYNC: usize = 0x10AA;

pub const OFF_POPULARITY: usize = OFF_POS;
pub const POPULARITY_MASK: u8 = 0x07;
pub const POPULARITY_OFF: u8 = 0x01;
pub const POPULARITY_ON: u8 = 0x02;
pub const OFF_POPULARITY_SYNC: usize = 0x10B6;

pub const OFF_BATTING_STYLE: usize = 0x2D;
pub const OFF_BATTING_SYNC: usize = 0xFB6;
pub const BATTING_STYLE_UNKNOWN: u8 = 0xFF;
pub const BATTING_STYLE_NAMES: [&str; 7] = [
    "滾地球型", "低仰角", "中仰角", "高仰角", "平飛球強襲", "力量型打者", "全壘打藝術家",
];
pub const BATTING_STYLE_RAW: [(bool, u8, u8); 7] = [
    (false, 0, 0),
    (true, 0, 1),
    (true, 1, 3),
    (false, 2, 4),
    (false, 1, 2),
    (true, 2, 5),
    (false, 3, 6),
];

pub const OFF_CATCH: usize = 0x2C;
pub const CATCH_SHIFT: u32 = 4;

pub const OFF_ZONE: usize = 0xA50;
pub const ZONE_N: usize = 9;

pub const OFF_POS: usize = 0xA30;
pub const POS_SHIFT: u32 = 3;
pub const POS_NAMES: [&str; 9] = ["P", "C", "1B", "2B", "3B", "SS", "LF", "CF", "RF"];

pub const SPEED_UI_MAX: u16 = 175;
pub const STAT_UI_MAX: u8 = 99;
pub const FIELD_NAMES: [&str; 8] = [
    "捕手", "一壘手", "二壘手", "三壘手", "游擊手", "左外野手", "中外野手", "右外野手",
];

pub fn write_catcher(p: &Proc, obj: usize, v: u8) -> bool {
    if v > 7 {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_CATCH) else {
        return false;
    };
    let Some(cur) = p.try_u8_at(off) else {
        return false;
    };
    let nv = (cur & !(7 << CATCH_SHIFT)) | ((v & 7) << CATCH_SHIFT);
    p.write(off, &[nv])
}

pub fn write_batting_aggression(p: &Proc, obj: usize, grade: u8) -> bool {
    if grade > 6 {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_BATTING_AGGRESSION) else {
        return false;
    };
    let Some(a) = p.try_u8_at(off) else {
        return false;
    };
    let na = (a & !0x07) | (grade & 0x07);
    p.write(off, &[na])
}

pub fn write_plate_discipline(p: &Proc, obj: usize, grade: u8) -> bool {
    if grade > 6 {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_PLATE_DISCIPLINE) else {
        return false;
    };
    let Some(a) = p.try_u8_at(off) else {
        return false;
    };
    let na = (a & !PLATE_DISCIPLINE_MASK) | ((grade & 7) << PLATE_DISCIPLINE_SHIFT);
    p.write(off, &[na])
}

pub fn write_popularity(p: &Proc, obj: usize, on: bool) -> bool {
    let v = if on { POPULARITY_ON } else { POPULARITY_OFF };
    let Some(off) = obj.checked_add(OFF_POPULARITY) else {
        return false;
    };
    let Some(cur) = p.try_u8_at(off) else {
        return false;
    };
    let nv = (cur & !POPULARITY_MASK) | v;
    p.write(off, &[nv])
}

pub fn batting_style_name(v: u8) -> &'static str {
    BATTING_STYLE_NAMES.get(v as usize).copied().unwrap_or("未知組合")
}

pub fn batting_style_from_raw(c2c: u8, c2d: u8, _fb6: u8) -> Option<u8> {
    let key = (c2c & 0x80 != 0, c2d & 0x03);
    BATTING_STYLE_RAW
        .iter()
        .position(|&(b, d, _)| (b, d) == key)
        .map(|i| i as u8)
}

pub fn write_batting_style(p: &Proc, obj: usize, style: u8) -> bool {
    let Some(&(bit7, d, _sync)) = BATTING_STYLE_RAW.get(style as usize) else {
        return false;
    };
    let (Some(off_c), Some(off_s)) = (obj.checked_add(OFF_CATCH), obj.checked_add(OFF_BATTING_STYLE))
    else {
        return false;
    };
    let Some(c2c) = p.try_u8_at(off_c) else {
        return false;
    };
    let Some(c2d) = p.try_u8_at(off_s) else {
        return false;
    };
    let n2c = if bit7 { c2c | 0x80 } else { c2c & !0x80 };
    let n2d = (c2d & !0x03) | (d & 0x03);
    if !p.write(off_c, &[n2c]) {
        return false;
    }
    if !p.write(off_s, &[n2d]) {
        let _ = p.write(off_c, &[c2c]); // 盡力回滾第一位元組避免半寫入
        return false;
    }
    true
}

pub fn zone_get(raw: u32, i: usize) -> i8 {
    if i >= ZONE_N {
        return 0;
    }
    let v = ((raw >> (3 * i)) & 7) as i8;
    if v >= 4 {
        v - 8
    } else {
        v
    }
}

pub fn zone_set(raw: u32, i: usize, v: i8) -> u32 {
    if i >= ZONE_N {
        return raw;
    }
    let e = (v.clamp(-3, 3) as u32) & 7;
    (raw & !(7 << (3 * i))) | (e << (3 * i))
}

pub fn write_zone(p: &Proc, obj: usize, z: &[i8; ZONE_N]) -> bool {
    let Some(off) = obj.checked_add(OFF_ZONE) else {
        return false;
    };
    let Some(mut raw) = p.try_u32_at(off) else {
        return false;
    };
    for (i, &val) in z.iter().enumerate() {
        raw = zone_set(raw, i, val);
    }
    p.write(off, &raw.to_le_bytes())
}

pub fn pos_of(p: &Proc, obj: usize) -> u8 {
    let Some(off) = obj.checked_add(OFF_POS) else {
        return 0;
    };
    ((p.u16_at(off) >> POS_SHIFT) & 0xF) as u8
}

pub fn write_pos(p: &Proc, obj: usize, v: u8) -> bool {
    if v as usize >= POS_NAMES.len() {
        return false;
    }
    let Some(off) = obj.checked_add(OFF_POS) else {
        return false;
    };
    let Some(cur) = p.try_u16_at(off) else {
        return false;
    };
    let mask = 0xFu16 << POS_SHIFT;
    let nv = (cur & !mask) | (((v as u16) << POS_SHIFT) & mask);
    p.write(off, &nv.to_le_bytes())
}

pub fn pos_name(v: u8) -> &'static str {
    POS_NAMES.get(v as usize).copied().unwrap_or("?")
}

//! 夜間球場電光計分板色票常數（與已核准之 `tokens.css` 逐一對齊，嚴格僅深色主題）。

use gpui_kit::{rgb, Hsla};

#[inline]
pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

// ── B1 Surface 階梯（計分板深綠墨）
pub const SURFACE_VOID: u32 = 0x0B100E;
pub const SURFACE_BASE: u32 = 0x111816;
pub const SURFACE_PANEL: u32 = 0x161F1C;
pub const SURFACE_RAISED: u32 = 0x1C2622;
pub const SURFACE_HOVER: u32 = 0x232F2A;
pub const SURFACE_SELECTED: u32 = 0x2A3832;

// ── B2 文字階層
pub const TEXT_LAMP: u32 = 0xF3EAD2;
pub const TEXT_PRIMARY: u32 = 0xE3E1D6;
pub const TEXT_SECONDARY: u32 = 0xA3AAA2;
pub const TEXT_TERTIARY: u32 = 0x6F7A73;
pub const TEXT_DISABLED: u32 = 0x48524D;
pub const TEXT_INVERSE: u32 = 0x0B100E;

// ── B3 線條
pub const LINE_HAIR: u32 = 0x26312C;
pub const LINE_RULE: u32 = 0x34413B;
pub const LINE_STRONG: u32 = 0x4A5852;
pub const LINE_FOCUS: u32 = 0x8DB4E2;

// ── B4 S~G 能力等級（對齊 PRO SPIRIT 實機配色）
pub const GRADE_S_BG: u32 = 0xECEEF2;
pub const GRADE_S_FG: u32 = 0x0B100E;
pub const GRADE_S_EDGE: u32 = 0xFFFFFF;
pub const GRADE_A_BG: u32 = 0xF49AC2;
pub const GRADE_A_FG: u32 = 0x1E0612;
pub const GRADE_B_BG: u32 = 0xEE6C6C;
pub const GRADE_B_FG: u32 = 0x1F0505;
pub const GRADE_C_BG: u32 = 0xF59E3D;
pub const GRADE_C_FG: u32 = 0x1F1002;
pub const GRADE_D_BG: u32 = 0xF0CC46;
pub const GRADE_D_FG: u32 = 0x1E1802;
pub const GRADE_E_BG: u32 = 0xB2DB58;
pub const GRADE_E_FG: u32 = 0x111A04;
pub const GRADE_F_BG: u32 = 0x78BCEF;
pub const GRADE_F_FG: u32 = 0x05131E;
pub const GRADE_G_BG: u32 = 0xB49FD0;
pub const GRADE_G_FG: u32 = 0x171022;

// ── B5 守備位置 4 色（投 / 捕 / 內野 / 外野）
pub const POS_P: u32 = 0xD9534A;
pub const POS_P_TINT: u32 = 0x3A1D1B;
pub const POS_C: u32 = 0x7A78E0;
pub const POS_C_TINT: u32 = 0x22213F;
pub const POS_IF: u32 = 0xD7A73C;
pub const POS_IF_TINT: u32 = 0x3A2E14;
pub const POS_OF: u32 = 0x62AE4B;
pub const POS_OF_TINT: u32 = 0x1B3018;

// ── B6 特殊能力 4 色系（藍 / 紅 / 金 / 紫）
pub const ABIL_BLUE: u32 = 0x3F8FE0;
pub const ABIL_BLUE_TINT: u32 = 0x142A44;
pub const ABIL_BLUE_DIM: u32 = 0x1F4669;
pub const ABIL_RED: u32 = 0xDE4A42;
pub const ABIL_RED_TINT: u32 = 0x3D1817;
pub const ABIL_RED_DIM: u32 = 0x612D27;
pub const ABIL_GOLD: u32 = 0xE3B13E;
pub const ABIL_GOLD_TINT: u32 = 0x3A2D10;
pub const ABIL_GOLD_DIM: u32 = 0x625525;
pub const ABIL_VIOLET: u32 = 0xA479E0;
pub const ABIL_VIOLET_TINT: u32 = 0x2B2040;
pub const ABIL_VIOLET_DIM: u32 = 0x4C3F69;

// ── B7 好球帶 7 階
pub const ZONE_U3_BG: u32 = 0xC53A32;
pub const ZONE_U3_FG: u32 = 0xFFF1EE;
pub const ZONE_U2_BG: u32 = 0x93372F;
pub const ZONE_U2_FG: u32 = 0xF6D9D5;
pub const ZONE_U1_BG: u32 = 0x5A2B27;
pub const ZONE_U1_FG: u32 = 0xE8BDB8;
pub const ZONE_0_BG: u32 = 0x222B28;
pub const ZONE_0_FG: u32 = 0x6F7A73;
pub const ZONE_D1_BG: u32 = 0x1F3550;
pub const ZONE_D1_FG: u32 = 0xB9CDE8;
pub const ZONE_D2_BG: u32 = 0x25497A;
pub const ZONE_D2_FG: u32 = 0xD6E3F5;
pub const ZONE_D3_BG: u32 = 0x2D62B0;
pub const ZONE_D3_FG: u32 = 0xF0F5FC;

// ── B8 狀態語意（所有鎖定燈一律穩定恆亮，零閃爍）
pub const STATE_SYNCED: u32 = 0x4FBF9A;
pub const STATE_SYNCED_TINT: u32 = 0x15302A;
pub const STATE_PENDING: u32 = 0xC9C2A8;
pub const STATE_WARN: u32 = 0xE59A3A;
pub const STATE_WARN_TINT: u32 = 0x3A2A14;
pub const STATE_DANGER: u32 = 0xE5534B;
pub const STATE_DANGER_TINT: u32 = 0x3B1A19;
pub const STATE_LOCK: u32 = 0x5CC4E0;
pub const STATE_LOCK_TINT: u32 = 0x13303A;

pub fn grade_colors(g: &str) -> (Hsla, Hsla, Option<Hsla>) {
    match g {
        "S" => (c(GRADE_S_BG), c(GRADE_S_FG), Some(c(GRADE_S_EDGE))),
        "A" => (c(GRADE_A_BG), c(GRADE_A_FG), None),
        "B" => (c(GRADE_B_BG), c(GRADE_B_FG), None),
        "C" => (c(GRADE_C_BG), c(GRADE_C_FG), None),
        "D" => (c(GRADE_D_BG), c(GRADE_D_FG), None),
        "E" => (c(GRADE_E_BG), c(GRADE_E_FG), None),
        "F" => (c(GRADE_F_BG), c(GRADE_F_FG), None),
        "G" => (c(GRADE_G_BG), c(GRADE_G_FG), None),
        _ => (c(SURFACE_BASE), c(TEXT_TERTIARY), Some(c(LINE_RULE))),
    }
}

/// 守備位置 (fg, tint, short, full, scorebook_no)
pub fn pos_meta(pos: u8) -> (Hsla, Hsla, &'static str, &'static str, &'static str) {
    match pos {
        0 => (c(POS_P), c(POS_P_TINT), "投", "投手", "1"),
        1 => (c(POS_C), c(POS_C_TINT), "捕", "捕手", "2"),
        2 => (c(POS_IF), c(POS_IF_TINT), "一", "一壘", "3"),
        3 => (c(POS_IF), c(POS_IF_TINT), "二", "二壘", "4"),
        4 => (c(POS_IF), c(POS_IF_TINT), "三", "三壘", "5"),
        5 => (c(POS_IF), c(POS_IF_TINT), "遊", "游擊", "6"),
        6 => (c(POS_OF), c(POS_OF_TINT), "左", "左外野", "7"),
        7 => (c(POS_OF), c(POS_OF_TINT), "中", "中外野", "8"),
        8 => (c(POS_OF), c(POS_OF_TINT), "右", "右外野", "9"),
        _ => (c(TEXT_SECONDARY), c(SURFACE_RAISED), "?", "未知", "?"),
    }
}

pub fn zone_colors(v: i8) -> (Hsla, Hsla) {
    match v {
        3.. => (c(ZONE_U3_BG), c(ZONE_U3_FG)),
        2 => (c(ZONE_U2_BG), c(ZONE_U2_FG)),
        1 => (c(ZONE_U1_BG), c(ZONE_U1_FG)),
        0 => (c(ZONE_0_BG), c(ZONE_0_FG)),
        -1 => (c(ZONE_D1_BG), c(ZONE_D1_FG)),
        -2 => (c(ZONE_D2_BG), c(ZONE_D2_FG)),
        _ => (c(ZONE_D3_BG), c(ZONE_D3_FG)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilCat {
    Blue,
    Red,
    Gold,
    Violet,
}

impl AbilCat {
    pub fn colors(self) -> (Hsla, Hsla, Hsla) {
        match self {
            Self::Blue => (c(ABIL_BLUE), c(ABIL_BLUE_TINT), c(ABIL_BLUE_DIM)),
            Self::Red => (c(ABIL_RED), c(ABIL_RED_TINT), c(ABIL_RED_DIM)),
            Self::Gold => (c(ABIL_GOLD), c(ABIL_GOLD_TINT), c(ABIL_GOLD_DIM)),
            Self::Violet => (c(ABIL_VIOLET), c(ABIL_VIOLET_TINT), c(ABIL_VIOLET_DIM)),
        }
    }
}

/// 68 項變體特能色系分類（藍／紅／金／紫，與已核准畫板一致）。
pub fn variant_cat(nibble: usize, bit: u8) -> AbilCat {
    match (nibble, bit) {
        // 金特（上位稀有能力）
        (11, 1)
        | (12, 1)
        | (13, 2)
        | (13, 3)
        | (15, 1)
        | (17, 1)
        | (17, 3)
        | (24, 2)
        | (24, 3)
        | (27, 3) => AbilCat::Gold,
        // 紅特（負面能力）
        (13, 1)
        | (14, 1)
        | (14, 3)
        | (15, 3)
        | (16, 3)
        | (18, 1)
        | (18, 2)
        | (18, 3)
        | (19, 1)
        | (19, 3)
        | (20, 0)
        | (20, 1)
        | (20, 2)
        | (20, 3)
        | (21, 0)
        | (21, 1)
        | (21, 3)
        | (22, 0)
        | (22, 1)
        | (22, 3) => AbilCat::Red,
        // 紫／風格特能
        (12, 2)
        | (12, 3)
        | (16, 0)
        | (16, 1)
        | (23, 0)
        | (23, 1)
        | (23, 2)
        | (25, 0)
        | (25, 1)
        | (26, 0)
        | (26, 1)
        | (26, 2)
        | (26, 3)
        | (27, 0)
        | (27, 1) => AbilCat::Violet,
        // 藍特（正面能力）
        _ => AbilCat::Blue,
    }
}

//! Windows DirectWrite 四字型分工與 gpui-component 深綠墨主題覆寫。

use super::tokens::*;
use gpui_kit::{
    component::{Theme, ThemeMode},
    App, SharedString,
};

/// 繁中介面主字型（避開中日漢統一字形混雜）
pub const FONT_UI: &str = "Microsoft JhengHei UI";
/// 日職選手名、隊名與球種名專屬字型
pub const FONT_JP: &str = "Yu Gothic UI";
/// 計分板數字與等級徽章字型
pub const FONT_NUM: &str = "Bahnschrift";
/// 記憶體位址、RVA 與十六進位差分字型
pub const FONT_HEX: &str = "Cascadia Mono";

/// 初始化深色「夜間球場電光計分板」全域 `gpui-component` 主題，
/// 讓 `Input`、`Slider`、`Switch`、`Scrollbar` 與自訂元件完全同調。
pub fn apply_prospi_theme(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let theme = Theme::global_mut(cx);
    theme.font_family = SharedString::from(FONT_UI);
    theme.mono_font_family = SharedString::from(FONT_HEX);
    theme.background = c(SURFACE_VOID);
    theme.foreground = c(TEXT_PRIMARY);
    theme.muted = c(SURFACE_PANEL);
    theme.muted_foreground = c(TEXT_SECONDARY);
    theme.border = c(LINE_RULE);
    theme.input = c(LINE_STRONG);
    theme.ring = c(LINE_FOCUS);
    theme.primary = c(TEXT_LAMP);
    theme.primary_foreground = c(TEXT_INVERSE);
    theme.primary_hover = c(0xF8F2DF);
    theme.secondary = c(SURFACE_RAISED);
    theme.secondary_foreground = c(TEXT_PRIMARY);
    theme.secondary_hover = c(SURFACE_HOVER);
    theme.accent = c(SURFACE_SELECTED);
    theme.accent_foreground = c(TEXT_LAMP);
    theme.popover = c(SURFACE_RAISED);
    theme.popover_foreground = c(TEXT_PRIMARY);
    theme.danger = c(STATE_DANGER);
    theme.danger_foreground = c(TEXT_INVERSE);
    theme.warning = c(STATE_WARN);
    theme.warning_foreground = c(TEXT_INVERSE);
    theme.success = c(STATE_SYNCED);
    theme.success_foreground = c(TEXT_INVERSE);
    theme.slider_bar = c(TEXT_PRIMARY);
    theme.slider_thumb = c(TEXT_LAMP);
    theme.switch = c(LINE_STRONG);
    theme.switch_thumb = c(TEXT_LAMP);
    theme.scrollbar = c(SURFACE_VOID);
    theme.scrollbar_thumb = c(LINE_STRONG);
    theme.scrollbar_thumb_hover = c(TEXT_TERTIARY);
}

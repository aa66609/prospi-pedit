//! 記分簿守備番號徽章（名冊小膠囊＋標頭 56×64 實色大徽章）。

use crate::ui::theme::*;
use gpui_kit::{div, px, Div, FontWeight, ParentElement as _, Styled as _};

/// 名冊列守備膠囊（淡底＋外框）。
pub fn pos_pill(pos: u8) -> Div {
    let (fg, tint, short, _, _) = pos_meta(pos);
    div()
        .h(px(20.0))
        .min_w(px(24.0))
        .px(px(5.0))
        .rounded(px(R_PILL))
        .bg(tint)
        .border_1()
        .border_color(fg)
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .font_family(FONT_UI)
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(fg)
        .child(short)
}

/// 選手標頭 56×64 實色守備番號大徽章（1 投 … 9 右）。
pub fn pos_big_badge(pos: u8) -> Div {
    let (bg, _, short, _, no) = pos_meta(pos);
    div()
        .w(px(56.0))
        .h(px(64.0))
        .rounded(px(R_CTL))
        .bg(bg)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_none()
        .child(
            div()
                .font_family(FONT_NUM)
                .text_size(px(26.0))
                .line_height(px(28.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(TEXT_INVERSE))
                .child(no),
        )
        .child(
            div()
                .font_family(FONT_UI)
                .text_size(px(13.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::BOLD)
                .text_color(c(TEXT_INVERSE))
                .child(short),
        )
}

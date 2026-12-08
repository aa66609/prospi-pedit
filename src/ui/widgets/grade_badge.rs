//! PRO SPIRIT 實機配色 S~G 2px 方形等級徽章（對齊 `.debug 0x148569810`）。

use crate::ui::theme::*;
use gpui_kit::{
    div, prelude::FluentBuilder as _, px, Div, FontWeight, ParentElement as _, Styled as _,
};

pub fn grade_badge(grade: &str) -> Div {
    let (bg, fg, edge) = grade_colors(grade);
    div()
        .w(px(22.0))
        .h(px(20.0))
        .rounded(px(R_CTL))
        .bg(bg)
        .when_some(edge, |d, e| d.border_1().border_color(e))
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .font_family(FONT_NUM)
        .text_size(px(12.0))
        .font_weight(FontWeight::BOLD)
        .text_color(fg)
        .child(grade.to_string())
}

pub fn grade_badge_lg(grade: &str) -> Div {
    let (bg, fg, edge) = grade_colors(grade);
    div()
        .w(px(30.0))
        .h(px(26.0))
        .rounded(px(R_CTL))
        .bg(bg)
        .when_some(edge, |d, e| d.border_1().border_color(e))
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .font_family(FONT_NUM)
        .text_size(px(15.0))
        .font_weight(FontWeight::BOLD)
        .text_color(fg)
        .child(grade.to_string())
}

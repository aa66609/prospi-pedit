//! 28×44 電光板單數字格（球速 3 格、耐力 2 格，白熾燈白 `#F3EAD2`）。

use crate::ui::theme::*;
use gpui_kit::{div, px, Div, FontWeight, ParentElement as _, Styled as _};

pub fn scoreboard_digits(val: u16, width: usize) -> Div {
    let s = format!("{val:>width$}");
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(1.0))
        .p(px(1.0))
        .bg(c(LINE_HAIR))
        .border_1()
        .border_color(c(LINE_HAIR))
        .flex_none();
    for ch in s.chars() {
        let is_blank = ch == ' ';
        let display = if is_blank { "0".to_string() } else { ch.to_string() };
        row = row.child(
            div()
                .w(px(28.0))
                .h(px(44.0))
                .bg(c(SURFACE_VOID))
                .flex()
                .items_center()
                .justify_center()
                .font_family(FONT_NUM)
                .text_size(px(34.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if is_blank {
                    c(TEXT_DISABLED)
                } else {
                    c(TEXT_LAMP)
                })
                .child(display),
        );
    }
    row
}

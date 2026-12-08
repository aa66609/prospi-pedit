//! 球種 6 方向 3×3 點陣圖示（16×16px，取代彩色箭頭 Emoji）。

use crate::ui::theme::*;
use gpui_kit::{div, px, Div, ParentElement as _, Styled as _};

/// 方向對應（與 `DIR_SERIES` 一致）：
/// 0=滑球(左)、1=曲球(左下)、2=指叉(下)、3=伸卡(右下)、4=噴射(右)、5=直球(上)
pub fn dir_glyph(dir: usize) -> Div {
    let active_cells: &[usize] = match dir {
        0 => &[3, 4],       // 左
        1 => &[4, 6],       // 左下
        2 => &[4, 7],       // 下
        3 => &[4, 8],       // 右下
        4 => &[4, 5],       // 右
        5 => &[1, 4],       // 上（直球）
        _ => &[4],
    };
    let mut col = div().flex().flex_col().gap(px(2.0)).flex_none();
    for r in 0..3 {
        let mut row = div().flex().gap(px(2.0));
        for col_i in 0..3 {
            let idx = r * 3 + col_i;
            let on = active_cells.contains(&idx);
            row = row.child(
                div()
                    .w(px(4.0))
                    .h(px(4.0))
                    .bg(if on { c(TEXT_LAMP) } else { c(LINE_STRONG) }),
            );
        }
        col = col.child(row);
    }
    col
}

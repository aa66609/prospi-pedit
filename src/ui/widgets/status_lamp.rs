//! 狀態燈號（全數為柔和穩定恆亮靜態燈，絕無 0.3s 頻閃動畫）。

use crate::ui::theme::*;
use gpui_kit::{div, px, Div, Styled as _};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LampKind {
    Synced,
    Pending,
    Failed,
    Warn,
    LockSteady,
    Off,
    NotApplicable,
}

pub fn status_lamp(kind: LampKind, large: bool) -> Div {
    let sz = if large { 8.0 } else { 6.0 };
    match kind {
        LampKind::Synced => div()
            .w(px(sz))
            .h(px(sz))
            .rounded(px(R_PILL))
            .bg(c(STATE_SYNCED))
            .flex_none(),
        LampKind::Pending => div()
            .w(px(sz))
            .h(px(sz))
            .rounded(px(R_PILL))
            .border_1()
            .border_color(c(STATE_PENDING))
            .flex_none(),
        LampKind::Failed => div()
            .w(px(sz))
            .h(px(sz))
            .rounded(px(R_PILL))
            .bg(c(STATE_DANGER))
            .flex_none(),
        LampKind::Warn => div()
            .w(px(sz))
            .h(px(sz))
            .rounded(px(R_PILL))
            .bg(c(STATE_WARN))
            .flex_none(),
        LampKind::LockSteady => div()
            .w(px(sz))
            .h(px(sz))
            .rounded(px(R_PILL))
            .bg(c(STATE_LOCK))
            .flex_none(),
        LampKind::Off => div()
            .w(px(sz))
            .h(px(sz))
            .rounded(px(R_PILL))
            .border_1()
            .border_color(c(LINE_STRONG))
            .flex_none(),
        LampKind::NotApplicable => div()
            .w(px(8.0))
            .h(px(2.0))
            .bg(c(TEXT_DISABLED))
            .flex_none(),
    }
}

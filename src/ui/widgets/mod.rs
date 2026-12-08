//! 純展示計分板元件（不依賴背景引擎，色票與字型全由 `theme` 驅動）。

pub mod dir_glyph;
pub mod grade_badge;
pub mod pos_badge;
pub mod scoreboard_num;
pub mod status_lamp;

pub use dir_glyph::*;
pub use grade_badge::*;
pub use pos_badge::*;
pub use scoreboard_num::*;
pub use status_lamp::*;

use crate::ui::theme::*;
use crate::ui_state::FieldSyncState;
use gpui_kit::{
    component::tooltip::Tooltip, div, prelude::FluentBuilder as _, px, AnyView, App, AppContext as _,
    ClickEvent, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, StyleRefinement,
    Styled, Window,
};

/// 帶結構級 `disabled` 點擊封鎖的按鈕包裝（`disabled == true` 時絕不掛載 `on_click`）。
#[derive(IntoElement)]
pub struct SbBtn {
    inner: Stateful<Div>,
    disabled: bool,
}

impl SbBtn {
    pub fn on_click(
        mut self,
        listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        if !self.disabled {
            self.inner = self.inner.on_click(listener);
        }
        self
    }

    pub fn tooltip(mut self, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.inner = self.inner.tooltip(build);
        self
    }
}

impl Styled for SbBtn {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}

impl gpui_kit::RenderOnce for SbBtn {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.inner
    }
}

/// 統一提示框建立器（搭配 `Stateful<Div>::tooltip(tip("..."))` 使用）。
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let s: SharedString = text.into();
    move |_window, cx| cx.new(|_| Tooltip::new(s.clone())).into()
}

/// 欄位級同步狀態 6px 燈號（Pending / Synced / Failed / 靜止不顯示）。
pub fn field_sync_lamp(state: Option<&FieldSyncState>) -> Div {
    match state {
        Some(FieldSyncState::Pending { .. }) => status_lamp(LampKind::Pending, false),
        Some(FieldSyncState::Synced { .. }) => status_lamp(LampKind::Synced, false),
        Some(FieldSyncState::Failed { .. }) => status_lamp(LampKind::Failed, false),
        None => div().w(px(6.0)).h(px(6.0)).flex_none(),
    }
}

/// 1px 細線計分板區塊容器（零陰影、零圓角）。
pub fn sb_block(title: impl Into<SharedString>, right_extra: Option<Div>) -> Div {
    div()
        .bg(c(SURFACE_BASE))
        .border_1()
        .border_color(c(LINE_RULE))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(30.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(c(LINE_HAIR))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(TEXT_SECONDARY))
                        .child(title.into()),
                )
                .when_some(right_extra, |this, r| this.child(r)),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnKind {
    Default,
    Primary,
    Ghost,
    Strong,
    ArmedDanger,
}

/// 精巧計分板按鈕（24px/26px 高度、2px 圓角）。
pub fn sb_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: BtnKind,
    disabled: bool,
    compact: bool,
) -> SbBtn {
    let (bg, fg, border, hover_bg): (Hsla, Hsla, Hsla, Hsla) = if disabled {
        if matches!(kind, BtnKind::Ghost) {
            (
                c(SURFACE_BASE).opacity(0.0),
                c(TEXT_DISABLED),
                c(SURFACE_BASE).opacity(0.0),
                c(SURFACE_BASE).opacity(0.0),
            )
        } else {
            (
                c(SURFACE_BASE),
                c(TEXT_DISABLED),
                c(LINE_RULE),
                c(SURFACE_BASE),
            )
        }
    } else {
        match kind {
            BtnKind::Default => (
                c(SURFACE_RAISED),
                c(TEXT_PRIMARY),
                c(LINE_STRONG),
                c(SURFACE_HOVER),
            ),
            BtnKind::Primary => (
                c(TEXT_LAMP),
                c(TEXT_INVERSE),
                c(TEXT_LAMP),
                c(0xF8F2DF),
            ),
            BtnKind::Ghost => (
                c(SURFACE_BASE).opacity(0.0),
                c(TEXT_SECONDARY),
                c(SURFACE_BASE).opacity(0.0),
                c(SURFACE_HOVER),
            ),
            BtnKind::Strong => (
                c(SURFACE_RAISED),
                c(TEXT_LAMP),
                c(TEXT_LAMP),
                c(SURFACE_HOVER),
            ),
            BtnKind::ArmedDanger => (
                c(STATE_DANGER),
                c(TEXT_INVERSE),
                c(STATE_DANGER),
                c(STATE_DANGER),
            ),
        }
    };

    let h = if compact { 22.0 } else { 26.0 };
    let px_pad = if compact { 8.0 } else { 10.0 };
    let font_sz = if compact { 12.0 } else { 13.0 };

    let inner = div()
        .id(id)
        .h(px(h))
        .px(px(px_pad))
        .rounded(px(R_CTL))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .font_family(FONT_UI)
        .text_size(px(font_sz))
        .when(matches!(kind, BtnKind::Primary | BtnKind::ArmedDanger), |d| {
            d.font_weight(FontWeight::BOLD)
        })
        .text_color(fg)
        .whitespace_nowrap()
        .when(!disabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover_bg)))
        .child(label.into());
    SbBtn { inner, disabled }
}

/// 分段按鈕單格（選中時底部 2px 燈白線條）。
pub fn sb_seg_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    disabled: bool,
) -> SbBtn {
    let inner = div()
        .id(id)
        .h(px(24.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(if active {
            c(SURFACE_SELECTED)
        } else {
            c(SURFACE_RAISED)
        })
        .border_b_2()
        .border_color(if active {
            c(TEXT_LAMP)
        } else {
            c(SURFACE_RAISED).opacity(0.0)
        })
        .font_family(FONT_UI)
        .text_size(px(12.0))
        .text_color(if disabled {
            c(TEXT_DISABLED)
        } else if active {
            c(TEXT_LAMP)
        } else {
            c(TEXT_SECONDARY)
        })
        .whitespace_nowrap()
        .when(!disabled, |d| {
            d.cursor_pointer().hover(|s| {
                s.bg(if active {
                    c(SURFACE_SELECTED)
                } else {
                    c(SURFACE_HOVER)
                })
            })
        })
        .child(label.into());
    SbBtn { inner, disabled }
}

/// 篩選膠囊晶片（如「投手」「合併副本」「年級 1/2/3」）。
pub fn sb_filter_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(22.0))
        .px(px(7.0))
        .rounded(px(R_PILL))
        .bg(if active {
            c(SURFACE_SELECTED)
        } else {
            c(SURFACE_BASE).opacity(0.0)
        })
        .border_1()
        .border_color(if active { c(TEXT_LAMP) } else { c(LINE_RULE) })
        .flex()
        .items_center()
        .justify_center()
        .font_family(FONT_UI)
        .text_size(px(12.0))
        .text_color(if active {
            c(TEXT_LAMP)
        } else {
            c(TEXT_SECONDARY)
        })
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(|s| s.border_color(c(LINE_STRONG)))
        .child(label.into())
}

/// 狀態膠囊標籤（如「已招募」「★天才」「部分」）。
pub fn sb_pill(label: impl Into<SharedString>, bg: Hsla, fg: Hsla, border: Option<Hsla>) -> Div {
    div()
        .h(px(18.0))
        .px(px(6.0))
        .rounded(px(R_PILL))
        .bg(bg)
        .when_some(border, |d, b| d.border_1().border_color(b))
        .flex()
        .items_center()
        .justify_center()
        .font_family(FONT_UI)
        .text_size(px(11.0))
        .text_color(fg)
        .whitespace_nowrap()
        .child(label.into())
}

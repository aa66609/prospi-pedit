//! Tab 2：守備・球路（投手適性、主要守備位置、打擊姿勢、捕手配球、8 野手守位鑽石圖與九宮格擅長球路）。

use crate::engine::PlayerWriteOp;
use crate::player::{
    batting_style_name, pos_name, stat_grade, BATTING_STYLE_NAMES, FIELD_NAMES, LEVELS, POS_NAMES,
    ZONE_N,
};
use crate::ui::app::{AppMode, PeditApp};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use gpui_kit::{
    component::slider::Slider, div, prelude::FluentBuilder as _, px, Context, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window,
};

impl PeditApp {
    pub(crate) fn render_tab_fielding(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(ref pl) = self.cur else {
            return div().into_any_element();
        };
        let addr = pl.addr;
        let frozen = self.guard.frozen;
        let is_koshien = self.mode == AppMode::Koshien;

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            // 1. 投手適性 / 捕手配球 / 主要守備位置 / 打擊姿勢
            .child(self.render_position_style_block(pl, addr, frozen, is_koshien, cx))
            // 2. 下半兩欄並排：左 = 8 野手守位適性、右 = 擅長・不擅長球路九宮格
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(360.0))
                            .child(self.render_field_aptitude_block(pl, addr, frozen, cx)),
                    )
                    .child(
                        div()
                            .w(px(320.0))
                            .flex_none()
                            .child(self.render_hot_zone_block(pl, addr, frozen, cx)),
                    ),
            )
            .into_any_element()
    }

    fn render_position_style_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        is_koshien: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cur_def = pl.defense;
        let cur_catcher = pl.catcher;
        let cur_pos = pl.pos;
        let cur_style = pl.batting_style;

        sb_block("守備定位・捕手配球・打擊姿勢", None).child(
            div()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                // 第一排：投手適性 + 捕手配球 G..S
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(280.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(field_sync_lamp(
                                    self.write_tracker.field_state(addr, "defense"),
                                ))
                                .child(
                                    div()
                                        .w(px(64.0))
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_PRIMARY))
                                        .child("投手適性"),
                                )
                                .child(grade_badge(stat_grade(cur_def)))
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Slider::new(&self.sliders.defense).disabled(frozen)),
                                )
                                .child(
                                    div()
                                        .w(px(24.0))
                                        .text_right()
                                        .font_family(FONT_NUM)
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(TEXT_LAMP))
                                        .child(format!("{cur_def:2}")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(field_sync_lamp(
                                    self.write_tracker.field_state(addr, "catcher"),
                                ))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("捕手配球"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(3.0))
                                        .children(LEVELS.iter().enumerate().map(|(lv_i, &lbl)| {
                                            let active = cur_catcher as usize == lv_i;
                                            let (bg, fg, edge) = grade_colors(lbl);
                                            div()
                                                .id(("catcher-lv", lv_i))
                                                .w(px(24.0))
                                                .h(px(22.0))
                                                .rounded(px(R_CTL))
                                                .bg(if active { bg } else { c(SURFACE_PANEL) })
                                                .border_1()
                                                .border_color(if active {
                                                    edge.unwrap_or(bg)
                                                } else {
                                                    c(LINE_RULE)
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .font_family(FONT_NUM)
                                                .text_size(px(12.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(if active { fg } else { c(TEXT_TERTIARY) })
                                                .when(!frozen, |d| {
                                                    d.cursor_pointer()
                                                        .hover(|s| s.border_color(c(TEXT_LAMP)))
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if this.guard.frozen {
                                                        return;
                                                    }
                                                    let nv = lv_i as u8;
                                                    if let Some(c) = this.cur.as_mut() {
                                                        c.catcher = nv;
                                                    }
                                                    this.dispatch_write(
                                                        "catcher",
                                                        "捕手配球",
                                                        LEVELS
                                                            .get(cur_catcher as usize)
                                                            .copied()
                                                            .unwrap_or("?"),
                                                        lbl,
                                                        PlayerWriteOp::Catcher { val: nv },
                                                        cx,
                                                    );
                                                }))
                                                .child(lbl)
                                        })),
                                ),
                        ),
                )
                // 栄冠專用：主要守備位置 (P..RF)
                .when(is_koshien, |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .w(px(84.0))
                                    .text_size(px(12.0))
                                    .text_color(c(TEXT_SECONDARY))
                                    .child("主要守備位置"),
                            )
                            .children(POS_NAMES.iter().enumerate().map(|(v, &code)| {
                                let active = cur_pos as usize == v;
                                let (fg, tint, short, _, _) = pos_meta(v as u8);
                                div()
                                    .id(("main-pos", v))
                                    .h(px(24.0))
                                    .px(px(8.0))
                                    .rounded(px(R_CTL))
                                    .bg(if active { tint } else { c(SURFACE_PANEL) })
                                    .border_1()
                                    .border_color(if active { fg } else { c(LINE_RULE) })
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .font_family(FONT_UI)
                                    .text_size(px(12.0))
                                    .font_weight(if active {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if active { fg } else { c(TEXT_SECONDARY) })
                                    .when(!frozen, |d| {
                                        d.cursor_pointer().hover(|s| s.border_color(fg))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.guard.frozen {
                                            return;
                                        }
                                        let nv = v as u8;
                                        if let Some(c) = this.cur.as_mut() {
                                            c.pos = nv;
                                        }
                                        this.dispatch_write(
                                            "pos",
                                            "主要守備位置",
                                            pos_name(cur_pos),
                                            code,
                                            PlayerWriteOp::Pos { pos: nv },
                                            cx,
                                        );
                                    }))
                                    .child(format!("{short} {code}"))
                            })),
                    )
                    // 栄冠專用：打擊姿勢（7 種三欄聯合編碼）
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .w(px(84.0))
                                    .text_size(px(12.0))
                                    .text_color(c(TEXT_SECONDARY))
                                    .child("打擊姿勢"),
                            )
                            .children(BATTING_STYLE_NAMES.iter().enumerate().map(|(v, &nm)| {
                                sb_filter_chip(("bstyle", v), nm, cur_style as usize == v)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.guard.frozen {
                                            return;
                                        }
                                        let nv = v as u8;
                                        if let Some(c) = this.cur.as_mut() {
                                            c.batting_style = nv;
                                        }
                                        this.dispatch_write(
                                            "batting_style",
                                            "打擊姿勢",
                                            batting_style_name(cur_style),
                                            nm,
                                            PlayerWriteOp::BattingStyle { style: nv },
                                            cx,
                                        );
                                    }))
                            })),
                    )
                }),
        )
    }

    fn render_field_aptitude_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        const FIELD_KEYS: [&str; 8] = [
            "field_0", "field_1", "field_2", "field_3", "field_4", "field_5", "field_6", "field_7",
        ];

        // 精巧球場守位總覽卡（OF: 5/6/7、IF: 3/4/2/1、C: 0）
        let diamond_pill = |fi: usize, short: &'static str| {
            let v = pl.field[fi];
            div()
                .px(px(7.0))
                .py(px(3.0))
                .bg(c(SURFACE_PANEL))
                .border_1()
                .border_color(if v >= 70 { c(TEXT_LAMP) } else { c(LINE_HAIR) })
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(11.0))
                        .text_color(c(TEXT_SECONDARY))
                        .child(short),
                )
                .child(grade_badge(stat_grade(v)))
                .child(
                    div()
                        .font_family(FONT_HEX)
                        .text_size(px(11.0))
                        .text_color(c(TEXT_PRIMARY))
                        .child(format!("{v:2}")),
                )
        };

        let all_99_btn = div().child(
            sb_btn("btn-field-all-99", "8 守位全 99", BtnKind::Ghost, frozen, true).on_click(
                cx.listener(|this, _, window, cx| {
                    if this.guard.frozen {
                        return;
                    }
                    let old_f = match this.cur.as_mut() {
                        Some(c) => {
                            let old = c.field;
                            c.field = [99; 8];
                            old
                        }
                        None => return,
                    };
                    this.sync_sliders_from_cur(window, cx);
                    let sync_growth = this.should_sync_growth();
                    for i in 0..8 {
                        if old_f[i] != 99 {
                            this.dispatch_write(
                                FIELD_KEYS[i],
                                FIELD_NAMES[i],
                                format!("{}", old_f[i]),
                                "99",
                                PlayerWriteOp::Field {
                                    idx: i,
                                    val: 99,
                                    sync_growth,
                                },
                                cx,
                            );
                        }
                    }
                }),
            ),
        );

        let field_title = if self.growth_base.is_some() {
            "8 項野手守位適性（同步寫入經驗值）"
        } else {
            "8 項野手守位適性"
        };
        sb_block(field_title, Some(all_99_btn)).child(
            div()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                // 守備陣型視覺總覽
                .child(
                    div()
                        .p(px(8.0))
                        .bg(c(SURFACE_VOID))
                        .border_1()
                        .border_color(c(LINE_HAIR))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .justify_center()
                                .gap(px(16.0))
                                .child(diamond_pill(5, "左"))
                                .child(diamond_pill(6, "中"))
                                .child(diamond_pill(7, "右")),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_center()
                                .gap(px(12.0))
                                .child(diamond_pill(3, "三"))
                                .child(diamond_pill(4, "遊"))
                                .child(diamond_pill(2, "二"))
                                .child(diamond_pill(1, "一")),
                        )
                        .child(div().flex().justify_center().child(diamond_pill(0, "捕"))),
                )
                // 8 條精準滑桿
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .children((0..8).map(|fi| {
                            let val = pl.field[fi];
                            let key = FIELD_KEYS[fi];
                            div()
                                .h(px(30.0))
                                .px(px(8.0))
                                .bg(c(SURFACE_PANEL))
                                .border_1()
                                .border_color(c(LINE_HAIR))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(field_sync_lamp(self.write_tracker.field_state(addr, key)))
                                .child(
                                    div()
                                        .w(px(60.0))
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_PRIMARY))
                                        .child(FIELD_NAMES[fi]),
                                )
                                .child(grade_badge(stat_grade(val)))
                                .child(
                                    div().flex_1().child(
                                        Slider::new(&self.sliders.field[fi]).disabled(frozen),
                                    ),
                                )
                                .child(
                                    div()
                                        .w(px(24.0))
                                        .text_right()
                                        .font_family(FONT_NUM)
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(TEXT_LAMP))
                                        .child(format!("{val:2}")),
                                )
                        })),
                ),
        )
    }

    fn render_hot_zone_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cur_zone = pl.zone;

        let right_tools = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(field_sync_lamp(self.write_tracker.field_state(addr, "zone")))
            .child(
                sb_btn("btn-zone-max", "全+3", BtnKind::Ghost, frozen, true).on_click(
                    cx.listener(|this, _, _, cx| {
                        if this.guard.frozen {
                            return;
                        }
                        let nz = [3i8; ZONE_N];
                        if let Some(c) = this.cur.as_mut() {
                            c.zone = nz;
                        }
                        this.dispatch_write(
                            "zone",
                            "擅長球路九宮格",
                            "—",
                            "全部 +3",
                            PlayerWriteOp::Zone { zone: nz },
                            cx,
                        );
                    }),
                ),
            )
            .child(
                sb_btn("btn-zone-zero", "全歸零", BtnKind::Ghost, frozen, true).on_click(
                    cx.listener(|this, _, _, cx| {
                        if this.guard.frozen {
                            return;
                        }
                        let nz = [0i8; ZONE_N];
                        if let Some(c) = this.cur.as_mut() {
                            c.zone = nz;
                        }
                        this.dispatch_write(
                            "zone",
                            "擅長球路九宮格",
                            "—",
                            "全部 0",
                            PlayerWriteOp::Zone { zone: nz },
                            cx,
                        );
                    }),
                ),
            );

        sb_block("擅長・不擅長球路（九宮格）", Some(right_tools)).child(
            div()
                .p(px(12.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(11.0))
                        .text_color(c(TEXT_TERTIARY))
                        .child("左鍵 +1（+3→-3）· 右鍵 −1（-3→+3）"),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .font_family(FONT_UI)
                                .text_size(px(11.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child("三壘側"),
                        )
                        .child(
                            div()
                                .p(px(6.0))
                                .bg(c(SURFACE_VOID))
                                .border_1()
                                .border_color(c(LINE_STRONG))
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .children((0..3).map(|r| {
                                    div().flex().gap(px(4.0)).children((0..3).map(|col| {
                                        let idx = r * 3 + col;
                                        let v = cur_zone[idx];
                                        let (bg, fg) = zone_colors(v);
                                        let txt = if v > 0 {
                                            format!("▲{v}")
                                        } else if v < 0 {
                                            format!("▼{}", -v)
                                        } else {
                                            "0".to_string()
                                        };
                                        div()
                                            .id(("zone-cell", idx))
                                            .w(px(64.0))
                                            .h(px(52.0))
                                            .bg(bg)
                                            .border_1()
                                            .border_color(c(LINE_RULE))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .font_family(FONT_NUM)
                                            .text_size(px(18.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(fg)
                                            .when(!frozen, |d| {
                                                d.cursor_pointer()
                                                    .hover(|s| s.border_color(c(TEXT_LAMP)))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _, _, cx| {
                                                            if this.guard.frozen {
                                                                return;
                                                            }
                                                            let mut nz = cur_zone;
                                                            nz[idx] = if v >= 3 { -3 } else { v + 1 };
                                                            if let Some(c) = this.cur.as_mut() {
                                                                c.zone = nz;
                                                            }
                                                            this.dispatch_write(
                                                                "zone",
                                                                format!("九宮格[{idx}]"),
                                                                format!("{v}"),
                                                                format!("{}", nz[idx]),
                                                                PlayerWriteOp::Zone { zone: nz },
                                                                cx,
                                                            );
                                                        }),
                                                    )
                                                    .on_mouse_down(
                                                        MouseButton::Right,
                                                        cx.listener(move |this, _, _, cx| {
                                                            if this.guard.frozen {
                                                                return;
                                                            }
                                                            let mut nz = cur_zone;
                                                            nz[idx] = if v <= -3 { 3 } else { v - 1 };
                                                            if let Some(c) = this.cur.as_mut() {
                                                                c.zone = nz;
                                                            }
                                                            this.dispatch_write(
                                                                "zone",
                                                                format!("九宮格[{idx}]"),
                                                                format!("{v}"),
                                                                format!("{}", nz[idx]),
                                                                PlayerWriteOp::Zone { zone: nz },
                                                                cx,
                                                            );
                                                        }),
                                                    )
                                            })
                                            .child(txt)
                                    }))
                                })),
                        )
                        .child(
                            div()
                                .font_family(FONT_UI)
                                .text_size(px(11.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child("一壘側"),
                        ),
                )
                // 本壘板底標
                .child(
                    div()
                        .w(px(120.0))
                        .h(px(18.0))
                        .bg(c(SURFACE_RAISED))
                        .border_1()
                        .border_color(c(LINE_RULE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(FONT_UI)
                        .text_size(px(10.0))
                        .text_color(c(TEXT_TERTIARY))
                        .child("本壘板"),
                ),
        )
    }
}

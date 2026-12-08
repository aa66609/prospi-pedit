//! Tab 3：球種（6 方向 × 2 slot、3×3 方向點陣、7 段變化量、原創球種庫 `origlib.json` 搜尋選擇器與 12 筆記錄總覽）。

use crate::engine::{BatchBallOp, PlayerWriteOp};
use crate::player::{
    ball_name, balls_for_dir, zh_name, Ball, BALL_EMPTY, BALL_NAMES, BALL_ORIGINAL, DIR_ORDER,
    DIR_SERIES, DIR_UI, LEVELS, REC_UNUSED_SLOT,
};
use crate::ui::app::{InlinePicker, PeditApp};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui_state::matches_player_query;
use gpui_kit::{
    component::{input::Input, scroll::ScrollableElement as _, switch::Switch, Sizable as _},
    div, prelude::FluentBuilder as _, px, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
};

impl PeditApp {
    pub(crate) fn render_tab_pitches(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(ref pl) = self.cur else {
            return div().into_any_element();
        };
        let frozen = self.guard.frozen;

        let toolbar_right = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                Switch::new("sw-cross-dir")
                    .checked(self.cross_dir)
                    .label("允許跨系統")
                    .small()
                    .color(c(STATE_WARN))
                    .tooltip(
                        "開啟後可於任一方向放入其他系統的球種（遊戲不擋，但畫面位置與系統不符）",
                    )
                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                        this.cross_dir = *checked;
                        cx.notify();
                    })),
            )
            .child(
                sb_btn(
                    "btn-batch-ball-ss",
                    "全部球威／控球 → S",
                    BtnKind::Default,
                    frozen,
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let sync_growth = this.should_sync_growth();
                    this.dispatch_write(
                        "balls_batch_ss",
                        "全部球威/控球",
                        "—",
                        "全 S",
                        PlayerWriteOp::BatchBalls {
                            mode: BatchBallOp::AllMaxPowerControl,
                            sync_growth,
                        },
                        cx,
                    );
                })),
            )
            .child(
                sb_btn(
                    "btn-batch-ball-mv",
                    "變化量全部 → 7",
                    BtnKind::Default,
                    frozen,
                    true,
                )
                .tooltip(tip("將直球系以外所有已學會球種的變化量一次設為 7（含經驗值）"))
                .on_click(cx.listener(|this, _, _, cx| {
                    let sync_growth = this.should_sync_growth();
                    this.dispatch_write(
                        "balls_batch_mv",
                        "全部變化量",
                        "—",
                        "全 7",
                        PlayerWriteOp::BatchBalls {
                            mode: BatchBallOp::AllMaxMove,
                            sync_growth,
                        },
                        cx,
                    );
                })),
            );

        let active_recs: Vec<(usize, &crate::player::OrigRec)> = pl
            .recs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.slot < REC_UNUSED_SLOT || !r.name.is_empty())
            .collect();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            // 主球種 6 系統 × 2 槽
            .child(
                sb_block(
                    if self.growth_base.is_some() {
                        "球種設定（12 槽 · 同步寫入球種經驗值）"
                    } else {
                        "球種設定（12 槽）"
                    },
                    Some(toolbar_right),
                )
                .child(
                    div()
                        .p(px(10.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .children(DIR_ORDER.iter().map(|&dir| {
                            self.render_pitch_series_card(pl, dir, frozen, cx)
                        })),
                ),
            )
            // 底部可收合：原創球種記錄總覽（12 筆）
            .child(
                div()
                    .bg(c(SURFACE_BASE))
                    .border_1()
                    .border_color(c(LINE_RULE))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("orig-overview-toggle")
                            .h(px(30.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .hover(|s| s.bg(c(SURFACE_HOVER)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.orig_overview_open = !this.orig_overview_open;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(TEXT_SECONDARY))
                                    .child(format!(
                                        "{} 原創球種記錄總覽（目前 {} / 12 筆）",
                                        if self.orig_overview_open { "▼" } else { "▶" },
                                        active_recs.len()
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(c(TEXT_TERTIARY))
                                    .child("slot 寫入 ID36 後須綁定對應記錄"),
                            ),
                    )
                    .when(self.orig_overview_open, |d| {
                        d.child(
                            div()
                                .p(px(10.0))
                                .border_t_1()
                                .border_color(c(LINE_HAIR))
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .when(active_recs.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(c(TEXT_TERTIARY))
                                            .child("（無原創球種記錄）"),
                                    )
                                })
                                .children(active_recs.into_iter().map(|(ri, r)| {
                                    let rec_name = zh_name(&r.name);
                                    let kind_lbl = if r.official { "官方" } else { "自訂" };
                                    div()
                                        .h(px(26.0))
                                        .px(px(8.0))
                                        .bg(c(SURFACE_PANEL))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .font_family(FONT_HEX)
                                                        .text_size(px(11.0))
                                                        .text_color(c(TEXT_TERTIARY))
                                                        .child(format!(
                                                            "rec#{ri:02} · slot{}",
                                                            r.slot
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(FONT_JP)
                                                        .text_size(px(12.0))
                                                        .text_color(c(TEXT_PRIMARY))
                                                        .child(rec_name.clone()),
                                                )
                                                .child(sb_pill(
                                                    kind_lbl,
                                                    if r.official {
                                                        c(ABIL_BLUE_TINT)
                                                    } else {
                                                        c(ABIL_GOLD_TINT)
                                                    },
                                                    if r.official {
                                                        c(ABIL_BLUE)
                                                    } else {
                                                        c(ABIL_GOLD)
                                                    },
                                                    None,
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(c(TEXT_SECONDARY))
                                                        .child(format!("基底 {}", ball_name(r.base))),
                                                ),
                                        )
                                        .child(
                                            sb_btn(
                                                ("clr-rec", ri),
                                                "清除",
                                                BtnKind::Ghost,
                                                frozen,
                                                true,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.dispatch_write(
                                                    format!("clear_rec_{ri}"),
                                                    format!("清除原創記錄#{ri}"),
                                                    rec_name.clone(),
                                                    "空",
                                                    PlayerWriteOp::ClearOrigRec { idx: ri },
                                                    cx,
                                                );
                                            })),
                                        )
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_pitch_series_card(
        &self,
        pl: &crate::player::Player,
        dir: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .bg(c(SURFACE_PANEL))
            .border_1()
            .border_color(c(LINE_HAIR))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(26.0))
                    .px(px(10.0))
                    .bg(c(SURFACE_RAISED))
                    .border_b_1()
                    .border_color(c(LINE_HAIR))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(dir_glyph(dir))
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(TEXT_LAMP))
                            .child(DIR_SERIES[dir]),
                    )
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(11.0))
                            .text_color(c(TEXT_TERTIARY))
                            .child(DIR_UI[dir]),
                    ),
            )
            .child(
                div()
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(self.render_pitch_slot(pl, dir, false, frozen, cx))
                    .child(self.render_pitch_slot(pl, dir, true, frozen, cx)),
            )
    }

    fn render_pitch_slot(
        &self,
        pl: &crate::player::Player,
        dir: usize,
        second: bool,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let slot = dir + if second { 6 } else { 0 };
        let b = pl.balls.get(slot).cloned().unwrap_or(Ball {
            id: BALL_EMPTY,
            power: 0,
            control: 0,
            move_: 0,
        });
        let label = pl.ball_label(slot);
        let pitch_open = self.inline_picker == Some(InlinePicker::PitchId(slot));
        let orig_open = self.inline_picker == Some(InlinePicker::OrigLib(slot));
        let is_active = b.id != BALL_EMPTY;
        let is_orig = b.id == BALL_ORIGINAL;
        let slot_tag = format!("{}・第{}顆", DIR_SERIES[dir], if second { 2 } else { 1 });

        let b_for_pw_dec = b.clone();
        let b_for_pw_inc = b.clone();
        let b_for_ct_dec = b.clone();
        let b_for_ct_inc = b.clone();

        div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .p(px(6.0))
            .bg(c(SURFACE_BASE))
            .border_1()
            .border_color(if is_active {
                c(LINE_RULE)
            } else {
                c(LINE_HAIR)
            })
            // 主控制列
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(66.0))
                            .flex_none()
                            .whitespace_nowrap()
                            .font_family(FONT_HEX)
                            .text_size(px(11.0))
                            .text_color(c(TEXT_TERTIARY))
                            .child(format!("第{}顆 #{slot}", if second { 2 } else { 1 })),
                    )
                    // 球種選擇器按鈕
                    .child(
                        div()
                            .id(("ball-sel", slot))
                            .w(px(210.0))
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(px(R_CTL))
                            .bg(c(SURFACE_RAISED))
                            .border_1()
                            .border_color(if pitch_open {
                                c(TEXT_LAMP)
                            } else {
                                c(LINE_STRONG)
                            })
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .when(!frozen, |d| {
                                d.cursor_pointer().hover(|s| s.bg(c(SURFACE_HOVER)))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.guard.frozen {
                                    return;
                                }
                                this.inline_picker =
                                    if this.inline_picker == Some(InlinePicker::PitchId(slot)) {
                                        None
                                    } else {
                                        Some(InlinePicker::PitchId(slot))
                                    };
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .font_family(FONT_JP)
                                    .text_size(px(12.0))
                                    .text_color(if is_active {
                                        c(TEXT_PRIMARY)
                                    } else {
                                        c(TEXT_TERTIARY)
                                    })
                                    .truncate()
                                    .child(label.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(c(TEXT_TERTIARY))
                                    .child(if pitch_open { "▲" } else { "▼" }),
                            ),
                    )
                    // 球威 / 控球 / 變化量 7 段尺
                    .when(is_active, |d| {
                        let pw_lbl = LEVELS.get(b.power as usize).copied().unwrap_or("?");
                        let ct_lbl = LEVELS.get(b.control as usize).copied().unwrap_or("?");
                        let tag_pw = slot_tag.clone();
                        let tag_ct = slot_tag.clone();
                        let tag_mv = slot_tag.clone();
                        let b_mv = b.clone();

                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("威"),
                                )
                                .child(
                                    sb_btn(
                                        ("pw-dec", slot),
                                        "−",
                                        BtnKind::Ghost,
                                        frozen || b.power == 0,
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut nb = b_for_pw_dec.clone();
                                        let old = nb.power;
                                        nb.power = nb.power.saturating_sub(1);
                                        if let Some(c) = this.cur.as_mut() {
                                            if let Some(bs) = c.balls.get_mut(slot) {
                                                *bs = nb.clone();
                                            }
                                        }
                                        this.dispatch_write(
                                            format!("ball_{slot}"),
                                            format!("{tag_pw} 球威"),
                                            LEVELS[old.min(7) as usize],
                                            LEVELS[nb.power.min(7) as usize],
                                            PlayerWriteOp::Ball {
                                                slot,
                                                ball: nb,
                                                sync_growth: true,
                                            },
                                            cx,
                                        );
                                    })),
                                )
                                .child(grade_badge(pw_lbl))
                                .child(
                                    sb_btn(
                                        ("pw-inc", slot),
                                        "+",
                                        BtnKind::Ghost,
                                        frozen || b.power >= 7,
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut nb = b_for_pw_inc.clone();
                                        let old = nb.power;
                                        nb.power = (nb.power + 1).min(7);
                                        if let Some(c) = this.cur.as_mut() {
                                            if let Some(bs) = c.balls.get_mut(slot) {
                                                *bs = nb.clone();
                                            }
                                        }
                                        this.dispatch_write(
                                            format!("ball_{slot}"),
                                            format!("{slot_tag} 球威"),
                                            LEVELS[old.min(7) as usize],
                                            LEVELS[nb.power.min(7) as usize],
                                            PlayerWriteOp::Ball {
                                                slot,
                                                ball: nb,
                                                sync_growth: true,
                                            },
                                            cx,
                                        );
                                    })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("控"),
                                )
                                .child(
                                    sb_btn(
                                        ("ct-dec", slot),
                                        "−",
                                        BtnKind::Ghost,
                                        frozen || b.control == 0,
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut nb = b_for_ct_dec.clone();
                                        let old = nb.control;
                                        nb.control = nb.control.saturating_sub(1);
                                        if let Some(c) = this.cur.as_mut() {
                                            if let Some(bs) = c.balls.get_mut(slot) {
                                                *bs = nb.clone();
                                            }
                                        }
                                        this.dispatch_write(
                                            format!("ball_{slot}"),
                                            format!("{tag_ct} 控球"),
                                            LEVELS[old.min(7) as usize],
                                            LEVELS[nb.control.min(7) as usize],
                                            PlayerWriteOp::Ball {
                                                slot,
                                                ball: nb,
                                                sync_growth: true,
                                            },
                                            cx,
                                        );
                                    })),
                                )
                                .child(grade_badge(ct_lbl))
                                .child(
                                    sb_btn(
                                        ("ct-inc", slot),
                                        "+",
                                        BtnKind::Ghost,
                                        frozen || b.control >= 7,
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut nb = b_for_ct_inc.clone();
                                        let old = nb.control;
                                        nb.control = (nb.control + 1).min(7);
                                        if let Some(c) = this.cur.as_mut() {
                                            if let Some(bs) = c.balls.get_mut(slot) {
                                                *bs = nb.clone();
                                            }
                                        }
                                        this.dispatch_write(
                                            format!("ball_{slot}"),
                                            format!("slot{slot} 控球"),
                                            LEVELS[old.min(7) as usize],
                                            LEVELS[nb.control.min(7) as usize],
                                            PlayerWriteOp::Ball {
                                                slot,
                                                ball: nb,
                                                sync_growth: true,
                                            },
                                            cx,
                                        );
                                    })),
                                ),
                        )
                        // 非直球系：7 段變化量刻度尺（點 1..7 設定，點已亮最末格歸 0）
                        .when(dir != 5, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(c(TEXT_SECONDARY))
                                            .child("變"),
                                    )
                                    .child(
                                        div().flex().items_center().gap(px(2.0)).children(
                                            (1u8..=7).map(|seg| {
                                                let lit = b.move_ >= seg;
                                                let b_click = b_mv.clone();
                                                let tag_click = tag_mv.clone();
                                                div()
                                                    .id(("mv-seg", slot * 10 + seg as usize))
                                                    .w(px(14.0))
                                                    .h(px(18.0))
                                                    .rounded(px(1.0))
                                                    .bg(if lit {
                                                        c(TEXT_LAMP)
                                                    } else {
                                                        c(SURFACE_RAISED)
                                                    })
                                                    .border_1()
                                                    .border_color(if lit {
                                                        c(TEXT_LAMP)
                                                    } else {
                                                        c(LINE_RULE)
                                                    })
                                                    .when(!frozen, |d| {
                                                        d.cursor_pointer()
                                                            .hover(|s| s.border_color(c(TEXT_LAMP)))
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        if this.guard.frozen {
                                                            return;
                                                        }
                                                        let mut nb = b_click.clone();
                                                        let old = nb.move_;
                                                        nb.move_ = if old == seg { 0 } else { seg };
                                                        if let Some(c) = this.cur.as_mut() {
                                                            if let Some(bs) = c.balls.get_mut(slot)
                                                            {
                                                                *bs = nb.clone();
                                                            }
                                                        }
                                                        this.dispatch_write(
                                                            format!("ball_{slot}"),
                                                            format!("{tag_click} 變化量"),
                                                            format!("{old}"),
                                                            format!("{}", nb.move_),
                                                            PlayerWriteOp::Ball {
                                                                slot,
                                                                ball: nb,
                                                                sync_growth: true,
                                                            },
                                                            cx,
                                                        );
                                                    }))
                                            }),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .w(px(16.0))
                                            .font_family(FONT_NUM)
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c(TEXT_LAMP))
                                            .child(format!("{}", b.move_)),
                                    ),
                            )
                        })
                    }),
            )
            // 展開：球種 ID 選擇清單
            .when(pitch_open, |d| {
                let opts: Vec<u8> = if self.cross_dir {
                    let mut v = vec![BALL_EMPTY, BALL_ORIGINAL];
                    v.extend(
                        BALL_NAMES
                            .iter()
                            .map(|e| e.0)
                            .filter(|&id| id != BALL_ORIGINAL),
                    );
                    v
                } else {
                    balls_for_dir(dir)
                };
                d.child(
                    div()
                        .p(px(8.0))
                        .bg(c(SURFACE_VOID))
                        .border_1()
                        .border_color(c(LINE_STRONG))
                        .flex()
                        .flex_wrap()
                        .gap(px(4.0))
                        .children(opts.into_iter().map(|opt_id| {
                            let b_cur = b.clone();
                            let opt_lbl = if opt_id == BALL_ORIGINAL {
                                "★ 原創球種".to_string()
                            } else {
                                ball_name(opt_id)
                            };
                            sb_filter_chip(
                                ("ball-opt", slot * 100 + opt_id as usize),
                                opt_lbl.clone(),
                                b.id == opt_id,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.inline_picker = None;
                                if b_cur.id == opt_id {
                                    cx.notify();
                                    return;
                                }
                                let mut nb = b_cur.clone();
                                nb.id = opt_id;
                                if opt_id == BALL_EMPTY {
                                    nb.power = 0;
                                    nb.control = 0;
                                    nb.move_ = 0;
                                } else if nb.power == 0 {
                                    nb.power = 7;
                                    nb.control = 7;
                                    nb.move_ = if dir == 5 { 0 } else { 4 };
                                }
                                if let Some(c) = this.cur.as_mut() {
                                    if let Some(bs) = c.balls.get_mut(slot) {
                                        *bs = nb.clone();
                                    }
                                }
                                this.dispatch_write(
                                    format!("ball_{slot}"),
                                    format!("slot{slot} 球種"),
                                    ball_name(b_cur.id),
                                    opt_lbl.clone(),
                                    PlayerWriteOp::Ball {
                                        slot,
                                        ball: nb,
                                        sync_growth: true,
                                    },
                                    cx,
                                );
                            }))
                        })),
                )
            })
            // 若為原創球種 (ID=36)：顯示原創內容與可搜尋球種庫選擇器
            .when(is_orig, |d| {
                let curname = pl
                    .rec_for_slot(slot)
                    .map(|r| r.name.clone())
                    .unwrap_or_default();
                let sel_txt = if curname.is_empty() {
                    "尚未指定原創內容（點右側從球種庫挑選）".to_string()
                } else {
                    zh_name(&curname)
                };
                d.child(
                    div()
                        .pl(px(58.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(c(TEXT_TERTIARY))
                                        .child("↳ 原創內容"),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_JP)
                                        .text_size(px(12.0))
                                        .text_color(if curname.is_empty() {
                                            c(STATE_WARN)
                                        } else {
                                            c(ABIL_GOLD)
                                        })
                                        .child(sel_txt),
                                )
                                .child(
                                    sb_btn(
                                        ("orig-pick-btn", slot),
                                        if orig_open {
                                            "收起球種庫 ▲"
                                        } else {
                                            "挑選原創球種 ▼"
                                        },
                                        BtnKind::Default,
                                        frozen,
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if this.inline_picker == Some(InlinePicker::OrigLib(slot)) {
                                            this.inline_picker = None;
                                        } else {
                                            this.inline_picker = Some(InlinePicker::OrigLib(slot));
                                            this.orig_picker_all_dirs = this.cross_dir;
                                            this.orig_search_input
                                                .update(cx, |s, cx| s.focus(window, cx));
                                        }
                                        cx.notify();
                                    })),
                                ),
                        )
                        .when(orig_open, |d| {
                            d.child(self.render_origlib_picker(slot, dir, &curname, cx))
                        }),
                )
            })
    }

    fn render_origlib_picker(
        &self,
        slot: usize,
        dir: usize,
        curname: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let q = self.orig_search_input.read(cx).value().to_string();
        let filtered: Vec<usize> = (0..self.origlib.len())
            .filter(|&i| {
                let e = &self.origlib[i];
                let dir_ok = self.orig_picker_all_dirs || e.dir == dir;
                let text_ok = matches_player_query(&e.name, &q)
                    || matches_player_query(&zh_name(&e.name), &q)
                    || matches_player_query(&e.holder, &q);
                dir_ok && text_ok
            })
            .collect();

        div()
            .p(px(8.0))
            .bg(c(SURFACE_VOID))
            .border_1()
            .border_color(c(LINE_STRONG))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.orig_search_input).xsmall().cleanable(true)),
                    )
                    .child(
                        div()
                            .flex()
                            .border_1()
                            .border_color(c(LINE_RULE))
                            .rounded(px(R_CTL))
                            .overflow_hidden()
                            .child(
                                sb_seg_btn(
                                    ("orig-same-dir", slot),
                                    "同系統",
                                    !self.orig_picker_all_dirs,
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.orig_picker_all_dirs = false;
                                    cx.notify();
                                })),
                            )
                            .child(
                                sb_seg_btn(
                                    ("orig-all-dir", slot),
                                    "全系統",
                                    self.orig_picker_all_dirs,
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.orig_picker_all_dirs = true;
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(
                div()
                    .id(("orig-lib-scroll", slot))
                    .max_h(px(200.0))
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .when(self.origlib.is_empty(), |d| {
                        d.p(px(8.0)).child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c(STATE_WARN))
                                .child("球種庫為空，請先按上方「蒐集」從遊戲建立 origlib.json"),
                        )
                    })
                    .when(!self.origlib.is_empty() && filtered.is_empty(), |d| {
                        d.p(px(8.0)).child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child("沒有符合條件的原創球種（可切換「全系統」檢視全部）"),
                        )
                    })
                    .children(filtered.into_iter().map(|i| {
                        let e = &self.origlib[i];
                        let selected = e.name == curname;
                        let raw = e.raw.clone();
                        let nm = e.name.clone();
                        let disp = zh_name(&e.name);
                        let is_official = e.kind != "自訂";
                        div()
                            .id(("orig-entry", slot * 1000 + i))
                            .h(px(26.0))
                            .px(px(8.0))
                            .bg(if selected {
                                c(SURFACE_SELECTED)
                            } else {
                                c(SURFACE_PANEL)
                            })
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(SURFACE_HOVER)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.inline_picker = None;
                                this.dispatch_write(
                                    format!("orig_rec_{slot}"),
                                    format!("slot{slot} 原創球種"),
                                    "—",
                                    nm.clone(),
                                    PlayerWriteOp::ApplyOrigRec {
                                        slot,
                                        raw: raw.clone(),
                                    },
                                    cx,
                                );
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_family(FONT_JP)
                                            .text_size(px(12.0))
                                            .text_color(if selected {
                                                c(TEXT_LAMP)
                                            } else {
                                                c(TEXT_PRIMARY)
                                            })
                                            .truncate()
                                            .child(disp),
                                    )
                                    .child(sb_pill(
                                        e.kind.clone(),
                                        if is_official {
                                            c(ABIL_BLUE_TINT)
                                        } else {
                                            c(ABIL_GOLD_TINT)
                                        },
                                        if is_official {
                                            c(ABIL_BLUE)
                                        } else {
                                            c(ABIL_GOLD)
                                        },
                                        None,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_none()
                                    .text_size(px(11.0))
                                    .text_color(c(TEXT_TERTIARY))
                                    .child(format!("基底 {}", ball_name(e.base)))
                                    .child(
                                        div()
                                            .font_family(FONT_JP)
                                            .text_color(c(TEXT_SECONDARY))
                                            .child(e.holder.clone()),
                                    ),
                            )
                    })),
            )
    }
}

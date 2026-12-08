//! Tab 4：特殊能力（11 等級特能、栄冠野手風格、68 項 4 色獨立變體特能零假互斥、L2 確認彈窗與 L3 清空）。

use crate::engine::PlayerWriteOp;
use crate::player::{
    abil_is_graded, abil_name, abil_nib, set_nib_buf, ABIL_BITS, ABIL_BYTES, ABIL_GRADED,
    ABIL_GRADED_BIT3, ABIL_GRADED_OPTIONAL, ABIL_NIBBLES,
};
use crate::ui::app::{AbilFilter, AppMode, PeditApp};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui_state::{matches_player_query, AbilWriteGate, PendingL2Confirm};
use gpui_kit::{
    component::{input::Input, switch::Switch, Disableable as _, Sizable as _},
    div, prelude::FluentBuilder as _, px, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
};
use std::time::Instant;

const FIELDER_GRADE_OPTS: [(u8, &str); 7] = [
    (0, "G"),
    (1, "F"),
    (2, "E"),
    (3, "D"),
    (4, "C"),
    (5, "B"),
    (6, "A"),
];

impl PeditApp {
    pub(crate) fn render_tab_special(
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
            // 1. 11 項等級能力（n0..n10，永遠不渲染必當機值 4/0xC，保留 bit3）
            .child(self.render_graded_abil_block(pl, frozen, cx))
            // 2. 栄冠野手風格（打擊積極性／選球眼 G..A／人氣）
            .when(is_koshien, |d| {
                d.child(self.render_fielder_style_block(pl, addr, frozen, cx))
            })
            // 3. 68 項變體能力（藍/紅/金/紫 4 色，全數獨立 bit 切換，零假互斥）
            .child(self.render_variant_abil_block(pl, addr, frozen, cx))
            .into_any_element()
    }

    fn apply_abil_nibble_checked(
        &mut self,
        nibble: usize,
        new_val: u8,
        label: String,
        cx: &mut Context<Self>,
    ) {
        let Some(ref cur) = self.cur else {
            return;
        };
        let addr = cur.addr;
        let name = cur.name.clone();
        let old_val = abil_nib(&cur.abil, nibble);

        match self.guard.check_abil_write(nibble, new_val) {
            AbilWriteGate::BlockedL0Crash => {
                self.set_toast(
                    format!("已攔截必當機特能值：n{nibble} = 0x{new_val:X}"),
                    true,
                );
                cx.notify();
            }
            AbilWriteGate::BlockedL1Frozen => {
                self.set_toast("位址已凍結，無法修改特殊能力", true);
                cx.notify();
            }
            AbilWriteGate::NeedsL2Confirm => {
                self.guard.pending_l2 = Some(PendingL2Confirm {
                    target_addr: addr,
                    target_name: name,
                    nibble,
                    new_val,
                    label,
                });
                cx.notify();
            }
            AbilWriteGate::Allow { unseen_warning } => {
                if let Some(c) = self.cur.as_mut() {
                    set_nib_buf(&mut c.abil, nibble, new_val);
                }
                let allow_unseen = !abil_is_graded(nibble) || self.guard.allow_unseen_graded;
                if unseen_warning && !abil_is_graded(nibble) {
                    self.set_toast(
                        format!(
                            "已寫入 {label}（提示：n{nibble}=0x{new_val:X} 為少見組合，如畫面異常可取消勾選）"
                        ),
                        false,
                    );
                }
                self.dispatch_write(
                    format!("abil_n{nibble}"),
                    label,
                    format!("0x{old_val:X}"),
                    format!("0x{new_val:X}"),
                    PlayerWriteOp::AbilNibble {
                        nibble,
                        val: new_val,
                        allow_unseen,
                    },
                    cx,
                );
            }
        }
    }

    fn render_graded_abil_block(
        &self,
        pl: &crate::player::Player,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let header_right = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                Switch::new("sw-allow-unseen-graded")
                    .checked(self.guard.allow_unseen_graded)
                    .label("允許未觀察等級")
                    .small()
                    .color(c(STATE_WARN))
                    .tooltip(
                        "僅影響 n0..n10 等級格的 L2 確認彈窗（必當機值 4/0xC 仍永久禁止）；不影響下方 68 項變體能力。",
                    )
                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                        this.guard.allow_unseen_graded = *checked;
                        cx.notify();
                    })),
            )
            .child(
                sb_btn(
                    "btn-max-abil-grades",
                    "★ 等級全部拉滿（保留附加）",
                    if self.growth_base.is_some() {
                        BtnKind::Primary
                    } else {
                        BtnKind::Strong
                    },
                    frozen,
                    true,
                )
                .tooltip(tip(
                    "將 11 項等級特能拉至實機觀察過的最高等級，同時完整保留各格 bit3 附加能力（選配型 n2/n3 原為無時不強塞）",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.dispatch_write(
                        "abil_max_grades",
                        "等級特能拉滿",
                        "—",
                        "最高安全等級",
                        PlayerWriteOp::MaxAbilGrades,
                        cx,
                    );
                })),
            );

        sb_block("等級特殊能力（n0..n10 · 不提供當機值 4/0xC）", Some(header_right)).child(
            div()
                .p(px(10.0))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .children(ABIL_GRADED.iter().map(|&n| {
                    let optional = ABIL_GRADED_OPTIONAL.contains(&n);
                    let nib = abil_nib(&pl.abil, n);
                    let lv_val = nib & 7;
                    let extra_on = (nib & 8) != 0;
                    let bit3_name = ABIL_GRADED_BIT3
                        .iter()
                        .find(|e| e.0 == n)
                        .map(|e| e.1)
                        .unwrap_or("");
                    let name = abil_name(n);

                    // 永不渲染 val=4（L0 硬擋）
                    let opts: Vec<(u8, &str)> = if optional {
                        vec![
                            (0, "無"),
                            (5, "G"),
                            (6, "F"),
                            (7, "E"),
                            (1, "C"),
                            (2, "B"),
                            (3, "A"),
                        ]
                    } else {
                        vec![
                            (5, "G"),
                            (6, "F"),
                            (7, "E"),
                            (0, "D"),
                            (1, "C"),
                            (2, "B"),
                            (3, "A"),
                        ]
                    };

                    div()
                        .h(px(30.0))
                        .px(px(8.0))
                        .bg(c(SURFACE_PANEL))
                        .border_1()
                        .border_color(c(LINE_HAIR))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .w(px(28.0))
                                        .font_family(FONT_HEX)
                                        .text_size(px(10.0))
                                        .text_color(c(TEXT_TERTIARY))
                                        .child(format!("n{n:02}")),
                                )
                                .child(
                                    div()
                                        .w(px(74.0))
                                        .font_family(FONT_UI)
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_PRIMARY))
                                        .child(name),
                                )
                                .child(
                                    div().flex().gap(px(2.0)).children(opts.into_iter().map(
                                        |(v, lbl)| {
                                            let active = lv_val == v;
                                            let (bg, fg, edge) = if lbl == "無" {
                                                (c(SURFACE_RAISED), c(TEXT_SECONDARY), Some(c(LINE_STRONG)))
                                            } else {
                                                grade_colors(lbl)
                                            };
                                            div()
                                                .id(("g-abil", n * 16 + v as usize))
                                                .w(px(26.0))
                                                .h(px(22.0))
                                                .rounded(px(R_CTL))
                                                .bg(if active { bg } else { c(SURFACE_BASE) })
                                                .border_1()
                                                .border_color(if active {
                                                    edge.unwrap_or(bg)
                                                } else {
                                                    c(LINE_HAIR)
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .font_family(FONT_NUM)
                                                .text_size(px(12.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(if active {
                                                    fg
                                                } else {
                                                    c(TEXT_TERTIARY)
                                                })
                                                .when(!frozen, |d| {
                                                    d.cursor_pointer()
                                                        .hover(|s| s.border_color(c(TEXT_LAMP)))
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    // 嚴格保留 bit3（即使選配型設為「無」也不洗掉 bit3！）
                                                    let nv = (nib & 8) | v;
                                                    this.apply_abil_nibble_checked(
                                                        n,
                                                        nv,
                                                        format!("{name} → {lbl}"),
                                                        cx,
                                                    );
                                                }))
                                                .child(lbl)
                                        },
                                    )),
                                ),
                        )
                        // 右側：bit3 獨立附加特能（永遠可獨立切換）
                        .child(
                            div()
                                .id(("g-bit3", n))
                                .h(px(22.0))
                                .min_w(px(116.0))
                                .px(px(8.0))
                                .rounded(px(R_CTL))
                                .bg(if extra_on {
                                    c(ABIL_BLUE_TINT)
                                } else {
                                    c(SURFACE_BASE)
                                })
                                .border_1()
                                .border_color(if extra_on {
                                    c(ABIL_BLUE)
                                } else {
                                    c(LINE_RULE)
                                })
                                .border_l_2()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.0))
                                .when(!frozen && !bit3_name.is_empty(), |d| {
                                    d.cursor_pointer()
                                        .hover(|s| s.border_color(c(ABIL_BLUE)))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if bit3_name.is_empty() {
                                        return;
                                    }
                                    let nv = (nib & 7) | if extra_on { 0 } else { 8 };
                                    this.apply_abil_nibble_checked(
                                        n,
                                        nv,
                                        format!(
                                            "{bit3_name} ({})",
                                            if extra_on { "關" } else { "開" }
                                        ),
                                        cx,
                                    );
                                }))
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .text_size(px(12.0))
                                        .text_color(if extra_on {
                                            c(TEXT_LAMP)
                                        } else {
                                            c(TEXT_SECONDARY)
                                        })
                                        .child(bit3_name),
                                )
                                .child(status_lamp(
                                    if extra_on {
                                        LampKind::Synced
                                    } else {
                                        LampKind::Off
                                    },
                                    false,
                                )),
                        )
                })),
        )
    }

    fn render_fielder_style_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cur_agg = pl.batting_aggression;
        let cur_disc = pl.plate_discipline;
        let cur_pop = pl.popularity;

        sb_block("栄冠野手風格（+0xA5B / +0xA53 / +0xA30）", None).child(
            div()
                .p(px(10.0))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(field_sync_lamp(
                            self.write_tracker.field_state(addr, "batting_aggression"),
                        ))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c(TEXT_SECONDARY))
                                .child("打擊積極性"),
                        )
                        .child(div().flex().gap(px(2.0)).children(
                            FIELDER_GRADE_OPTS.iter().map(|&(v, lbl)| {
                                let active = cur_agg == v;
                                let (bg, fg, _) = grade_colors(lbl);
                                div()
                                    .id(("agg-lv", v as usize))
                                    .w(px(24.0))
                                    .h(px(22.0))
                                    .rounded(px(R_CTL))
                                    .bg(if active { bg } else { c(SURFACE_PANEL) })
                                    .border_1()
                                    .border_color(if active { bg } else { c(LINE_RULE) })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .font_family(FONT_NUM)
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if active { fg } else { c(TEXT_TERTIARY) })
                                    .when(!frozen, |d| {
                                        d.cursor_pointer().hover(|s| s.border_color(c(TEXT_LAMP)))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.guard.frozen {
                                            return;
                                        }
                                        if let Some(c) = this.cur.as_mut() {
                                            c.batting_aggression = v;
                                        }
                                        this.dispatch_write(
                                            "batting_aggression",
                                            "打擊積極性",
                                            FIELDER_GRADE_OPTS
                                                .get(cur_agg as usize)
                                                .map(|e| e.1)
                                                .unwrap_or("?"),
                                            lbl,
                                            PlayerWriteOp::BattingAggression { grade: v },
                                            cx,
                                        );
                                    }))
                                    .child(lbl)
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(field_sync_lamp(
                            self.write_tracker.field_state(addr, "plate_discipline"),
                        ))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c(TEXT_SECONDARY))
                                .child("選球眼"),
                        )
                        .child(div().flex().gap(px(2.0)).children(
                            FIELDER_GRADE_OPTS.iter().map(|&(v, lbl)| {
                                let active = cur_disc == v;
                                let (bg, fg, _) = grade_colors(lbl);
                                div()
                                    .id(("disc-lv", v as usize))
                                    .w(px(24.0))
                                    .h(px(22.0))
                                    .rounded(px(R_CTL))
                                    .bg(if active { bg } else { c(SURFACE_PANEL) })
                                    .border_1()
                                    .border_color(if active { bg } else { c(LINE_RULE) })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .font_family(FONT_NUM)
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if active { fg } else { c(TEXT_TERTIARY) })
                                    .when(!frozen, |d| {
                                        d.cursor_pointer().hover(|s| s.border_color(c(TEXT_LAMP)))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.guard.frozen {
                                            return;
                                        }
                                        if let Some(c) = this.cur.as_mut() {
                                            c.plate_discipline = v;
                                        }
                                        this.dispatch_write(
                                            "plate_discipline",
                                            "選球眼",
                                            FIELDER_GRADE_OPTS
                                                .get(cur_disc as usize)
                                                .map(|e| e.1)
                                                .unwrap_or("?"),
                                            lbl,
                                            PlayerWriteOp::PlateDiscipline { grade: v },
                                            cx,
                                        );
                                    }))
                                    .child(lbl)
                            }),
                        )),
                )
                .child(
                    Switch::new("sw-popularity")
                        .checked(cur_pop)
                        .label("人氣(投/野)")
                        .small()
                        .color(c(ABIL_GOLD))
                        .disabled(frozen)
                        .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                            let on = *checked;
                            if let Some(c) = this.cur.as_mut() {
                                c.popularity = on;
                            }
                            this.dispatch_write(
                                "popularity",
                                "人氣",
                                if cur_pop { "有" } else { "無" },
                                if on { "有" } else { "無" },
                                PlayerWriteOp::Popularity { on },
                                cx,
                            );
                        })),
                ),
        )
    }

    fn render_variant_abil_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let q = self.abil_search_input.read(cx).value().to_string();
        let now = Instant::now();
        let clear_armed = self.guard.is_l3_armed("clear_abil", Some(addr), now);

        let mut active_count = 0usize;
        let mut items: Vec<(usize, u8, &'static str, AbilCat, bool)> = Vec::with_capacity(68);
        for n in 0..ABIL_NIBBLES {
            if abil_is_graded(n) {
                continue;
            }
            let nib = abil_nib(&pl.abil, n);
            for b in 0..4u8 {
                let Some(name) = ABIL_BITS
                    .iter()
                    .find(|e| e.0 == n && e.1 == b)
                    .map(|e| e.2)
                else {
                    continue;
                };
                let on = ((nib >> b) & 1) != 0;
                if on {
                    active_count += 1;
                }
                let cat = variant_cat(n, b);
                let cat_ok = match self.abil_filter {
                    AbilFilter::All => true,
                    AbilFilter::Blue => cat == AbilCat::Blue,
                    AbilFilter::Red => cat == AbilCat::Red,
                    AbilFilter::Gold => cat == AbilCat::Gold,
                    AbilFilter::Violet => cat == AbilCat::Violet,
                    AbilFilter::ActiveOnly => on,
                };
                if cat_ok && matches_player_query(name, &q) {
                    items.push((n, b, name, cat, on));
                }
            }
        }

        let hex_str = pl
            .abil
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");

        let header_right = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .font_family(FONT_HEX)
                    .text_size(px(11.0))
                    .text_color(c(TEXT_SECONDARY))
                    .child(format!("已啟用 {active_count} / 68")),
            )
            .child(
                sb_btn(
                    "btn-clear-all-abil",
                    if clear_armed {
                        "再次點擊確認：全部清空"
                    } else {
                        "全部清空"
                    },
                    if clear_armed {
                        BtnKind::ArmedDanger
                    } else {
                        BtnKind::Ghost
                    },
                    frozen,
                    true,
                )
                .tooltip(tip("L3 兩段確認：將此選手 14-byte 特殊能力區全數歸零"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.trigger_l3("clear_abil", Some(addr), cx) {
                        if let Some(c) = this.cur.as_mut() {
                            c.abil = [0u8; ABIL_BYTES];
                        }
                        this.dispatch_write(
                            "abil_clear",
                            "特殊能力全部清空",
                            "—",
                            "全 0",
                            PlayerWriteOp::AbilBytes {
                                bytes: [0u8; ABIL_BYTES],
                                allow_unseen: true,
                            },
                            cx,
                        );
                    }
                })),
            );

        let filter_btn = |id: &'static str, lbl: &'static str, f: AbilFilter, cx: &mut Context<Self>| {
            sb_filter_chip(id, lbl, self.abil_filter == f).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.abil_filter = f;
                    cx.notify();
                },
            ))
        };

        sb_block("變體特殊能力（68 項 · 全數獨立 bit 切換）", Some(header_right)).child(
            div()
                .p(px(10.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(c(TEXT_TERTIARY))
                        .child("含 18 項獨立 1-bit 旗標與 25 組 2-bit 欄位；所有正面能力與變體 bit 皆可獨立勾選（無假互斥限制），成對正負／輕重同開時畫面僅繪製其一。"),
                )
                // 篩選與搜尋列
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(px(210.0))
                                .child(Input::new(&self.abil_search_input).xsmall().cleanable(true)),
                        )
                        .child(filter_btn("af-all", "全部", AbilFilter::All, cx))
                        .child(filter_btn("af-active", "已啟用", AbilFilter::ActiveOnly, cx))
                        .child(filter_btn("af-blue", "藍特", AbilFilter::Blue, cx))
                        .child(filter_btn("af-gold", "金特", AbilFilter::Gold, cx))
                        .child(filter_btn("af-red", "紅特", AbilFilter::Red, cx))
                        .child(filter_btn("af-violet", "紫/風格", AbilFilter::Violet, cx)),
                )
                // 4 色左條高密度晶片矩陣
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(5.0))
                        .children(items.into_iter().map(|(n, b, name, cat, on)| {
                            let (accent, tint, dim) = cat.colors();
                            let nib = abil_nib(&pl.abil, n);
                            div()
                                .id(("v-abil", n * 4 + b as usize))
                                .h(px(26.0))
                                .min_w(px(136.0))
                                .px(px(8.0))
                                .bg(if on { tint } else { c(SURFACE_PANEL) })
                                .border_1()
                                .border_color(if on { accent } else { c(LINE_HAIR) })
                                .border_l_2()
                                .rounded(px(R_CTL))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.0))
                                .when(!frozen, |d| {
                                    d.cursor_pointer().hover(move |s| {
                                        s.border_color(accent).bg(if on {
                                            tint
                                        } else {
                                            c(SURFACE_HOVER)
                                        })
                                    })
                                })
                                .tooltip(tip(format!(
                                    "{name}（n{n} bit{b} · 點擊獨立切換，無互斥鎖定）"
                                )))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let nv = if on {
                                        nib & !(1 << b)
                                    } else {
                                        nib | (1 << b)
                                    };
                                    this.apply_abil_nibble_checked(
                                        n,
                                        nv,
                                        format!("{name} ({})", if on { "關" } else { "開" }),
                                        cx,
                                    );
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(
                                            div()
                                                .w(px(3.0))
                                                .h(px(14.0))
                                                .bg(if on { accent } else { dim }),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_UI)
                                                .text_size(px(12.0))
                                                .font_weight(if on {
                                                    FontWeight::BOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(if on {
                                                    c(TEXT_LAMP)
                                                } else {
                                                    c(TEXT_SECONDARY)
                                                })
                                                .child(name),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_HEX)
                                        .text_size(px(10.0))
                                        .text_color(if on { accent } else { c(TEXT_DISABLED) })
                                        .child(format!("n{n}.{b}")),
                                )
                        })),
                )
                // 14-byte 原始 Hex 狀態條
                .child(
                    div()
                        .pt(px(6.0))
                        .border_t_1()
                        .border_color(c(LINE_HAIR))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child("+0x08..+0x15"),
                        )
                        .child(
                            div()
                                .font_family(FONT_HEX)
                                .text_size(px(11.0))
                                .text_color(c(TEXT_SECONDARY))
                                .child(hex_str),
                        ),
                ),
        )
    }

    /// L2 未觀察等級特能確認彈窗（僅對 `n0..n10` 觸發；確認時再次檢驗未凍結且目標未切換）。
    pub(crate) fn render_l2_confirm_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ref pending) = self.guard.pending_l2 else {
            return div().into_any_element();
        };
        let p = pending.clone();

        div()
            .id("l2-confirm-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .bg(c(SURFACE_VOID).opacity(0.65))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(420.0))
                    .bg(c(SURFACE_RAISED))
                    .border_1()
                    .border_color(c(STATE_WARN))
                    .rounded(px(R_FLOAT))
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(status_lamp(LampKind::Warn, true))
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(STATE_WARN))
                                    .child("L2 確認：未觀察過的等級特能組合"),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(12.0))
                            .text_color(c(TEXT_PRIMARY))
                            .child(format!(
                                "選手「{}」的等級格 n{} = 0x{:X}（{}）未曾出現在 1,491 位實機樣本中。雖非已知必當機值（4/0xC），仍建議確認後再寫入。",
                                p.target_name, p.nibble, p.new_val, p.label
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                sb_btn("btn-l2-cancel", "取消", BtnKind::Default, false, false)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.guard.pending_l2 = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                sb_btn("btn-l2-confirm", "確認寫入", BtnKind::Primary, false, false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let Some(p) = this.guard.pending_l2.take() else {
                                            return;
                                        };
                                        if this.guard.frozen
                                            || this.selected_addr != Some(p.target_addr)
                                            || this.cur.as_ref().map(|c| c.name.as_str())
                                                != Some(p.target_name.as_str())
                                        {
                                            this.set_toast("目標已切換或凍結，取消 L2 寫入", true);
                                            cx.notify();
                                            return;
                                        }
                                        let old = this
                                            .cur
                                            .as_ref()
                                            .map(|c| abil_nib(&c.abil, p.nibble))
                                            .unwrap_or(0);
                                        if let Some(c) = this.cur.as_mut() {
                                            set_nib_buf(&mut c.abil, p.nibble, p.new_val);
                                        }
                                        this.dispatch_write(
                                            format!("abil_n{}", p.nibble),
                                            p.label,
                                            format!("0x{old:X}"),
                                            format!("0x{:X}", p.new_val),
                                            PlayerWriteOp::AbilNibble {
                                                nibble: p.nibble,
                                                val: p.new_val,
                                                allow_unseen: true,
                                            },
                                            cx,
                                        );
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}

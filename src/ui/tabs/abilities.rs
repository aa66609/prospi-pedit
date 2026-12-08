//! Tab 1：基本能力（球速／耐力 28×44 電光數字、8 項能力 S~G、明星成長經驗值草稿、栄冠個人特質）。

use crate::engine::PlayerWriteOp;
use crate::player::{
    academic_for_rank, academic_max_books, academic_rank_name, recruit_eval_stars, stat_grade,
    ACADEMIC_RANKS, SPEED_UI_MAX, STAT_NAMES, STAT_UI_MAX,
};
use crate::star::{
    exp_for_stat, speed_for_exp_with_thresholds, stat_for_exp, EXP_IDX_SPEED, GROWTH_EXP_MAX,
    GROWTH_EXP_NAMES, GROWTH_FIELD_MAX, GROWTH_FROM_PLAYER,
};
use crate::ui::app::{AppMode, InlinePicker, PeditApp};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use gpui_kit::{
    component::{slider::Slider, switch::Switch, Disableable as _, Sizable as _},
    div, prelude::FluentBuilder as _, px, Context, FontWeight, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window,
};

const PERSONALITY_NAMES: [&str; 8] = [
    "非常普通",
    "調皮型",
    "熱血男兒",
    "冷靜型",
    "內向",
    "天才",
    "人來瘋",
    "精明幹練",
];

const MOOD_NAMES: [&str; 4] = ["超興奮", "興奮", "普通", "消沉"];

impl PeditApp {
    pub(crate) fn render_tab_abilities(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(ref pl) = self.cur else {
            return div().into_any_element();
        };
        let addr = pl.addr;
        let frozen = self.guard.frozen;
        let is_cand = self.is_candidate_mode();
        let is_koshien = self.mode == AppMode::Koshien;

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            // 1. 球速與耐力（28×44 電光板數字卡）
            .child(self.render_speed_stamina_block(pl, addr, frozen, cx))
            // 2. 8 項基本能力（2 欄高密度矩陣）
            .child(self.render_basic_stats_block(pl, addr, frozen, cx))
            // 3. 明星模式成長經驗值（僅存在 +0xB014 時顯示）
            .when_some(self.growth_base, |d, gb| {
                d.child(self.render_growth_block(gb, frozen, cx))
            })
            // 4. 栄冠個人特質（候選模式精簡顯示天才＋招募評價；一般部員顯示完整個人特質）
            .when(is_koshien, |d| {
                if is_cand {
                    d.child(self.render_candidate_traits_block(pl, addr, frozen, cx))
                } else {
                    d.child(self.render_koshien_traits_block(pl, addr, frozen, cx))
                }
            })
            .into_any_element()
    }

    fn apply_pack_step(
        &mut self,
        new_spd: u16,
        new_sta: u16,
        is_speed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.guard.frozen {
            return;
        }
        let Some((old_spd, old_sta, pack_hi)) = self.cur.as_mut().map(|c| {
            let old = (c.speed, c.stamina, c.pack_hi);
            c.speed = new_spd;
            c.stamina = new_sta;
            old
        }) else {
            return;
        };
        let (key, lbl, old_s, new_s) = if is_speed {
            ("speed", "球速", format!("{old_spd}"), format!("{new_spd}"))
        } else {
            ("stamina", "耐力", format!("{old_sta}"), format!("{new_sta}"))
        };
        self.sync_sliders_from_cur(window, cx);
        let sync_growth = self.should_sync_growth();
        self.dispatch_write(
            key,
            lbl,
            old_s,
            new_s,
            PlayerWriteOp::Pack {
                speed: new_spd,
                stamina: new_sta,
                pack_hi,
                sync_growth,
            },
            cx,
        );
    }

    fn render_speed_stamina_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let speed = pl.speed;
        let stamina = pl.stamina;
        let spd_dec = speed.saturating_sub(1).max(80);
        let spd_inc = (speed + 1).min(SPEED_UI_MAX);
        let sta_dec = stamina.saturating_sub(1);
        let sta_inc = (stamina + 1).min(99);

        let block_title = if self.growth_base.is_some() {
            "球速・耐力（修改同步經驗值）"
        } else {
            "球速・耐力"
        };
        sb_block(block_title, None).child(
            div()
                .p(px(12.0))
                .flex()
                .flex_wrap()
                .gap(px(16.0))
                // 球速卡
                .child(
                    div()
                        .flex_1()
                        .min_w(px(300.0))
                        .p(px(10.0))
                        .bg(c(SURFACE_PANEL))
                        .border_1()
                        .border_color(c(LINE_HAIR))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(scoreboard_digits(speed, 3))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(field_sync_lamp(
                                                    self.write_tracker.field_state(addr, "speed"),
                                                ))
                                                .child(
                                                    div()
                                                        .font_family(FONT_UI)
                                                        .text_size(px(13.0))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(c(TEXT_PRIMARY))
                                                        .child("球速 km/h"),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(FONT_HEX)
                                                        .text_size(px(11.0))
                                                        .text_color(c(TEXT_TERTIARY))
                                                        .child("80..175"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.0))
                                                .child(
                                                    sb_btn(
                                                        "spd-dec",
                                                        "−",
                                                        BtnKind::Default,
                                                        frozen || speed <= 80,
                                                        true,
                                                    )
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.apply_pack_step(spd_dec, stamina, true, window, cx);
                                                    })),
                                                )
                                                .child(
                                                    sb_btn(
                                                        "spd-inc",
                                                        "+",
                                                        BtnKind::Default,
                                                        frozen || speed >= SPEED_UI_MAX,
                                                        true,
                                                    )
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.apply_pack_step(spd_inc, stamina, true, window, cx);
                                                    })),
                                                )
                                                .child(
                                                    sb_btn(
                                                        "spd-max",
                                                        "175",
                                                        BtnKind::Ghost,
                                                        frozen || speed == SPEED_UI_MAX,
                                                        true,
                                                    )
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.apply_pack_step(SPEED_UI_MAX, stamina, true, window, cx);
                                                    })),
                                                ),
                                        ),
                                )
                                .child(Slider::new(&self.sliders.speed).disabled(frozen)),
                        ),
                )
                // 耐力卡
                .child(
                    div()
                        .flex_1()
                        .min_w(px(300.0))
                        .p(px(10.0))
                        .bg(c(SURFACE_PANEL))
                        .border_1()
                        .border_color(c(LINE_HAIR))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(scoreboard_digits(stamina, 2))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(field_sync_lamp(
                                                    self.write_tracker.field_state(addr, "stamina"),
                                                ))
                                                .child(
                                                    div()
                                                        .font_family(FONT_UI)
                                                        .text_size(px(13.0))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(c(TEXT_PRIMARY))
                                                        .child("耐力"),
                                                )
                                                .child(grade_badge(stat_grade(stamina as u8))),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.0))
                                                .child(
                                                    sb_btn(
                                                        "sta-dec",
                                                        "−",
                                                        BtnKind::Default,
                                                        frozen || stamina == 0,
                                                        true,
                                                    )
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.apply_pack_step(speed, sta_dec, false, window, cx);
                                                    })),
                                                )
                                                .child(
                                                    sb_btn(
                                                        "sta-inc",
                                                        "+",
                                                        BtnKind::Default,
                                                        frozen || stamina >= 99,
                                                        true,
                                                    )
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.apply_pack_step(speed, sta_inc, false, window, cx);
                                                    })),
                                                )
                                                .child(
                                                    sb_btn(
                                                        "sta-max",
                                                        "99",
                                                        BtnKind::Ghost,
                                                        frozen || stamina == 99,
                                                        true,
                                                    )
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.apply_pack_step(speed, 99, false, window, cx);
                                                    })),
                                                ),
                                        ),
                                )
                                .child(Slider::new(&self.sliders.stamina).disabled(frozen)),
                        ),
                ),
        )
    }

    fn render_basic_stats_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        const STAT_KEYS: [&str; 8] = [
            "stat_0", "stat_1", "stat_2", "stat_3", "stat_4", "stat_5", "stat_6", "stat_7",
        ];

        let render_col = |indices: std::ops::Range<usize>, cx: &mut Context<Self>| {
            div()
                .flex_1()
                .min_w(px(300.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children(indices.map(|i| {
                    let val = pl.stats[i];
                    let key = STAT_KEYS[i];
                    let g = stat_grade(val);
                    let dec_val = val.saturating_sub(1).max(1);
                    let inc_val = (val + 1).min(STAT_UI_MAX);
                    div()
                        .h(px(34.0))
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
                                .w(px(64.0))
                                .flex_none()
                                .font_family(FONT_UI)
                                .text_size(px(12.0))
                                .text_color(c(TEXT_PRIMARY))
                                .child(STAT_NAMES[i]),
                        )
                        .child(grade_badge(g))
                        .child(div().flex_1().child(Slider::new(&self.sliders.stats[i]).disabled(frozen)))
                        .child(
                            sb_btn(
                                ("stat-dec", i),
                                "−",
                                BtnKind::Ghost,
                                frozen || val <= 1,
                                true,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.guard.frozen {
                                    return;
                                }
                                if let Some(c) = this.cur.as_mut() {
                                    c.stats[i] = dec_val;
                                }
                                this.sync_sliders_from_cur(window, cx);
                                let sync_growth = this.should_sync_growth();
                                this.dispatch_write(
                                    key,
                                    STAT_NAMES[i],
                                    format!("{val}"),
                                    format!("{dec_val}"),
                                    PlayerWriteOp::Stat {
                                        idx: i,
                                        val: dec_val,
                                        sync_growth,
                                    },
                                    cx,
                                );
                            })),
                        )
                        .child(
                            div()
                                .w(px(24.0))
                                .flex_none()
                                .text_right()
                                .font_family(FONT_NUM)
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(TEXT_LAMP))
                                .child(format!("{val:2}")),
                        )
                        .child(
                            sb_btn(
                                ("stat-inc", i),
                                "+",
                                BtnKind::Ghost,
                                frozen || val >= STAT_UI_MAX,
                                true,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.guard.frozen {
                                    return;
                                }
                                if let Some(c) = this.cur.as_mut() {
                                    c.stats[i] = inc_val;
                                }
                                this.sync_sliders_from_cur(window, cx);
                                let sync_growth = this.should_sync_growth();
                                this.dispatch_write(
                                    key,
                                    STAT_NAMES[i],
                                    format!("{val}"),
                                    format!("{inc_val}"),
                                    PlayerWriteOp::Stat {
                                        idx: i,
                                        val: inc_val,
                                        sync_growth,
                                    },
                                    cx,
                                );
                            })),
                        )
                }))
        };

        let all_99_btn = div().child(
            sb_btn("btn-stats-all-99", "8 項全設 99", BtnKind::Ghost, frozen, true)
                .tooltip(tip("逐格寫入 8 項基本能力為 99（含經驗值同步）"))
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.guard.frozen {
                        return;
                    }
                    let old_stats = match this.cur.as_mut() {
                        Some(c) => {
                            let old = c.stats;
                            c.stats = [STAT_UI_MAX; 8];
                            old
                        }
                        None => return,
                    };
                    this.sync_sliders_from_cur(window, cx);
                    let sync_growth = this.should_sync_growth();
                    for i in 0..8 {
                        if old_stats[i] != STAT_UI_MAX {
                            this.dispatch_write(
                                STAT_KEYS[i],
                                STAT_NAMES[i],
                                format!("{}", old_stats[i]),
                                format!("{STAT_UI_MAX}"),
                                PlayerWriteOp::Stat {
                                    idx: i,
                                    val: STAT_UI_MAX,
                                    sync_growth,
                                },
                                cx,
                            );
                        }
                    }
                })),
        );

        sb_block("基本能力值（1..99 · 等級門檻 S90/A80/B70/C60/D50/E40/F20）", Some(all_99_btn))
            .child(
                div()
                    .p(px(12.0))
                    .flex()
                    .flex_wrap()
                    .gap(px(12.0))
                    .child(render_col(0..4, cx))
                    .child(render_col(4..8, cx)),
            )
    }

    fn render_growth_block(
        &self,
        gb: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let exp = self.growth_exp.unwrap_or([0; 10]);
        let target = self.growth_draft.target_stat;
        let calc_exp = exp_for_stat(target);
        let back_stat = stat_for_exp(calc_exp);
        let dirty = self.growth_draft.dirty;

        let header_right = div()
            .font_family(FONT_HEX)
            .text_size(px(11.0))
            .text_color(c(TEXT_TERTIARY))
            .child(format!("結構 0x{gb:X} (+0x{GROWTH_FROM_PLAYER:X})"));

        sb_block("★ 成長經驗值（明星模式權威來源）", Some(header_right)).child(
            div()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(11.0))
                        .text_color(c(TEXT_TERTIARY))
                        .child("明星模式能力值由經驗值結算產出；直接灌經驗值走遊戲原生管線，推進日期後維持不回退。"),
                )
                // 10 格經驗值緊湊顯示
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .children(exp.iter().enumerate().map(|(i, &v)| {
                            let cap = if i == EXP_IDX_SPEED {
                                GROWTH_EXP_MAX
                            } else {
                                GROWTH_FIELD_MAX
                            };
                            let full = v >= cap;
                            let val_txt = if i == EXP_IDX_SPEED {
                                if let Some(th) = self.speed_thresholds {
                                    format!("{v} → {}km", speed_for_exp_with_thresholds(&th, v))
                                } else {
                                    format!("{v}")
                                }
                            } else {
                                format!("{v} → {}", stat_for_exp(v))
                            };
                            div()
                                .w(px(172.0))
                                .px(px(8.0))
                                .py(px(5.0))
                                .bg(c(SURFACE_PANEL))
                                .border_1()
                                .border_color(if full {
                                    c(STATE_SYNCED)
                                } else {
                                    c(LINE_HAIR)
                                })
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .text_size(px(11.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child(GROWTH_EXP_NAMES[i]),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_HEX)
                                        .text_size(px(11.0))
                                        .text_color(if full {
                                            c(STATE_SYNCED)
                                        } else {
                                            c(TEXT_PRIMARY)
                                        })
                                        .child(val_txt),
                                )
                        })),
                )
                // 目標值草稿滑桿（未套用前不自動寫入）
                .child(
                    div()
                        .p(px(8.0))
                        .bg(c(SURFACE_PANEL))
                        .border_1()
                        .border_color(if dirty { c(STATE_WARN) } else { c(LINE_HAIR) })
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .font_family(FONT_UI)
                                .text_size(px(12.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(TEXT_PRIMARY))
                                .child("目標能力值"),
                        )
                        .child(
                            div()
                                .w(px(180.0))
                                .child(Slider::new(&self.sliders.growth_target).disabled(frozen)),
                        )
                        .child(
                            div()
                                .ml(px(6.0))
                                .font_family(FONT_NUM)
                                .text_size(px(15.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(TEXT_LAMP))
                                .child(format!("{target}")),
                        )
                        .child(
                            div()
                                .font_family(FONT_HEX)
                                .text_size(px(11.0))
                                .text_color(c(TEXT_SECONDARY))
                                .child(format!("= EXP {calc_exp}（回推 {back_stat}）")),
                        )
                        .when(dirty, |d| {
                            d.child(sb_pill(
                                "▌ 未套用",
                                c(STATE_WARN_TINT),
                                c(STATE_WARN),
                                Some(c(STATE_WARN)),
                            ))
                        })
                        .child(
                            sb_btn(
                                "btn-apply-growth-target",
                                "套用目標",
                                if dirty {
                                    BtnKind::Primary
                                } else {
                                    BtnKind::Default
                                },
                                frozen,
                                true,
                            )
                            .tooltip(tip(
                                "依公式反算並寫入 8 項能力、投手適性與 8 個野手守位經驗值（球速格一律灌滿）",
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.pending_growth_seq = this.dispatch_write(
                                    "growth_target",
                                    "成長目標經驗值",
                                    "—",
                                    format!("目標 {target}"),
                                    PlayerWriteOp::GrowthTarget { target },
                                    cx,
                                );
                            })),
                        ),
                )
                // 4 顆完整對等操作鈕（保留原版 3 步拆分 + 一鍵全灌）
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(
                            sb_btn(
                                "btn-growth-caps",
                                format!(
                                    "① 依原生上限灌滿 10 格（一般 {GROWTH_FIELD_MAX} / 球速 {GROWTH_EXP_MAX}）"
                                ),
                                BtnKind::Default,
                                frozen,
                                false,
                            )
                            .tooltip(tip("僅填滿 10 格經驗值，不更動守備／球種與即時顯示能力"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dispatch_write(
                                    "growth_caps",
                                    "成長經驗值原生上限",
                                    "—",
                                    "72600/223600",
                                    PlayerWriteOp::SetGrowthExpNativeCaps,
                                    cx,
                                );
                            })),
                        )
                        .child(
                            sb_btn(
                                "btn-growth-extra",
                                "② 拉滿守位與既有球種經驗值",
                                BtnKind::Default,
                                frozen,
                                false,
                            )
                            .tooltip(tip(
                                "8 個野手守位灌滿 72600，僅提升既有非零球種經驗值（安全跳過未學會項目）",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dispatch_write(
                                    "growth_extra",
                                    "守位與既有球種經驗值",
                                    "—",
                                    "拉滿",
                                    PlayerWriteOp::RaiseFieldAndBallExp,
                                    cx,
                                );
                            })),
                        )
                        .child(
                            sb_btn(
                                "btn-growth-apply-now",
                                "③ 立即套用滿值結果（99/175/99）",
                                BtnKind::Strong,
                                frozen,
                                false,
                            )
                            .tooltip(tip("立即寫入 8 項能力 99、球速 175、耐力 99、守備 99，免等結算"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dispatch_write(
                                    "growth_result",
                                    "立即套用滿值結果",
                                    "—",
                                    "全99/175",
                                    PlayerWriteOp::ApplyGrowthResultOnly,
                                    cx,
                                );
                            })),
                        )
                        .child(
                            sb_btn(
                                "btn-growth-max-all",
                                "★ 一鍵全灌滿＋立即套用",
                                BtnKind::Primary,
                                frozen,
                                false,
                            )
                            .tooltip(tip("一次執行 ①＋②＋③ 全部步驟"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dispatch_write(
                                    "growth_max_all",
                                    "明星全灌滿＋套用",
                                    "—",
                                    "全滿",
                                    PlayerWriteOp::GrowthMaxAll,
                                    cx,
                                );
                            })),
                        ),
                ),
        )
    }

    fn render_candidate_traits_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let stars = recruit_eval_stars(pl.recruit_eval) as usize;
        let eval_v = pl.recruit_eval;
        let cur_talent = pl.talent;

        sb_block("新生候選特質", None).child(
            div()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            Switch::new("sw-cand-talent-card")
                                .checked(cur_talent)
                                .label("天才選手（純堆積 +0xE3C bit1）")
                                .small()
                                .color(c(ABIL_GOLD))
                                .disabled(frozen)
                                .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                                    let on = *checked;
                                    if let Some(c) = this.cur.as_mut() {
                                        c.talent = on;
                                    }
                                    this.dispatch_write(
                                        "talent",
                                        "天才旗標",
                                        if cur_talent { "開" } else { "關" },
                                        if on { "開" } else { "關" },
                                        PlayerWriteOp::Talent { on },
                                        cx,
                                    );
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(field_sync_lamp(
                            self.write_tracker.field_state(addr, "recruit_eval"),
                        ))
                        .child(
                            div()
                                .w(px(72.0))
                                .font_family(FONT_UI)
                                .text_size(px(12.0))
                                .text_color(c(TEXT_PRIMARY))
                                .child("招募評價"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .child(Slider::new(&self.sliders.recruit_eval).disabled(frozen)),
                        )
                        .child(
                            div()
                                .font_family(FONT_HEX)
                                .text_size(px(12.0))
                                .text_color(c(TEXT_LAMP))
                                .child(format!("{eval_v:3}")),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c(ABIL_GOLD))
                                .child("★".repeat(stars)),
                        ),
                ),
        )
    }

    fn render_koshien_traits_block(
        &self,
        pl: &crate::player::Player,
        addr: usize,
        frozen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cur_grade = pl.grade;
        let cur_mood = pl.mood;
        let cur_pers = pl.personality;
        let cur_talent = pl.talent;
        let cur_acad = pl.academic.clamp(25, 75);
        let acad_rank = academic_rank_name(cur_acad);
        let acad_books = academic_max_books(cur_acad);
        let stars = recruit_eval_stars(pl.recruit_eval) as usize;
        let pers_open = self.inline_picker == Some(InlinePicker::Personality);

        sb_block("栄冠個人特質", None).child(
            div()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                // 第一排：年級、情緒、天才
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(14.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("年級"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .border_1()
                                        .border_color(c(LINE_RULE))
                                        .rounded(px(R_CTL))
                                        .overflow_hidden()
                                        .children([1u8, 2, 3].into_iter().map(|g| {
                                            sb_seg_btn(
                                                ("k-grade", g as usize),
                                                format!("{g}年"),
                                                cur_grade == g,
                                                frozen,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if this.guard.frozen {
                                                    return;
                                                }
                                                if let Some(c) = this.cur.as_mut() {
                                                    c.grade = g;
                                                }
                                                this.dispatch_write(
                                                    "grade",
                                                    "年級",
                                                    format!("{cur_grade}"),
                                                    format!("{g}"),
                                                    PlayerWriteOp::Grade { grade: g },
                                                    cx,
                                                );
                                            }))
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("情緒"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .border_1()
                                        .border_color(c(LINE_RULE))
                                        .rounded(px(R_CTL))
                                        .overflow_hidden()
                                        .children(MOOD_NAMES.iter().enumerate().map(|(v, &nm)| {
                                            sb_seg_btn(
                                                ("k-mood", v),
                                                nm,
                                                cur_mood as usize == v,
                                                frozen,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if this.guard.frozen {
                                                    return;
                                                }
                                                let nv = v as u8;
                                                if let Some(c) = this.cur.as_mut() {
                                                    c.mood = nv;
                                                }
                                                this.dispatch_write(
                                                    "mood",
                                                    "情緒",
                                                    MOOD_NAMES
                                                        .get(cur_mood as usize)
                                                        .copied()
                                                        .unwrap_or("?"),
                                                    nm,
                                                    PlayerWriteOp::Mood { val: nv },
                                                    cx,
                                                );
                                            }))
                                        })),
                                ),
                        )
                        .child(
                            Switch::new("sw-k-talent")
                                .checked(cur_talent)
                                .label("★ 天才")
                                .small()
                                .color(c(ABIL_GOLD))
                                .disabled(frozen)
                                .tooltip("切換選手「天才」旗標（純堆積 +0xE3C bit1）")
                                .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                                    let on = *checked;
                                    if let Some(c) = this.cur.as_mut() {
                                        c.talent = on;
                                    }
                                    this.dispatch_write(
                                        "talent",
                                        "天才旗標",
                                        if cur_talent { "開" } else { "關" },
                                        if on { "開" } else { "關" },
                                        PlayerWriteOp::Talent { on },
                                        cx,
                                    );
                                })),
                        ),
                )
                // 第二排：性格選擇器
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .w(px(64.0))
                                        .font_family(FONT_UI)
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("性格"),
                                )
                                .child(
                                    sb_btn(
                                        "btn-pers-toggle",
                                        format!(
                                            "{}  {}",
                                            PERSONALITY_NAMES
                                                .get(cur_pers as usize)
                                                .copied()
                                                .unwrap_or("未知"),
                                            if pers_open { "▲" } else { "▼" }
                                        ),
                                        BtnKind::Default,
                                        frozen,
                                        true,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.inline_picker =
                                            if this.inline_picker == Some(InlinePicker::Personality) {
                                                None
                                            } else {
                                                Some(InlinePicker::Personality)
                                            };
                                        cx.notify();
                                    })),
                                ),
                        )
                        .when(pers_open, |d| {
                            d.child(
                                div()
                                    .pl(px(72.0))
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(4.0))
                                    .children(PERSONALITY_NAMES.iter().enumerate().map(
                                        |(v, &nm)| {
                                            sb_filter_chip(
                                                ("pers-opt", v),
                                                nm,
                                                cur_pers as usize == v,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.inline_picker = None;
                                                let nv = v as u8;
                                                if let Some(c) = this.cur.as_mut() {
                                                    c.personality = nv;
                                                }
                                                this.dispatch_write(
                                                    "personality",
                                                    "性格",
                                                    PERSONALITY_NAMES
                                                        .get(cur_pers as usize)
                                                        .copied()
                                                        .unwrap_or("?"),
                                                    nm,
                                                    PlayerWriteOp::Personality { val: nv },
                                                    cx,
                                                );
                                            }))
                                        },
                                    )),
                            )
                        }),
                )
                // 第三排：信賴度 (0..200) 與 體力 (0..500)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(280.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(field_sync_lamp(
                                    self.write_tracker.field_state(addr, "trust"),
                                ))
                                .child(
                                    div()
                                        .w(px(56.0))
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("信賴度"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Slider::new(&self.sliders.trust).disabled(frozen)),
                                )
                                .child(
                                    div()
                                        .w(px(64.0))
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .text_right()
                                        .font_family(FONT_HEX)
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_LAMP))
                                        .child(format!("{}/200", pl.trust.min(200))),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(280.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(field_sync_lamp(
                                    self.write_tracker.field_state(addr, "energy"),
                                ))
                                .child(
                                    div()
                                        .w(px(56.0))
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("體力"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Slider::new(&self.sliders.energy).disabled(frozen)),
                                )
                                .child(
                                    div()
                                        .w(px(64.0))
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .text_right()
                                        .font_family(FONT_HEX)
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_LAMP))
                                        .child(format!("{}/500", pl.energy.min(500))),
                                ),
                        ),
                )
                // 第四排：學力 (25..75 -> E..A, 書本上限 1..5)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(field_sync_lamp(
                            self.write_tracker.field_state(addr, "academic"),
                        ))
                        .child(
                            div()
                                .w(px(56.0))
                                .text_size(px(12.0))
                                .text_color(c(TEXT_SECONDARY))
                                .child("學力"),
                        )
                        .child(grade_badge(acad_rank))
                        .child(
                            div()
                                .w(px(180.0))
                                .child(Slider::new(&self.sliders.academic).disabled(frozen)),
                        )
                        .child(
                            div()
                                .font_family(FONT_HEX)
                                .text_size(px(12.0))
                                .text_color(c(TEXT_LAMP))
                                .child(format!("{cur_acad}（書上限 {acad_books} 本）")),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(3.0))
                                .children(ACADEMIC_RANKS.iter().enumerate().map(|(r, &rn)| {
                                    let target_v = academic_for_rank(r as u8);
                                    sb_filter_chip(
                                        ("acad-r", r),
                                        rn,
                                        acad_rank == rn,
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if this.guard.frozen {
                                            return;
                                        }
                                        if let Some(c) = this.cur.as_mut() {
                                            c.academic = target_v;
                                        }
                                        this.sync_sliders_from_cur(window, cx);
                                        this.dispatch_write(
                                            "academic",
                                            "學力",
                                            format!("{cur_acad}"),
                                            format!("{target_v} ({rn})"),
                                            PlayerWriteOp::Academic { val: target_v },
                                            cx,
                                        );
                                    }))
                                })),
                        ),
                )
                // 第五排：招募評價 (0..511 + 5★)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(field_sync_lamp(
                            self.write_tracker.field_state(addr, "recruit_eval"),
                        ))
                        .child(
                            div()
                                .w(px(56.0))
                                .text_size(px(12.0))
                                .text_color(c(TEXT_SECONDARY))
                                .child("招募評價"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .max_w(px(260.0))
                                .child(Slider::new(&self.sliders.recruit_eval).disabled(frozen)),
                        )
                        .child(
                            div()
                                .font_family(FONT_HEX)
                                .text_size(px(12.0))
                                .text_color(c(TEXT_LAMP))
                                .child(format!("{}/511", pl.recruit_eval.min(511))),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c(ABIL_GOLD))
                                .child("★".repeat(stars)),
                        ),
                )
                // 第六排：球棒 / 書籍已用次數 + 歸零
                .child(
                    div()
                        .pt(px(4.0))
                        .border_t_1()
                        .border_color(c(LINE_HAIR))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .w(px(210.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("球棒已用"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Slider::new(&self.sliders.item).disabled(frozen)),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_HEX)
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_PRIMARY))
                                        .child(format!("{}/1", pl.item)),
                                ),
                        )
                        .child(
                            div()
                                .w(px(220.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("書籍已用"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Slider::new(&self.sliders.book).disabled(frozen)),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_HEX)
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_PRIMARY))
                                        .child(format!("{}/{acad_books}", pl.book)),
                                ),
                        )
                        .child(
                            sb_btn(
                                "btn-reset-item-book",
                                "道具／書籍已用次數歸零",
                                BtnKind::Default,
                                frozen || (pl.item == 0 && pl.book == 0),
                                true,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.guard.frozen {
                                    return;
                                }
                                let (oi, ob) = match this.cur.as_mut() {
                                    Some(c) => {
                                        let r = (c.item, c.book);
                                        c.item = 0;
                                        c.book = 0;
                                        r
                                    }
                                    None => return,
                                };
                                this.sync_sliders_from_cur(window, cx);
                                this.dispatch_write(
                                    "item_book",
                                    "球棒/書籍次數歸零",
                                    format!("{oi}/{ob}"),
                                    "0/0",
                                    PlayerWriteOp::ItemBook { item: 0, book: 0 },
                                    cx,
                                );
                            })),
                        ),
                ),
        )
    }
}

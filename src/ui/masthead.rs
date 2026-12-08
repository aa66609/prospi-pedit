//! 92px 選手標頭與 L1 姓名不符凍結警示條（所有鎖定指示皆柔和恆亮，零頻閃）。

use crate::koshien::RecruitStatus;
use crate::engine::PlayerWriteOp;
use crate::ui::app::{AppMode, PeditApp};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui_state::format_addr_hex;
use gpui_kit::{
    component::{switch::Switch, Disableable as _, Sizable as _},
    div, prelude::FluentBuilder as _, px, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
};

impl PeditApp {
    pub(crate) fn render_masthead(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ref pl) = self.cur else {
            return div().into_any_element();
        };

        let addr = pl.addr;
        let name = pl.name.clone();
        let ov = pl.overall();
        let is_cand = self.is_candidate_mode();
        let is_star = self.growth_owners.contains(&addr) || self.growth_base.is_some();
        let sibs = self.siblings_of_current();
        let sib_pos = sibs
            .iter()
            .position(|&i| Some(i) == self.selected_roster_idx)
            .unwrap_or(0);

        let pending = self.write_tracker.pending_count();
        let locked_here = self.lock_cfg.lock_player
            && self
                .locked_target
                .as_ref()
                .is_some_and(|(a, _)| *a == addr);
        let locked_other = if self.lock_cfg.lock_player {
            self.locked_target
                .as_ref()
                .filter(|(a, _)| *a != addr)
                .cloned()
        } else {
            None
        };

        let subtitle = if is_cand {
            let cand_info = self
                .selected_cand_idx
                .and_then(|ci| self.recruit_candidates.get(ci))
                .map(|c| format!("候選 #{:02} · {}", c.index, c.status.label()))
                .unwrap_or_else(|| "新生候選".to_string());
            format!("{cand_info} · 總評 {ov}")
        } else if self.mode == AppMode::Koshien {
            let ridx = self
                .selected_roster_idx
                .map(|i| format!("Roster #{i:02} · "))
                .unwrap_or_default();
            format!("{ridx}{}年級 · 總評 {ov}", pl.grade)
        } else {
            let team_name = self
                .teams
                .get(&pl.team)
                .cloned()
                .unwrap_or_else(|| format!("隊伍 {}", pl.team));
            format!("{team_name} · 總評 {ov}")
        };

        let cand_status_pill = if is_cand {
            self.selected_cand_idx
                .and_then(|ci| self.recruit_candidates.get(ci))
                .map(|cand| {
                    let (bg, fg, bd) = match cand.status {
                        RecruitStatus::Recruited => {
                            (c(STATE_SYNCED_TINT), c(STATE_SYNCED), Some(c(STATE_SYNCED)))
                        }
                        RecruitStatus::Scouted(_) => {
                            (c(STATE_LOCK_TINT), c(STATE_LOCK), Some(c(STATE_LOCK)))
                        }
                        RecruitStatus::Unscouted => {
                            (c(SURFACE_RAISED), c(TEXT_SECONDARY), Some(c(LINE_RULE)))
                        }
                    };
                    sb_pill(cand.status.label(), bg, fg, bd)
                })
        } else {
            None
        };

        let name_for_reload = name.clone();
        div()
            .w_full()
            .flex()
            .flex_col()
            .flex_none()
            .bg(c(SURFACE_PANEL))
            .border_b_1()
            .border_color(c(LINE_RULE))
            // 92px 選手標頭主區
            .child(
                div()
                    .h(px(H_MASTHEAD))
                    .w_full()
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    // 左側：56×64 守備番號大徽章 ＋ 姓名與副標
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.0))
                            .min_w_0()
                            .child(pos_big_badge(pl.pos))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .font_family(FONT_JP)
                                                    .text_size(px(22.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(c(TEXT_LAMP))
                                                    .truncate()
                                                    .child(name.clone()),
                                            )
                                            .when(is_star, |d| {
                                                d.child(sb_pill(
                                                    "★ 主角",
                                                    c(ABIL_GOLD_TINT),
                                                    c(ABIL_GOLD),
                                                    Some(c(ABIL_GOLD_DIM)),
                                                ))
                                            })
                                            .when(is_cand, |d| {
                                                d.child(sb_pill(
                                                    "新生候選",
                                                    c(ABIL_BLUE_TINT),
                                                    c(ABIL_BLUE),
                                                    Some(c(ABIL_BLUE_DIM)),
                                                ))
                                            })
                                            .when_some(cand_status_pill, |d, pill| d.child(pill))
                                            .when(pl.talent && self.mode == AppMode::Koshien, |d| {
                                                d.child(sb_pill(
                                                    "★ 天才",
                                                    c(ABIL_GOLD_TINT),
                                                    c(ABIL_GOLD),
                                                    Some(c(ABIL_GOLD_DIM)),
                                                ))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .font_family(FONT_UI)
                                                    .text_size(px(12.0))
                                                    .text_color(c(TEXT_SECONDARY))
                                                    .child(subtitle),
                                            )
                                            .child(
                                                div()
                                                    .id("copy-player-addr")
                                                    .px(px(6.0))
                                                    .py(px(1.0))
                                                    .rounded(px(R_CTL))
                                                    .bg(c(SURFACE_BASE))
                                                    .border_1()
                                                    .border_color(c(LINE_HAIR))
                                                    .font_family(FONT_HEX)
                                                    .text_size(px(11.0))
                                                    .text_color(c(TEXT_TERTIARY))
                                                    .cursor_pointer()
                                                    .hover(|s| {
                                                        s.border_color(c(LINE_STRONG))
                                                            .text_color(c(TEXT_PRIMARY))
                                                    })
                                                    .tooltip(tip("點擊複製 Player Object 記憶體位址"))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.copy_addr(addr, cx);
                                                    }))
                                                    .child(format_addr_hex(addr)),
                                            )
                                            // 同步狀態小膠囊
                                            .child(if pending > 0 {
                                                sb_pill(
                                                    format!("寫入中 ({pending})"),
                                                    c(SURFACE_RAISED),
                                                    c(STATE_PENDING),
                                                    Some(c(LINE_STRONG)),
                                                )
                                            } else if self.guard.frozen {
                                                sb_pill(
                                                    "已凍結",
                                                    c(STATE_DANGER_TINT),
                                                    c(STATE_DANGER),
                                                    Some(c(STATE_DANGER)),
                                                )
                                            } else {
                                                sb_pill(
                                                    "已同步",
                                                    c(STATE_SYNCED_TINT),
                                                    c(STATE_SYNCED),
                                                    None,
                                                )
                                            }),
                                    ),
                            ),
                    )
                    // 右側：副本切換、重新讀取、候選天才開關、柔和恆亮鎖定開關
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(6.0))
                            .flex_none()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    // 候選人模式：標題列直接提供顯眼「天才」開關 (+0xE3C bit1)
                                    .when(is_cand, |d| {
                                        let cur_talent = pl.talent;
                                        d.child(
                                            Switch::new("sw-cand-talent")
                                                .checked(cur_talent)
                                                .label("天才")
                                                .small()
                                                .color(c(ABIL_GOLD))
                                                .disabled(self.guard.frozen)
                                                .tooltip(
                                                    "切換新生候選「天才」旗標（純堆積 +0xE3C bit1，無程式碼 patch）",
                                                )
                                                .on_change(cx.listener(
                                                    move |this, checked: &bool, _, cx| {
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
                                                    },
                                                )),
                                        )
                                    })
                                    // 同隊同名副本切換器
                                    .when(sibs.len() > 1, |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(2.0))
                                                .child(
                                                    sb_btn(
                                                        "btn-prev-copy",
                                                        "◀",
                                                        BtnKind::Default,
                                                        false,
                                                        true,
                                                    )
                                                    .tooltip(tip("前一份副本（Alt+Left）"))
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.step_copy(-1, window, cx);
                                                    })),
                                                )
                                                .child(
                                                    div()
                                                        .px(px(6.0))
                                                        .font_family(FONT_HEX)
                                                        .text_size(px(11.0))
                                                        .text_color(c(STATE_WARN))
                                                        .child(format!(
                                                            "副本 {}/{}",
                                                            sib_pos + 1,
                                                            sibs.len()
                                                        )),
                                                )
                                                .child(
                                                    sb_btn(
                                                        "btn-next-copy",
                                                        "▶",
                                                        BtnKind::Default,
                                                        false,
                                                        true,
                                                    )
                                                    .tooltip(tip("後一份副本（Alt+Right）"))
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.step_copy(1, window, cx);
                                                    })),
                                                ),
                                        )
                                    })
                                    .child(
                                        sb_btn(
                                            "btn-reload-player",
                                            "重新讀取",
                                            BtnKind::Default,
                                            !self.status.attached,
                                            true,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.bridge
                                                .reload_player(addr, name_for_reload.clone());
                                            cx.notify();
                                        })),
                                    ),
                            )
                            // 第二排：柔和恆亮鎖定開關（非候選人模式）
                            .when(!is_cand, |d| {
                                let name_for_lock = name.clone();
                                let ticks = self.lock_ticks;
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .when(locked_here, |d| {
                                            d.child(
                                                div()
                                                    .id("lock-steady-pill")
                                                    .h(px(20.0))
                                                    .px(px(7.0))
                                                    .rounded(px(R_PILL))
                                                    .bg(if self.lock_stale {
                                                        c(STATE_DANGER_TINT)
                                                    } else {
                                                        c(STATE_LOCK_TINT)
                                                    })
                                                    .border_1()
                                                    .border_color(if self.lock_stale {
                                                        c(STATE_DANGER)
                                                    } else {
                                                        c(STATE_LOCK)
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(5.0))
                                                    .tooltip(tip(if self.lock_stale {
                                                        "鎖定位址已失效（讀過存檔或重開遊戲），請重新整理後再開啟鎖定"
                                                            .to_string()
                                                    } else {
                                                        format!(
                                                            "背景每 0.3 秒自動重寫此選手能力（累計執行 {ticks} 輪）"
                                                        )
                                                    }))
                                                    .child(status_lamp(
                                                        if self.lock_stale {
                                                            LampKind::Failed
                                                        } else {
                                                            LampKind::LockSteady
                                                        },
                                                        false,
                                                    ))
                                                    .child(
                                                        div()
                                                            .font_family(FONT_UI)
                                                            .text_size(px(11.0))
                                                            .text_color(if self.lock_stale {
                                                                c(STATE_DANGER)
                                                            } else {
                                                                c(STATE_LOCK)
                                                            })
                                                            .child(if self.lock_stale {
                                                                "鎖定已失效"
                                                            } else {
                                                                "鎖定中（0.3s）"
                                                            }),
                                                    ),
                                            )
                                        })
                                        .when_some(locked_other, |d, (other_addr, other_name)| {
                                            d.child(
                                                div()
                                                    .id("jump-locked-other")
                                                    .px(px(6.0))
                                                    .py(px(2.0))
                                                    .rounded(px(R_CTL))
                                                    .bg(c(STATE_WARN_TINT))
                                                    .border_1()
                                                    .border_color(c(STATE_WARN))
                                                    .font_family(FONT_UI)
                                                    .text_size(px(11.0))
                                                    .text_color(c(STATE_WARN))
                                                    .cursor_pointer()
                                                    .tooltip(tip("點擊跳回目前鎖定中的選手"))
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            if let Some(idx) = this
                                                                .players
                                                                .iter()
                                                                .position(|p| p.addr == other_addr)
                                                            {
                                                                this.select_roster_player(
                                                                    idx, window, cx,
                                                                );
                                                            }
                                                        },
                                                    ))
                                                    .child(format!("已鎖定：{other_name}")),
                                            )
                                        })
                                        .child(
                                            Switch::new("sw-lock-player")
                                                .checked(locked_here)
                                                .label("鎖定此選手")
                                                .small()
                                                .color(c(STATE_LOCK))
                                                .disabled(
                                                    !locked_here
                                                        && (self.guard.frozen
                                                            || !self.status.attached),
                                                )
                                                .tooltip(
                                                    "每 0.3 秒背景重寫目前選手能力值（對抗明星模式結算回寫）；鎖定後若繼續編輯此選手會自動同步快照。",
                                                )
                                                .on_change(cx.listener(
                                                    move |this, checked: &bool, _, cx| {
                                                        if *checked {
                                                            this.lock_cfg.lock_player = true;
                                                            this.bridge.lock_player_live(
                                                                addr,
                                                                name_for_lock.clone(),
                                                            );
                                                            this.bridge.set_lock_config(
                                                                this.lock_cfg.clone(),
                                                            );
                                                        } else {
                                                            this.lock_cfg.lock_player = false;
                                                            this.bridge.clear_lock_target();
                                                            this.bridge.set_lock_config(
                                                                this.lock_cfg.clone(),
                                                            );
                                                        }
                                                        cx.notify();
                                                    },
                                                )),
                                        )
                                        .when(locked_here, |d| {
                                            d.child(
                                                Switch::new("sw-lock-balls")
                                                    .checked(self.lock_cfg.lock_balls)
                                                    .label("連球種")
                                                    .small()
                                                    .color(c(STATE_LOCK))
                                                    .tooltip(
                                                        "預設不鎖球種，避免覆蓋在遊戲內新學會的球種",
                                                    )
                                                    .on_change(cx.listener(
                                                        |this, checked: &bool, _, cx| {
                                                            this.lock_cfg.lock_balls = *checked;
                                                            this.bridge.set_lock_config(
                                                                this.lock_cfg.clone(),
                                                            );
                                                            cx.notify();
                                                        },
                                                    )),
                                            )
                                        }),
                                )
                            }),
                    ),
            )
            // L1 34px 紅色凍結橫幅（姓名核對不符／物件搬家時出現）
            .when(self.guard.frozen, |d| {
                let reason = self
                    .guard
                    .freeze_reason
                    .clone()
                    .unwrap_or_else(|| "偵測到選手位址已失效，已凍結所有寫入防誤寫".to_string());
                d.child(
                    div()
                        .h(px(H_BANNER))
                        .w_full()
                        .px(px(14.0))
                        .bg(c(STATE_DANGER_TINT))
                        .border_t_1()
                        .border_color(c(STATE_DANGER))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .child(status_lamp(LampKind::Failed, true))
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(c(STATE_DANGER))
                                        .truncate()
                                        .child(format!("寫入已凍結：{reason}")),
                                ),
                        )
                        .child(
                            sb_btn(
                                "btn-unfreeze-reload",
                                "重新整理名單",
                                BtnKind::ArmedDanger,
                                false,
                                true,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reload_list(true, cx);
                            })),
                        ),
                )
            })
            .into_any_element()
    }
}

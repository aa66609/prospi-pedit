//! 左側名冊面板：假名正規化搜尋、栄冠 3 檢視（已排序／原始／新生招募）、篩選晶片與虛擬化名冊。

use crate::koshien::{recruit_region_label, RecruitStatus, RECRUIT_REGION_N};
use crate::ui::app::{AppMode, InlinePicker, KoshienView, PeditApp, RosterRowItem};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use gpui_kit::{
    base::v_virtual_list,
    component::{
        input::Input,
        scroll::ScrollableElement as _,
        switch::Switch,
        Disableable as _, Sizable as _,
    },
    div, prelude::FluentBuilder as _, px, size, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
};
use std::rc::Rc;

impl PeditApp {
    pub(crate) fn render_roster(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_koshien = self.mode == AppMode::Koshien;
        let is_recruit = is_koshien && self.koshien_view == KoshienView::Recruit;
        let is_raw = is_koshien && self.koshien_view == KoshienView::Raw;

        let item_sizes: Rc<Vec<gpui_kit::Size<gpui_kit::Pixels>>> = Rc::new(
            self.roster_rows_cache
                .iter()
                .map(|row| {
                    let h = match row {
                        RosterRowItem::SectionHeader { .. } | RosterRowItem::TeamHeader { .. } => {
                            H_ROSTER_GROUP
                        }
                        RosterRowItem::TeamRenameRow { .. } => 34.0,
                        RosterRowItem::PlayerRow { .. } | RosterRowItem::CandidateRow { .. } => {
                            H_ROSTER_ROW
                        }
                    };
                    size(px(W_ROSTER_DEFAULT), px(h))
                })
                .collect(),
        );

        let total_shown = self
            .roster_rows_cache
            .iter()
            .filter(|r| {
                matches!(
                    r,
                    RosterRowItem::PlayerRow { .. } | RosterRowItem::CandidateRow { .. }
                )
            })
            .count();
        let matched_in_teams: usize = self
            .roster_rows_cache
            .iter()
            .filter_map(|r| match r {
                RosterRowItem::TeamHeader { count, .. } => Some(*count),
                _ => None,
            })
            .sum();

        div()
            .size_full()
            .bg(c(SURFACE_BASE))
            .border_r_1()
            .border_color(c(LINE_RULE))
            .flex()
            .flex_col()
            .overflow_hidden()
            // 1. 栄冠 3 檢視切換
            .when(is_koshien, |d| {
                d.child(
                    div()
                        .px(px(8.0))
                        .pt(px(8.0))
                        .pb(px(6.0))
                        .border_b_1()
                        .border_color(c(LINE_HAIR))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .border_1()
                                .border_color(c(LINE_RULE))
                                .rounded(px(R_CTL))
                                .overflow_hidden()
                                .child(
                                    sb_seg_btn(
                                        "view-sorted",
                                        "已排序",
                                        self.koshien_view == KoshienView::Sorted,
                                        false,
                                    )
                                    .flex_1()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.switch_koshien_view(KoshienView::Sorted, cx);
                                    })),
                                )
                                .child(
                                    sb_seg_btn(
                                        "view-raw",
                                        "原始名單",
                                        self.koshien_view == KoshienView::Raw,
                                        false,
                                    )
                                    .flex_1()
                                    .tooltip(tip("完全依遊戲 roster array index #00..N-1 順序顯示"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.switch_koshien_view(KoshienView::Raw, cx);
                                    })),
                                )
                                .child(
                                    sb_seg_btn(
                                        "view-recruit",
                                        "新生招募",
                                        self.koshien_view == KoshienView::Recruit,
                                        false,
                                    )
                                    .flex_1()
                                    .tooltip(tip(
                                        "49 地區 × 10 位新生候選，支援編輯能力／天才旗標與招募機率 100%",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.switch_koshien_view(KoshienView::Recruit, cx);
                                    })),
                                ),
                        ),
                )
            })
            // 2. 新生招募控制盒（純資料表招募機率 100% + 49 區選擇器，無任何 .xdata patch 控制項）
            .when(is_recruit, |d| d.child(self.render_recruit_box(cx)))
            // 3. 搜尋列與篩選晶片
            .child(
                div()
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(c(LINE_HAIR))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(Input::new(&self.search_input).small().cleanable(true))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                sb_filter_chip("chip-pitcher", "投手", self.only_pitchers)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.only_pitchers = !this.only_pitchers;
                                        this.rebuild_roster_rows(cx);
                                        cx.notify();
                                    })),
                            )
                            .when(!is_raw && !is_recruit, |d| {
                                d.child(
                                    sb_filter_chip("chip-merge", "合併副本", self.merge_dups)
                                        .tooltip(tip(
                                            "同隊同名優先保留帶 ★ 成長結構者，否則取位址最小者",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.merge_dups = !this.merge_dups;
                                            this.rebuild_roster_rows(cx);
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(is_koshien && !is_recruit, |d| {
                                d.child(
                                    sb_filter_chip(
                                        "chip-g-all",
                                        "全",
                                        self.grade_filter.is_none(),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.grade_filter = None;
                                        this.rebuild_roster_rows(cx);
                                        cx.notify();
                                    })),
                                )
                                .children([1u8, 2, 3].into_iter().map(|g| {
                                    sb_filter_chip(
                                        ("chip-g", g as usize),
                                        format!("{g}年"),
                                        self.grade_filter == Some(g),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.grade_filter =
                                            if this.grade_filter == Some(g) { None } else { Some(g) };
                                        this.rebuild_roster_rows(cx);
                                        cx.notify();
                                    }))
                                }))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .font_family(FONT_UI)
                            .text_size(px(11.0))
                            .text_color(c(TEXT_TERTIARY))
                            .child(if is_recruit {
                                format!("候選 {total_shown} 人")
                            } else if is_raw {
                                format!("Roster 原始順序 · {total_shown} / {} 人", self.players.len())
                            } else if matched_in_teams > 0 && matched_in_teams != total_shown {
                                format!(
                                    "符合 {matched_in_teams} / {} 人（已展開 {total_shown}）",
                                    self.players.len()
                                )
                            } else {
                                format!("顯示 {total_shown} / {} 人", self.players.len())
                            })
                            .child(
                                div()
                                    .font_family(FONT_HEX)
                                    .text_size(px(11.0))
                                    .text_color(c(TEXT_TERTIARY))
                                    .child("總評"),
                            ),
                    ),
            )
            // 4. 虛擬化名冊列表
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .relative()
                    .when(self.roster_rows_cache.is_empty(), |d| {
                        d.flex().items_center().justify_center().p(px(16.0)).child(
                            div()
                                .w_full()
                                .text_center()
                                .font_family(FONT_UI)
                                .text_size(px(12.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child(if !self.status.attached {
                                    "尚未附加遊戲"
                                } else if is_recruit {
                                    "目前沒有可檢視的新生候選（請確認已進入栄冠並進入招募期）"
                                } else if self.scan.is_busy() {
                                    "背景掃描進行中…"
                                } else if self.players.is_empty() {
                                    "尚未讀到名單（確認已進入對應模式）"
                                } else {
                                    "沒有符合篩選條件的選手"
                                }),
                        )
                    })
                    .when(!self.roster_rows_cache.is_empty(), |d| {
                        d.child(
                            v_virtual_list(
                                cx.entity(),
                                "roster-vlist",
                                item_sizes,
                                |this, range, _window, cx| {
                                    range
                                        .filter_map(|ix| {
                                            this.roster_rows_cache
                                                .get(ix)
                                                .cloned()
                                                .map(|row| this.render_roster_item(ix, row, cx))
                                        })
                                        .collect()
                                },
                            )
                            .track_scroll(&self.roster_scroll)
                            .size_full(),
                        )
                        .vertical_scrollbar(&self.roster_scroll)
                    }),
            )
    }

    fn render_recruit_box(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let explored_count = self.recruit_regions.iter().filter(|r| r.explored).count();
        let active_label = self
            .recruit_region
            .map(recruit_region_label)
            .unwrap_or_else(|| "尚未選擇地區".to_string());
        let region_open = self.inline_picker == Some(InlinePicker::RecruitRegion);
        let can_patch = self.status.attached && self.mode_snap.koshien_active;

        div()
            .p(px(8.0))
            .bg(c(SURFACE_PANEL))
            .border_b_1()
            .border_color(c(LINE_RULE))
            .flex()
            .flex_col()
            .gap(px(8.0))
            // 招募機率 100%（純 .debug 資料表）
            .child(
                div()
                    .p(px(8.0))
                    .bg(c(SURFACE_BASE))
                    .border_1()
                    .border_color(if self.recruit_rate_100 {
                        c(STATE_LOCK)
                    } else {
                        c(LINE_RULE)
                    })
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                Switch::new("sw-recruit-100")
                                    .checked(self.recruit_rate_100)
                                    .label("招募機率 100%")
                                    .small()
                                    .color(c(STATE_LOCK))
                                    .disabled(!can_patch && !self.recruit_rate_100)
                                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                        this.bridge.set_recruit_rate_100(*checked);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                sb_btn(
                                    "btn-recruit-restore",
                                    "恢復原始",
                                    BtnKind::Ghost,
                                    !self.recruit_rate_100,
                                    true,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.bridge.reset_recruit_rate_patch();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(11.0))
                            .text_color(c(TEXT_TERTIARY))
                            .child("球探招募必中（tier 1–5）· 關閉修改器自動恢復"),
                    ),
            )
            // 地區選擇器
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(11.0))
                            .text_color(c(TEXT_SECONDARY))
                            .child(format!(
                                "已探索 {explored_count} / {RECRUIT_REGION_N} 區 · 只顯示已生成候選名單的地區"
                            )),
                    )
                    .child(
                        div()
                            .id("btn-recruit-region-select")
                            .h(px(26.0))
                            .px(px(8.0))
                            .bg(c(SURFACE_RAISED))
                            .border_1()
                            .border_color(if region_open {
                                c(TEXT_LAMP)
                            } else {
                                c(LINE_STRONG)
                            })
                            .rounded(px(R_CTL))
                            .flex()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .hover(|s| s.bg(c(SURFACE_HOVER)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inline_picker =
                                    if this.inline_picker == Some(InlinePicker::RecruitRegion) {
                                        None
                                    } else {
                                        Some(InlinePicker::RecruitRegion)
                                    };
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .font_family(FONT_JP)
                                    .text_size(px(12.0))
                                    .text_color(c(TEXT_PRIMARY))
                                    .child(active_label),
                            )
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .text_size(px(11.0))
                                    .text_color(c(TEXT_SECONDARY))
                                    .child(if region_open { "▲" } else { "▼" }),
                            ),
                    )
                    .when(region_open, |d| {
                        d.child(
                            div()
                                .id("recruit-region-list")
                                .max_h(px(180.0))
                                .bg(c(SURFACE_VOID))
                                .border_1()
                                .border_color(c(LINE_STRONG))
                                .overflow_y_scrollbar()
                                .flex()
                                .flex_col()
                                .when(self.recruit_regions.is_empty(), |d| {
                                    d.p(px(8.0)).child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(c(TEXT_TERTIARY))
                                            .child("尚無已生成候選名單的地區"),
                                    )
                                })
                                .children(self.recruit_regions.iter().map(|info| {
                                    let reg = info.region;
                                    let selected = self.recruit_region == Some(reg);
                                    let lbl = recruit_region_label(reg);
                                    div()
                                        .id(("reg-opt", reg))
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .bg(if selected {
                                            c(SURFACE_SELECTED)
                                        } else {
                                            c(SURFACE_VOID)
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(c(SURFACE_HOVER)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.recruit_region = Some(reg);
                                            this.inline_picker = None;
                                            this.guard.on_context_changed();
                                            this.selected_cand_idx = None;
                                            this.selected_addr = None;
                                            this.cur = None;
                                            this.recruit_candidates.clear();
                                            this.rebuild_roster_rows(cx);
                                            this.bridge.load_recruit_candidates(reg);
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(5.0))
                                                .child(status_lamp(
                                                    if info.explored {
                                                        LampKind::Synced
                                                    } else {
                                                        LampKind::Off
                                                    },
                                                    false,
                                                ))
                                                .child(
                                                    div()
                                                        .font_family(FONT_JP)
                                                        .text_size(px(12.0))
                                                        .text_color(if selected {
                                                            c(TEXT_LAMP)
                                                        } else {
                                                            c(TEXT_PRIMARY)
                                                        })
                                                        .child(lbl),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_HEX)
                                                .text_size(px(11.0))
                                                .text_color(c(TEXT_TERTIARY))
                                                .child(format!("{}人", info.candidate_count)),
                                        )
                                })),
                        )
                    }),
            )
    }

    fn render_roster_item(
        &self,
        ix: usize,
        row: RosterRowItem,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        match row {
            RosterRowItem::SectionHeader { title, count } => div()
                .id(("sec-hdr", ix))
                .h(px(H_ROSTER_GROUP))
                .w_full()
                .px(px(10.0))
                .bg(c(SURFACE_PANEL))
                .border_b_1()
                .border_color(c(LINE_HAIR))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(TEXT_SECONDARY))
                        .child(title),
                )
                .child(
                    div()
                        .font_family(FONT_HEX)
                        .text_size(px(11.0))
                        .text_color(c(TEXT_TERTIARY))
                        .child(format!("{count}")),
                )
                .into_any_element(),

            RosterRowItem::TeamHeader {
                tid,
                title,
                count,
                expanded,
                hint_player: _,
            } => div()
                .id(("team-hdr", tid as usize))
                .h(px(H_ROSTER_GROUP))
                .w_full()
                .px(px(8.0))
                .bg(c(SURFACE_PANEL))
                .border_b_1()
                .border_color(c(LINE_HAIR))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .cursor_pointer()
                .hover(|s| s.bg(c(SURFACE_HOVER)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.collapsed_teams.remove(&tid) {
                        this.collapsed_teams.insert(tid);
                    }
                    this.rebuild_roster_rows(cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .font_family(FONT_UI)
                                .text_size(px(10.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child(if expanded { "▼" } else { "▶" }),
                        )
                        .child(
                            div()
                                .font_family(FONT_JP)
                                .text_size(px(12.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(TEXT_PRIMARY))
                                .truncate()
                                .child(title),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .flex_none()
                        .child(
                            div()
                                .font_family(FONT_HEX)
                                .text_size(px(11.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child(format!("{count}")),
                        )
                        .child(
                            div()
                                .id(("team-ren-btn", tid as usize))
                                .px(px(4.0))
                                .rounded(px(R_CTL))
                                .text_size(px(11.0))
                                .text_color(c(TEXT_SECONDARY))
                                .hover(|s| s.bg(c(SURFACE_SELECTED)).text_color(c(TEXT_LAMP)))
                                .tooltip(tip("重新命名此隊伍（存入 teams.json）"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.rename_team = Some(tid);
                                    let existing =
                                        this.teams.get(&tid).cloned().unwrap_or_default();
                                    this.team_rename_input.update(cx, |s, cx| {
                                        s.set_value(existing, window, cx);
                                        s.focus(window, cx);
                                    });
                                    this.rebuild_roster_rows(cx);
                                    cx.notify();
                                }))
                                .child("✎"),
                        ),
                )
                .into_any_element(),

            RosterRowItem::TeamRenameRow { tid } => div()
                .id(("team-ren-row", tid as usize))
                .h(px(34.0))
                .w_full()
                .px(px(8.0))
                .bg(c(SURFACE_RAISED))
                .border_b_1()
                .border_color(c(LINE_RULE))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(div().flex_1().child(Input::new(&self.team_rename_input).xsmall()))
                .child(
                    sb_btn("btn-ren-save", "存", BtnKind::Primary, false, true).on_click(
                        cx.listener(|this, _, _, cx| this.commit_team_rename(cx)),
                    ),
                )
                .child(
                    sb_btn("btn-ren-cancel", "✕", BtnKind::Ghost, false, true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.rename_team = None;
                            this.rebuild_roster_rows(cx);
                            cx.notify();
                        }),
                    ),
                )
                .into_any_element(),

            RosterRowItem::PlayerRow {
                index,
                raw_idx,
                copies,
                is_star,
            } => {
                let Some(pl) = self.players.get(index) else {
                    return div().h(px(H_ROSTER_ROW)).into_any_element();
                };
                let selected = !self.is_candidate_mode() && self.selected_roster_idx == Some(index);
                let is_locked = self
                    .locked_target
                    .as_ref()
                    .is_some_and(|(a, _)| *a == pl.addr)
                    && self.lock_cfg.lock_player;
                let ov = pl.overall();

                div()
                    .id(("pl-row", index))
                    .h(px(H_ROSTER_ROW))
                    .w_full()
                    .px(px(8.0))
                    .bg(if selected {
                        c(SURFACE_SELECTED)
                    } else {
                        c(SURFACE_BASE)
                    })
                    .border_l_2()
                    .border_color(if selected {
                        c(TEXT_LAMP)
                    } else {
                        c(SURFACE_BASE).opacity(0.0)
                    })
                    .border_b_1()
                    .border_color(c(LINE_HAIR))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(if selected {
                            c(SURFACE_SELECTED)
                        } else {
                            c(SURFACE_HOVER)
                        })
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_roster_player(index, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .min_w_0()
                            .flex_1()
                            .overflow_hidden()
                            .when_some(raw_idx, |d, r| {
                                d.child(
                                    div()
                                        .w(px(24.0))
                                        .flex_none()
                                        .font_family(FONT_HEX)
                                        .text_size(px(11.0))
                                        .text_color(c(TEXT_TERTIARY))
                                        .child(format!("#{r:02}")),
                                )
                            })
                            .child(pos_pill(pl.pos))
                            .when(is_star, |d| {
                                d.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(c(ABIL_GOLD))
                                        .flex_none()
                                        .child("★"),
                                )
                            })
                            .child(
                                div()
                                    .font_family(FONT_JP)
                                    .text_size(px(13.0))
                                    .text_color(if selected {
                                        c(TEXT_LAMP)
                                    } else {
                                        c(TEXT_PRIMARY)
                                    })
                                    .truncate()
                                    .child(pl.name.clone()),
                            )
                            .when(pl.talent && self.mode == AppMode::Koshien, |d| {
                                d.child(sb_pill(
                                    "★天才",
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
                            .gap(px(5.0))
                            .flex_none()
                            .when(is_locked, |d| d.child(status_lamp(LampKind::LockSteady, false)))
                            .when(copies > 1, |d| {
                                d.child(
                                    div()
                                        .font_family(FONT_HEX)
                                        .text_size(px(10.0))
                                        .text_color(c(STATE_WARN))
                                        .child(format!("×{copies}")),
                                )
                            })
                            .child(
                                div()
                                    .w(px(28.0))
                                    .text_right()
                                    .font_family(FONT_HEX)
                                    .text_size(px(12.0))
                                    .text_color(if selected {
                                        c(TEXT_LAMP)
                                    } else {
                                        c(TEXT_SECONDARY)
                                    })
                                    .child(format!("{ov}")),
                            ),
                    )
                    .into_any_element()
            }

            RosterRowItem::CandidateRow { cand_idx } => {
                let Some(cand) = self.recruit_candidates.get(cand_idx) else {
                    return div().h(px(H_ROSTER_ROW)).into_any_element();
                };
                let pl = &cand.player;
                let selected =
                    self.is_candidate_mode() && self.selected_cand_idx == Some(cand_idx);
                let ov = pl.overall();
                let (st_bg, st_fg, st_bd) = match cand.status {
                    RecruitStatus::Recruited => {
                        (c(STATE_SYNCED_TINT), c(STATE_SYNCED), Some(c(STATE_SYNCED)))
                    }
                    RecruitStatus::Scouted(_) => {
                        (c(STATE_LOCK_TINT), c(STATE_LOCK), Some(c(STATE_LOCK)))
                    }
                    RecruitStatus::Unscouted => {
                        (c(SURFACE_RAISED), c(TEXT_TERTIARY), Some(c(LINE_RULE)))
                    }
                };

                div()
                    .id(("cand-row", cand_idx))
                    .h(px(H_ROSTER_ROW))
                    .w_full()
                    .px(px(8.0))
                    .bg(if selected {
                        c(SURFACE_SELECTED)
                    } else {
                        c(SURFACE_BASE)
                    })
                    .border_l_2()
                    .border_color(if selected {
                        c(TEXT_LAMP)
                    } else {
                        c(SURFACE_BASE).opacity(0.0)
                    })
                    .border_b_1()
                    .border_color(c(LINE_HAIR))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(5.0))
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(if selected {
                            c(SURFACE_SELECTED)
                        } else {
                            c(SURFACE_HOVER)
                        })
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_candidate(cand_idx, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .min_w_0()
                            .flex_1()
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(px(22.0))
                                    .flex_none()
                                    .font_family(FONT_HEX)
                                    .text_size(px(11.0))
                                    .text_color(c(TEXT_TERTIARY))
                                    .child(format!("#{:02}", cand.index)),
                            )
                            .child(pos_pill(pl.pos))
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
                                    .child(pl.name.clone()),
                            )
                            .when(pl.talent, |d| {
                                d.child(sb_pill(
                                    "★天才",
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
                            .gap(px(5.0))
                            .flex_none()
                            .child(sb_pill(cand.status.label(), st_bg, st_fg, st_bd))
                            .child(
                                div()
                                    .w(px(26.0))
                                    .text_right()
                                    .font_family(FONT_HEX)
                                    .text_size(px(12.0))
                                    .text_color(if selected {
                                        c(TEXT_LAMP)
                                    } else {
                                        c(TEXT_SECONDARY)
                                    })
                                    .child(format!("{ov}")),
                            ),
                    )
                    .into_any_element()
            }
        }
    }
}

//! 底部常規機能 Dock（30px 摺疊穩定 B-S-O 燈列 / 228px 展開）與最近 20 筆寫入紀錄 Popover。

use crate::koshien::KOSHIEN_PRACBUFF_DAYS;
use crate::ui::app::PeditApp;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui_state::format_addr_hex;
use gpui_kit::{
    component::{scroll::ScrollableElement as _, switch::Switch, Disableable as _, Sizable as _},
    div, prelude::FluentBuilder as _, px, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
};
use std::time::Instant;

impl PeditApp {
    pub(crate) fn render_dock(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let attached = self.status.attached;
        let koshien_ok = attached && self.mode_snap.koshien_active;
        let shared_ok = attached && self.mode_snap.shared_items_found;
        let star_ok = attached && self.mode_snap.star_use_found;
        let any_lock = self.lock_cfg.any_on();
        let ticks = self.lock_ticks;

        let lamp_for = |on: bool, avail: bool| {
            if !avail {
                LampKind::NotApplicable
            } else if on {
                LampKind::LockSteady
            } else {
                LampKind::Off
            }
        };

        let mini_lamp = |label: &'static str, on: bool, avail: bool| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(status_lamp(lamp_for(on, avail), false))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(11.0))
                        .text_color(if !avail {
                            c(TEXT_DISABLED)
                        } else if on {
                            c(STATE_LOCK)
                        } else {
                            c(TEXT_SECONDARY)
                        })
                        .child(label),
                )
        };

        let status_summary: (String, bool) = if let Some((ref msg, is_err, _)) = self.toast {
            (msg.clone(), is_err)
        } else if let Some(last) = self.write_tracker.latest_log() {
            (
                format!(
                    "{} {} · {} {}→{}",
                    last.timestamp_hm, last.target_name, last.label, last.from_val, last.to_val
                ),
                !last.ok,
            )
        } else {
            ("勾選常規機能即持續生效（每 0.3 秒背景維持）".to_string(), false)
        };

        let now = Instant::now();
        let mood_armed = self.guard.is_l3_armed("koshien_all_mood", None, now);
        let acad_armed = self.guard.is_l3_armed("koshien_all_academic", None, now);

        div()
            .w_full()
            .flex()
            .flex_col()
            .flex_none()
            .bg(c(SURFACE_PANEL))
            .border_t_1()
            .border_color(c(LINE_RULE))
            // 30px 恆定頂條（摺疊／展開共用，穩定恆亮燈號零閃爍）
            .child(
                div()
                    .h(px(H_DOCK))
                    .w_full()
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    // 左側：展開按鈕 + 5 盞靜態 B-S-O 指示燈 + 平靜狀態字樣
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .flex_none()
                            .child(
                                div()
                                    .id("dock-toggle")
                                    .h(px(22.0))
                                    .px(px(8.0))
                                    .rounded(px(R_CTL))
                                    .bg(if self.dock_expanded {
                                        c(SURFACE_SELECTED)
                                    } else {
                                        c(SURFACE_RAISED)
                                    })
                                    .border_1()
                                    .border_color(if self.dock_expanded {
                                        c(TEXT_LAMP)
                                    } else {
                                        c(LINE_STRONG)
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(SURFACE_HOVER)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dock_expanded = !this.dock_expanded;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .font_family(FONT_UI)
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if self.dock_expanded {
                                                c(TEXT_LAMP)
                                            } else {
                                                c(TEXT_PRIMARY)
                                            })
                                            .child(if self.dock_expanded {
                                                "▼ 常規機能"
                                            } else {
                                                "▲ 常規機能"
                                            }),
                                    ),
                            )
                            .child(mini_lamp("道具99", self.lock_cfg.koshien_items, koshien_ok))
                            .child(mini_lamp("解上限", self.lock_cfg.koshien_limit, koshien_ok))
                            .child(mini_lamp("練習9999", self.lock_cfg.koshien_prac, koshien_ok))
                            .child(mini_lamp("共用99", self.lock_cfg.shared_items, shared_ok))
                            .child(mini_lamp("明星次數0", self.lock_cfg.star_items, star_ok))
                            .when(any_lock, |d| {
                                d.child(
                                    div()
                                        .id("dock-lock-note")
                                        .px(px(6.0))
                                        .py(px(1.0))
                                        .rounded(px(R_PILL))
                                        .bg(c(STATE_LOCK_TINT))
                                        .font_family(FONT_UI)
                                        .text_size(px(11.0))
                                        .text_color(c(STATE_LOCK))
                                        .tooltip(tip(format!(
                                            "背景 0.3 秒持續維持運作中（累計 {ticks} 輪）"
                                        )))
                                        .child("持續鎖定中（0.3s）"),
                                )
                            }),
                    )
                    // 右側：最新寫入紀錄摘要（點擊展開 20 筆歷史紀錄 Popover）
                    .child(
                        div()
                            .id("dock-log-trigger")
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(R_CTL))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(SURFACE_HOVER)))
                            .tooltip(tip("點擊檢視最近 20 筆寫入紀錄／複製診斷 Log"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.log_popover_open = !this.log_popover_open;
                                this.aob_popover_open = false;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .text_size(px(11.0))
                                    .text_color(if status_summary.1 {
                                        c(STATE_DANGER)
                                    } else {
                                        c(TEXT_SECONDARY)
                                    })
                                    .truncate()
                                    .child(status_summary.0),
                            )
                            .child(
                                div()
                                    .font_family(FONT_HEX)
                                    .text_size(px(10.0))
                                    .text_color(c(TEXT_TERTIARY))
                                    .flex_none()
                                    .child(format!("紀錄 {}", self.write_tracker.recent_log().len())),
                            ),
                    ),
            )
            // 展開面板（H_DOCK_OPEN - H_DOCK = 198px）
            .when(self.dock_expanded, |d| {
                let prac_days_hint = self
                    .mode_snap
                    .koshien_pracbuff_days
                    .map(|days| format!("（目前剩餘 {days} 天）"))
                    .unwrap_or_default();

                d.child(
                    div()
                        .h(px(H_DOCK_OPEN - H_DOCK))
                        .w_full()
                        .px(px(14.0))
                        .py(px(10.0))
                        .bg(c(SURFACE_BASE))
                        .border_t_1()
                        .border_color(c(LINE_HAIR))
                        .flex()
                        .gap(px(14.0))
                        // 左半：5 項持續鎖定開關
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("持續背景鎖定（0.3s 週期，免程式碼 hook）"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(10.0))
                                        .child(
                                            Switch::new("dock-sw-k-items")
                                                .checked(self.lock_cfg.koshien_items)
                                                .label("栄冠：全道具 99 ＋ 不消耗")
                                                .small()
                                                .color(c(STATE_LOCK))
                                                .disabled(!koshien_ok && !self.lock_cfg.koshien_items)
                                                .tooltip(
                                                    "221 格栄冠道具每 0.3 秒維持 99，無需 hook 扣除函式",
                                                )
                                                .on_change(cx.listener(
                                                    |this, checked: &bool, _, cx| {
                                                        this.lock_cfg.koshien_items = *checked;
                                                        this.bridge.set_lock_config(
                                                            this.lock_cfg.clone(),
                                                        );
                                                        cx.notify();
                                                    },
                                                )),
                                        )
                                        .child(
                                            Switch::new("dock-sw-k-limit")
                                                .checked(self.lock_cfg.koshien_limit)
                                                .label("栄冠：解除道具／書籍上限")
                                                .small()
                                                .color(c(STATE_LOCK))
                                                .disabled(!koshien_ok && !self.lock_cfg.koshien_limit)
                                                .tooltip(
                                                    "持續將全體部員 +0x1511 / +0x1512 歸零（解除每人 1 球棒 / 5 本書上限）",
                                                )
                                                .on_change(cx.listener(
                                                    |this, checked: &bool, _, cx| {
                                                        this.lock_cfg.koshien_limit = *checked;
                                                        this.bridge.set_lock_config(
                                                            this.lock_cfg.clone(),
                                                        );
                                                        cx.notify();
                                                    },
                                                )),
                                        )
                                        .child(
                                            Switch::new("dock-sw-k-prac")
                                                .checked(self.lock_cfg.koshien_prac)
                                                .label(format!("栄冠：練習效果提升永久{prac_days_hint}"))
                                                .small()
                                                .color(c(STATE_LOCK))
                                                .disabled(!koshien_ok && !self.lock_cfg.koshien_prac)
                                                .tooltip(
                                                    "持續將練習效果天數寫回 9999（畫面夾顯示 99，可抵擋經理事件夾回）",
                                                )
                                                .on_change(cx.listener(
                                                    |this, checked: &bool, _, cx| {
                                                        this.lock_cfg.koshien_prac = *checked;
                                                        this.bridge.set_lock_config(
                                                            this.lock_cfg.clone(),
                                                        );
                                                        cx.notify();
                                                    },
                                                )),
                                        )
                                        .child(
                                            Switch::new("dock-sw-shared")
                                                .checked(self.lock_cfg.shared_items)
                                                .label("跨模式：共用道具 49 格全 99")
                                                .small()
                                                .color(c(STATE_LOCK))
                                                .disabled(!shared_ok && !self.lock_cfg.shared_items)
                                                .tooltip(
                                                    "跨模式共用道具陣列 0..=48 全設為 99（安全避開 0x32/0x33 貨幣格）",
                                                )
                                                .on_change(cx.listener(
                                                    |this, checked: &bool, _, cx| {
                                                        this.lock_cfg.shared_items = *checked;
                                                        this.bridge.set_lock_config(
                                                            this.lock_cfg.clone(),
                                                        );
                                                        cx.notify();
                                                    },
                                                )),
                                        )
                                        .child(
                                            Switch::new("dock-sw-star")
                                                .checked(self.lock_cfg.star_items)
                                                .label("明星選手：道具使用次數歸零")
                                                .small()
                                                .color(c(STATE_LOCK))
                                                .disabled(!star_ok && !self.lock_cfg.star_items)
                                                .tooltip(
                                                    "持續將明星模式道具使用次數陣列 index 3..=9 歸零（含防 UAF 驗證）",
                                                )
                                                .on_change(cx.listener(
                                                    |this, checked: &bool, _, cx| {
                                                        this.lock_cfg.star_items = *checked;
                                                        this.bridge.set_lock_config(
                                                            this.lock_cfg.clone(),
                                                        );
                                                        cx.notify();
                                                    },
                                                )),
                                        ),
                                ),
                        )
                        .child(div().w(px(1.0)).h_full().bg(c(LINE_HAIR)))
                        // 右半：3 項單次批量動作（全體情緒與全體學力走 L3 兩段確認）
                        .child(
                            div()
                                .w(px(340.0))
                                .flex_none()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("栄冠單次批量操作（執行前自動驗證名單）"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            sb_btn(
                                                "btn-prac-once",
                                                "練習效果提升 → 9999 天（單次）",
                                                BtnKind::Default,
                                                !koshien_ok,
                                                false,
                                            )
                                            .tooltip(tip(
                                                "寫入道具物件 +0x382 = 9999（畫面夾在 99）；若會觸發經理事件請改開左側永久維持",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if this.status.attached
                                                    && this.mode_snap.koshien_active
                                                {
                                                    this.bridge.set_koshien_pracbuff_once(
                                                        KOSHIEN_PRACBUFF_DAYS,
                                                    );
                                                    cx.notify();
                                                }
                                            })),
                                        )
                                        .child(
                                            sb_btn(
                                                "btn-all-mood",
                                                if mood_armed {
                                                    "再次點擊確認：全員情緒 → 超興奮"
                                                } else {
                                                    "栄冠：全員情緒 → 超興奮（單次）"
                                                },
                                                if mood_armed {
                                                    BtnKind::ArmedDanger
                                                } else {
                                                    BtnKind::Default
                                                },
                                                !koshien_ok,
                                                false,
                                            )
                                            .tooltip(tip(
                                                "L3 兩段確認：驗證全體部員後寫入 +0xE82 = 0（超興奮）",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if !this.status.attached
                                                    || !this.mode_snap.koshien_active
                                                {
                                                    return;
                                                }
                                                if this.trigger_l3("koshien_all_mood", None, cx) {
                                                    this.bridge.set_koshien_all_mood(0);
                                                }
                                            })),
                                        )
                                        .child(
                                            sb_btn(
                                                "btn-all-academic",
                                                if acad_armed {
                                                    "再次點擊確認：全員學力 → A (75)"
                                                } else {
                                                    "栄冠：全員學力 → A / 75（單次）"
                                                },
                                                if acad_armed {
                                                    BtnKind::ArmedDanger
                                                } else {
                                                    BtnKind::Default
                                                },
                                                !koshien_ok,
                                                false,
                                            )
                                            .tooltip(tip(
                                                "L3 兩段確認：驗證全體部員後寫入 +0xE88 = 75（學力 A，閱讀上限 5 本）",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if !this.status.attached
                                                    || !this.mode_snap.koshien_active
                                                {
                                                    return;
                                                }
                                                if this.trigger_l3(
                                                    "koshien_all_academic",
                                                    None,
                                                    cx,
                                                ) {
                                                    this.bridge.set_koshien_all_academic(75);
                                                }
                                            })),
                                        ),
                                ),
                        ),
                )
            })
    }

    pub(crate) fn render_write_log_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bottom_off = if self.dock_expanded {
            H_DOCK_OPEN + 6.0
        } else {
            H_DOCK + 6.0
        };
        div()
            .id("write-log-popover")
            .occlude()
            .absolute()
            .bottom(px(bottom_off))
            .right(px(12.0))
            .w(px(520.0))
            .max_h(px(320.0))
            .bg(c(SURFACE_RAISED))
            .border_1()
            .border_color(c(LINE_STRONG))
            .rounded(px(R_FLOAT))
            .p(px(10.0))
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
                            .font_family(FONT_UI)
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(TEXT_LAMP))
                            .child("最近 20 筆寫入紀錄"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                sb_btn(
                                    "btn-copy-diag-log",
                                    "複製診斷 Log",
                                    BtnKind::Default,
                                    false,
                                    true,
                                )
                                .tooltip(tip(
                                    "複製完整診斷紀錄（含環境、OpenProcess 錯誤碼與 AOB 摘要，對應 pedit.log）",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| this.copy_diag_log(cx))),
                            )
                            .child(
                                sb_btn("btn-close-log", "關閉", BtnKind::Ghost, false, true)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.log_popover_open = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .id("write-log-scroll")
                    .flex_1()
                    .max_h(px(260.0))
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .when(self.write_tracker.recent_log().is_empty(), |d| {
                        d.p(px(10.0)).child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child("尚無寫入紀錄"),
                        )
                    })
                    .children(self.write_tracker.recent_log().iter().map(|e| {
                        div()
                            .px(px(8.0))
                            .py(px(4.0))
                            .bg(c(SURFACE_BASE))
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
                                    .child(status_lamp(
                                        if e.ok {
                                            LampKind::Synced
                                        } else {
                                            LampKind::Failed
                                        },
                                        false,
                                    ))
                                    .child(
                                        div()
                                            .font_family(FONT_HEX)
                                            .text_size(px(11.0))
                                            .text_color(c(TEXT_TERTIARY))
                                            .child(e.timestamp_hm.clone()),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_JP)
                                            .text_size(px(12.0))
                                            .text_color(c(TEXT_PRIMARY))
                                            .child(e.target_name.clone()),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_UI)
                                            .text_size(px(12.0))
                                            .text_color(c(TEXT_SECONDARY))
                                            .truncate()
                                            .child(format!(
                                                "{} {}→{}",
                                                e.label, e.from_val, e.to_val
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(FONT_HEX)
                                    .text_size(px(10.0))
                                    .text_color(if e.ok {
                                        c(TEXT_TERTIARY)
                                    } else {
                                        c(STATE_DANGER)
                                    })
                                    .flex_none()
                                    .child(if e.ok {
                                        format_addr_hex(e.target_addr)
                                    } else {
                                        e.detail.clone()
                                    }),
                            )
                    })),
            )
    }
}

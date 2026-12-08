//! 40px 頂部狀態列：行程附加、AOB 位址摘要彈窗、3 模式切換、掃描進度線與球種庫工具。

use crate::ui::app::{AppMode, PeditApp};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui_state::ScanPhase;
use gpui_kit::{
    div, prelude::FluentBuilder as _, px, relative, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
};

impl PeditApp {
    pub(crate) fn render_topbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let attached = self.status.attached;
        let pid = self.status.pid;
        let aob_ok = self.status.resolved.as_ref().is_some_and(|r| {
            r.koshien_from_aob || r.shared_from_aob || r.star_from_aob || r.recruit_rate_from_aob
        });

        let n_custom = self.origlib.iter().filter(|e| e.kind == "自訂").count();
        let n_official = self.origlib.len().saturating_sub(n_custom);

        let conn_lamp = if attached {
            LampKind::Synced
        } else if pid.is_some() {
            LampKind::Warn
        } else {
            LampKind::Failed
        };
        let conn_text = match (attached, pid) {
            (true, Some(id)) => format!("PID {id}"),
            (false, Some(id)) => format!("PID {id} 失效"),
            _ => "未連線".to_string(),
        };

        let ratio = self.scan.ratio();
        let scan_busy = self.scan.is_busy();

        div()
            .w_full()
            .flex()
            .flex_col()
            .flex_none()
            .bg(c(SURFACE_PANEL))
            .border_b_1()
            .border_color(c(LINE_RULE))
            // 2px 頂緣全寬掃描進度線（平時靜默透明）
            .child(
                div()
                    .w_full()
                    .h(px(H_SCANLINE))
                    .bg(c(SURFACE_VOID))
                    .when(scan_busy, |d| {
                        d.child(
                            div()
                                .h_full()
                                .w(relative(ratio.max(0.03)))
                                .bg(c(TEXT_LAMP)),
                        )
                    }),
            )
            .child(
                div()
                    .h(px(H_TOPBAR))
                    .w_full()
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    // 左側：標題、連線燈、重新附加、AOB 摘要
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .flex_none()
                            .child(
                                div()
                                    .font_family(FONT_NUM)
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(TEXT_LAMP))
                                    .child("PROSPI"),
                            )
                            .child(div().w(px(1.0)).h(px(16.0)).bg(c(LINE_RULE)))
                            .child(
                                div()
                                    .id("conn-status")
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .tooltip(tip(if attached {
                                        format!(
                                            "已附加 eBaseball PRO SPIRIT（base 0x{:X}）",
                                            self.status.base
                                        )
                                    } else if self.attach_err.is_empty() {
                                        "尚未附加遊戲行程，請先啟動遊戲再按「重新附加」".to_string()
                                    } else {
                                        self.attach_err.clone()
                                    }))
                                    .child(status_lamp(conn_lamp, true))
                                    .child(
                                        div()
                                            .font_family(FONT_HEX)
                                            .text_size(px(12.0))
                                            .text_color(if attached {
                                                c(STATE_SYNCED)
                                            } else {
                                                c(STATE_WARN)
                                            })
                                            .child(conn_text),
                                    ),
                            )
                            .child(
                                sb_btn("btn-reattach", "重新附加", BtnKind::Default, false, true)
                                    .tooltip(tip(
                                        "重新附加遊戲行程並清除 AOB / 名單快取（遊戲重開後必按）",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| this.reattach(cx))),
                            )
                            .when(attached, |d| {
                                d.child(
                                    div()
                                        .id("aob-badge")
                                        .h(px(22.0))
                                        .px(px(7.0))
                                        .rounded(px(R_CTL))
                                        .bg(if self.aob_popover_open {
                                            c(SURFACE_SELECTED)
                                        } else {
                                            c(SURFACE_BASE)
                                        })
                                        .border_1()
                                        .border_color(if aob_ok {
                                            c(STATE_SYNCED)
                                        } else {
                                            c(STATE_WARN)
                                        })
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(c(SURFACE_HOVER)))
                                        .tooltip(tip("點擊檢視 AOB 解析位址摘要（唯讀 RVA）"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.aob_popover_open = !this.aob_popover_open;
                                            this.log_popover_open = false;
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .font_family(FONT_HEX)
                                                .text_size(px(11.0))
                                                .text_color(if aob_ok {
                                                    c(STATE_SYNCED)
                                                } else {
                                                    c(STATE_WARN)
                                                })
                                                .child(if aob_ok { "AOB ✓" } else { "AOB 保底" }),
                                        ),
                                )
                            }),
                    )
                    // 中央：3 模式切換 ＋ 重新整理 / 掃描進度
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .border_1()
                                    .border_color(c(LINE_RULE))
                                    .rounded(px(R_CTL))
                                    .overflow_hidden()
                                    .child(
                                        sb_seg_btn(
                                            "mode-koshien",
                                            "栄冠(高中)",
                                            self.mode == AppMode::Koshien,
                                            scan_busy,
                                        )
                                        .tooltip(tip("靜態指標鏈即時讀取部員與 49 區新生招募"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if !this.scan.is_busy() {
                                                this.switch_mode(AppMode::Koshien, cx);
                                            }
                                        })),
                                    )
                                    .child(
                                        sb_seg_btn(
                                            "mode-star",
                                            "明星(主角)",
                                            self.mode == AppMode::StarProtag,
                                            scan_busy,
                                        )
                                        .tooltip(tip("零全掃直達明星模式主角與成長經驗值結構"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if !this.scan.is_busy() {
                                                this.switch_mode(AppMode::StarProtag, cx);
                                            }
                                        })),
                                    )
                                    .child(
                                        sb_seg_btn(
                                            "mode-scan",
                                            "明星(全掃)",
                                            self.mode == AppMode::StarFull,
                                            scan_busy,
                                        )
                                        .tooltip(tip(
                                            "全記憶體背景掃描 39 隊所有選手（不阻塞介面，可隨時取消）",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if !this.scan.is_busy() {
                                                this.switch_mode(AppMode::StarFull, cx);
                                            }
                                        })),
                                    ),
                            )
                            .when(!scan_busy, |d| {
                                let label = match self.mode {
                                    AppMode::Koshien => "重新整理",
                                    AppMode::StarProtag => "找主角",
                                    AppMode::StarFull => "重新掃描",
                                };
                                d.child(
                                    sb_btn("btn-reload", label, BtnKind::Default, !attached, true)
                                        .tooltip(tip("重新讀取目前模式名單（快捷鍵 F5）"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if this.status.attached {
                                                this.reload_list(true, cx);
                                            }
                                        })),
                                )
                            })
                            .when(scan_busy, |d| {
                                let eta = self
                                    .scan
                                    .eta_secs()
                                    .map(|s| format!(" · 剩約 {s}s"))
                                    .unwrap_or_default();
                                let prog_txt = if self.scan.phase == ScanPhase::Cancelling {
                                    "正在中止掃描…".to_string()
                                } else if self.scan.total_mb > 0 {
                                    format!(
                                        "{} {}/{} MB{eta}",
                                        self.scan.label, self.scan.done_mb, self.scan.total_mb
                                    )
                                } else {
                                    self.scan.label.clone()
                                };
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .font_family(FONT_HEX)
                                                .text_size(px(11.0))
                                                .text_color(c(TEXT_LAMP))
                                                .child(prog_txt),
                                        )
                                        .child(
                                            sb_btn(
                                                "btn-cancel-scan",
                                                "取消掃描",
                                                BtnKind::ArmedDanger,
                                                self.scan.phase == ScanPhase::Cancelling,
                                                true,
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.scan.request_cancel();
                                                this.bridge.cancel_scan();
                                                cx.notify();
                                            })),
                                        ),
                                )
                            }),
                    )
                    // 右側：球種庫計數 ＋ 蒐集按鈕
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_none()
                            .child(
                                div()
                                    .id("origlib-badge")
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .tooltip(tip(format!(
                                        "origlib.json：官方 {n_official} 筆、自訂 {n_custom} 筆（路徑：{}）",
                                        self.origlib_path.display()
                                    )))
                                    .child(
                                        div()
                                            .font_family(FONT_UI)
                                            .text_size(px(12.0))
                                            .text_color(c(TEXT_SECONDARY))
                                            .child("球種庫"),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_HEX)
                                            .text_size(px(12.0))
                                            .text_color(if self.origlib.is_empty() {
                                                c(STATE_WARN)
                                            } else {
                                                c(TEXT_PRIMARY)
                                            })
                                            .child(format!("官{n_official}·自{n_custom}")),
                                    ),
                            )
                            .when(self.mode != AppMode::StarFull, |d| {
                                d.child(sb_pill(
                                    "部分",
                                    c(STATE_WARN_TINT),
                                    c(STATE_WARN),
                                    Some(c(STATE_WARN)),
                                ))
                            })
                            .when(self.origlib_corrupt.is_some(), |d| {
                                d.child(sb_pill(
                                    "JSON 錯誤",
                                    c(STATE_DANGER_TINT),
                                    c(STATE_DANGER),
                                    Some(c(STATE_DANGER)),
                                ))
                            })
                            .child(
                                sb_btn(
                                    "btn-collect-lib",
                                    "蒐集",
                                    if self.origlib.is_empty() && self.origlib_corrupt.is_none() {
                                        BtnKind::Primary
                                    } else {
                                        BtnKind::Default
                                    },
                                    self.origlib_corrupt.is_some()
                                        || (self.players.is_empty() && self.cur.is_none()),
                                    true,
                                )
                                .tooltip(tip(if let Some(ref err) = self.origlib_corrupt {
                                    format!("已停用寫回以保護檔案：{err}")
                                } else {
                                    "將目前清單中選手的原創球種併入 origlib.json 並存檔。\n建議切至「明星(全掃)」再按一次即可一次收齊。".to_string()
                                }))
                                .on_click(cx.listener(|this, _, _, cx| this.collect_origlib(cx))),
                            ),
                    ),
            )
    }

    pub(crate) fn render_aob_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let fmt_rva = |v: Option<usize>| match v {
            Some(r) => format!("+0x{r:08X}"),
            None => "（未解析）".to_string(),
        };
        let tag = |from_aob: bool| if from_aob { "AOB" } else { "保底" };

        let rows: Vec<(&str, String, &str)> = match self.status.resolved.as_ref() {
            Some(r) => vec![
                (
                    "栄冠 Singleton",
                    fmt_rva(r.koshien_static_rva),
                    tag(r.koshien_from_aob),
                ),
                (
                    "跨模式共用道具表",
                    fmt_rva(r.shared_items_rva),
                    tag(r.shared_from_aob),
                ),
                (
                    "明星模式 Root",
                    fmt_rva(r.star_root_rva),
                    tag(r.star_from_aob),
                ),
                (
                    "明星道具次數指標",
                    fmt_rva(r.star_use_ptr_rva),
                    tag(r.star_from_aob),
                ),
                (
                    "招募基礎機率表 (.debug)",
                    fmt_rva(r.recruit_rate_base_rva),
                    tag(r.recruit_rate_from_aob),
                ),
                (
                    "招募加成門檻表 (.debug)",
                    fmt_rva(r.recruit_rate_bonus_rva),
                    tag(r.recruit_rate_from_aob),
                ),
            ],
            None => Vec::new(),
        };

        div()
            .id("aob-popover")
            .occlude()
            .absolute()
            .top(px(H_TOPBAR + H_SCANLINE + 6.0))
            .left(px(140.0))
            .w(px(390.0))
            .bg(c(SURFACE_RAISED))
            .border_1()
            .border_color(c(LINE_STRONG))
            .rounded(px(R_FLOAT))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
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
                            .child("全域位址解析摘要（唯讀 RVA）"),
                    )
                    .child(
                        sb_btn("btn-close-aob", "關閉", BtnKind::Ghost, false, true).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.aob_popover_open = false;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_HEX)
                    .text_size(px(11.0))
                    .text_color(c(TEXT_TERTIARY))
                    .child(format!(
                        "Base: 0x{:X} · ImageSize: {:.1} MB",
                        self.status.base,
                        self.status.module_size as f64 / (1024.0 * 1024.0)
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(rows.into_iter().map(|(label, rva, src)| {
                        div()
                            .h(px(22.0))
                            .px(px(6.0))
                            .bg(c(SURFACE_BASE))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .text_size(px(12.0))
                                    .text_color(c(TEXT_SECONDARY))
                                    .child(label),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .font_family(FONT_HEX)
                                            .text_size(px(12.0))
                                            .text_color(c(TEXT_PRIMARY))
                                            .child(rva),
                                    )
                                    .child(sb_pill(
                                        src,
                                        if src == "AOB" {
                                            c(STATE_SYNCED_TINT)
                                        } else {
                                            c(STATE_WARN_TINT)
                                        },
                                        if src == "AOB" {
                                            c(STATE_SYNCED)
                                        } else {
                                            c(STATE_WARN)
                                        },
                                        None,
                                    )),
                            )
                    })),
            )
    }
}

//! Tab 5：研究 ⌗（非阻塞快照差分、`.bin`/`_diff.txt` 匯出、虛擬化 6 欄差分表與任意 Offset 1-byte 讀寫）。

use crate::engine::{PlayerWriteOp, MAX_RAW_WRITE_OFF};
use crate::player::{
    ABIL_BYTES, OFF_ABIL2, OFF_ACADEMIC, OFF_BALL, OFF_BATTING_AGGRESSION, OFF_BATTING_STYLE,
    OFF_BOOK, OFF_CATCH, OFF_DEF, OFF_ENERGY, OFF_GRADE, OFF_ITEM, OFF_MOOD, OFF_NAME, OFF_ORIG,
    OFF_PACK, OFF_PERSONALITY, OFF_PLATE_DISCIPLINE, OFF_POS, OFF_RECRUIT_EVAL, OFF_STATS,
    OFF_TALENT_FLAGS, OFF_TEAM, OFF_TRUST, OFF_ZONE, PLAYER_READ,
};
use crate::ui::app::{PeditApp, ResearchDiff, ResearchReadKind, ResearchSnapshot};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui_state::format_addr_hex;
use gpui_kit::{
    base::v_virtual_list,
    component::{
        input::Input,
        scroll::ScrollableElement as _,
        switch::Switch,
        Sizable as _,
    },
    div, prelude::FluentBuilder as _, px, size, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
};
use std::rc::Rc;

fn parse_research_hex(text: &str) -> Option<usize> {
    let t = text.trim();
    let t = t.strip_prefix('+').unwrap_or(t);
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    usize::from_str_radix(t, 16).ok()
}

fn known_offset_region(off: usize) -> &'static str {
    if (OFF_ABIL2..OFF_ABIL2 + ABIL_BYTES).contains(&off) {
        "特殊能力區 (+0x08)"
    } else if (0x18..0x20).contains(&off) {
        "野手守位適性 (+0x18)"
    } else if (OFF_STATS..OFF_STATS + 8).contains(&off) {
        "8 項基本能力 (+0x20)"
    } else if off == OFF_DEF {
        "投手適性 (+0x28)"
    } else if (OFF_PACK..=OFF_PACK + 1).contains(&off) {
        "球速/耐力 (+0x29)"
    } else if off == OFF_CATCH || off == OFF_BATTING_STYLE {
        "捕手/打擊姿勢 (+0x2C..2D)"
    } else if (OFF_BALL..OFF_BALL + 36).contains(&off) {
        "球種陣列 (+0x30)"
    } else if (OFF_ORIG..OFF_ORIG + 12 * 0xB8).contains(&off) {
        "原創球種記錄 (+0x54)"
    } else if (OFF_NAME..OFF_NAME + 64).contains(&off) {
        "選手姓名 (+0x914)"
    } else if off == OFF_TEAM {
        "隊伍 ID (+0xA16)"
    } else if off == OFF_POS || off == OFF_POS + 1 {
        "主要守位/人氣 (+0xA30)"
    } else if (OFF_ZONE..OFF_ZONE + 4).contains(&off) {
        "九宮格/選球眼 (+0xA50)"
    } else if off == OFF_PLATE_DISCIPLINE {
        "選球眼 (+0xA53)"
    } else if off == OFF_BATTING_AGGRESSION {
        "打擊積極性 (+0xA5B)"
    } else if (OFF_TALENT_FLAGS..OFF_TALENT_FLAGS + 4).contains(&off) {
        "天才旗標 DWORD (+0xE3C)"
    } else if off == OFF_GRADE {
        "年級 (+0xE50)"
    } else if off == OFF_TRUST {
        "信賴度 (+0xE80)"
    } else if off == OFF_PERSONALITY {
        "性格 (+0xE81)"
    } else if off == OFF_MOOD {
        "情緒 (+0xE82)"
    } else if (OFF_ENERGY..OFF_ENERGY + 2).contains(&off) {
        "體力 (+0xE86)"
    } else if off == OFF_ACADEMIC {
        "學力 (+0xE88)"
    } else if (OFF_RECRUIT_EVAL..OFF_RECRUIT_EVAL + 2).contains(&off) {
        "招募評價 (+0xE8C)"
    } else if off == OFF_ITEM || off == OFF_BOOK {
        "球棒/書已用 (+0x1511)"
    } else {
        ""
    }
}

impl PeditApp {
    pub(crate) fn handle_research_bytes(
        &mut self,
        addr: usize,
        offset: usize,
        data: Vec<u8>,
        kind: Option<ResearchReadKind>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self
            .cur
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_default();

        match kind {
            Some(ResearchReadKind::Before) => {
                let got = data.len();
                self.research_before = Some(ResearchSnapshot {
                    addr,
                    name: name.clone(),
                    data,
                });
                self.research_diffs.clear();
                self.set_toast(
                    format!("能力研究：已記錄「{name}」修改前快照 {got:#x} bytes"),
                    false,
                );
            }
            Some(ResearchReadKind::CompareAfter) => {
                let Some(ref before) = self.research_before else {
                    return;
                };
                if before.addr != addr || before.name != name {
                    self.set_toast("修改前快照屬於不同選手，請重新記錄修改前", true);
                    return;
                }
                let n = before.data.len().min(data.len());
                self.research_diffs.clear();
                for i in 0..n {
                    let a = before.data[i];
                    let b = data[i];
                    if a != b {
                        self.research_diffs.push(ResearchDiff {
                            off: i,
                            before: a,
                            after: b,
                            xor: a ^ b,
                        });
                    }
                }
                self.set_toast(
                    format!(
                        "能力研究：比較完成，共 {} 個 byte 有變化（掃描 {n:#x} bytes）",
                        self.research_diffs.len()
                    ),
                    false,
                );
            }
            Some(ResearchReadKind::SingleByte(req_off)) if offset == req_off => {
                if let Some(&v) = data.first() {
                    self.research_loaded_byte = Some((addr, req_off, v));
                    self.research_value_input
                        .update(cx, |s, cx| s.set_value(format!("{v:02X}"), window, cx));
                    self.set_toast(
                        format!("已載入「{name}」+0x{req_off:04X} = 0x{v:02X}"),
                        false,
                    );
                }
            }
            Some(ResearchReadKind::SingleByte(_)) | None => {}
        }
    }

    fn research_export_files(&mut self, cx: &mut Context<Self>) {
        let Some(ref before) = self.research_before else {
            self.set_toast("沒有可匯出的能力研究快照", true);
            cx.notify();
            return;
        };
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let base = format!("research_{stamp}");
        let bin = dir.join(format!("{base}_before.bin"));
        let txt = dir.join(format!("{base}_diff.txt"));

        let mut report = format!(
            "player={}\naddr={:#x}\nbytes={:#x}\ndiff_count={}\n\n",
            before.name,
            before.addr,
            before.data.len(),
            self.research_diffs.len()
        );
        for d in &self.research_diffs {
            let bit = if d.xor.count_ones() == 1 {
                format!("bit{}", d.xor.trailing_zeros())
            } else {
                format!("{} bits", d.xor.count_ones())
            };
            let reg = known_offset_region(d.off);
            report.push_str(&format!(
                "+0x{:04X}  {:02X} -> {:02X}  XOR={:02X}  {}  {}\n",
                d.off, d.before, d.after, d.xor, bit, reg
            ));
        }
        if std::fs::write(&bin, &before.data).is_ok() && std::fs::write(&txt, report).is_ok() {
            self.set_toast(
                format!("能力研究已匯出：{}、{}", bin.display(), txt.display()),
                false,
            );
        } else {
            self.set_toast(format!("能力研究匯出失敗：{}", dir.display()), true);
        }
        cx.notify();
    }

    pub(crate) fn render_tab_research(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(ref pl) = self.cur else {
            return div().into_any_element();
        };
        let addr = pl.addr;
        let name = pl.name.clone();
        let frozen = self.guard.frozen;

        let same_snap = self
            .research_before
            .as_ref()
            .is_some_and(|s| s.addr == addr && s.name == name);
        let can_compare = !frozen && same_snap;
        let has_snap = self.research_before.is_some();

        let filtered_diffs: Vec<ResearchDiff> = self
            .research_diffs
            .iter()
            .copied()
            .filter(|d| !self.research_single_bit_only || d.xor.count_ones() == 1)
            .collect();
        let shown_count = filtered_diffs.len();
        let total_diffs = self.research_diffs.len();

        let diff_sizes: Rc<Vec<gpui_kit::Size<gpui_kit::Pixels>>> = Rc::new(
            filtered_diffs
                .iter()
                .map(|_| size(px(640.0), px(24.0)))
                .collect(),
        );
        let filtered_rc = Rc::new(filtered_diffs);

        let cur_off_txt = self.research_offset_input.read(cx).value().to_string();
        let cur_val_txt = self.research_value_input.read(cx).value().to_string();
        let parsed_off = parse_research_hex(&cur_off_txt);
        let loaded_match = self
            .research_loaded_byte
            .filter(|&(a, o, _)| a == addr && parsed_off == Some(o));

        let name_b = name.clone();
        let name_c = name.clone();
        let name_l = name.clone();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            // 區塊 1：快照差分工具
            .child(
                sb_block("記憶體快照差分（唯讀比對，不寫回遊戲）", None).child(
                    div()
                        .p(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child("用法：① 記錄修改前 → 回遊戲僅更動單一能力 → ② 記錄修改後並比較。點擊任一差分列可自動帶入下方 Offset。"),
                        )
                        // 範圍選擇 ＋ 單 bit 篩選
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("快照範圍"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .border_1()
                                        .border_color(c(LINE_RULE))
                                        .rounded(px(R_CTL))
                                        .overflow_hidden()
                                        .children(
                                            [
                                                (PLAYER_READ, "0x1520 (已知)"),
                                                (0x2000, "0x2000 (建議)"),
                                                (0x4000, "0x4000 (擴充)"),
                                            ]
                                            .into_iter()
                                            .map(|(len, lbl)| {
                                                sb_seg_btn(
                                                    ("res-len", len),
                                                    lbl,
                                                    self.research_len == len,
                                                    false,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.research_len = len;
                                                    cx.notify();
                                                }))
                                            }),
                                        ),
                                )
                                .child(
                                    Switch::new("sw-res-1bit")
                                        .checked(self.research_single_bit_only)
                                        .label("只顯示單一 bit 變化")
                                        .small()
                                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                            this.research_single_bit_only = *checked;
                                            cx.notify();
                                        })),
                                ),
                        )
                        // 動作鈕列
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(8.0))
                                .child(
                                    sb_btn(
                                        "btn-res-before",
                                        "① 記錄修改前",
                                        BtnKind::Primary,
                                        frozen,
                                        false,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let req_id = this.next_research_req_id();
                                        this.research_pending_read =
                                            Some((req_id, ResearchReadKind::Before));
                                        this.bridge.read_player_bytes(
                                            req_id,
                                            addr,
                                            name_b.clone(),
                                            0,
                                            this.research_len,
                                        );
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    sb_btn(
                                        "btn-res-after",
                                        "② 記錄修改後並比較",
                                        BtnKind::Strong,
                                        !can_compare,
                                        false,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let Some(len) =
                                            this.research_before.as_ref().map(|s| s.data.len())
                                        else {
                                            return;
                                        };
                                        let req_id = this.next_research_req_id();
                                        this.research_pending_read =
                                            Some((req_id, ResearchReadKind::CompareAfter));
                                        this.bridge.read_player_bytes(
                                            req_id,
                                            addr,
                                            name_c.clone(),
                                            0,
                                            len,
                                        );
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    sb_btn(
                                        "btn-res-export",
                                        "匯出 .bin / _diff.txt",
                                        BtnKind::Default,
                                        !has_snap,
                                        false,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.research_export_files(cx);
                                    })),
                                )
                                .child(
                                    sb_btn(
                                        "btn-res-clear",
                                        "清除資料",
                                        BtnKind::Ghost,
                                        !has_snap,
                                        false,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.research_before = None;
                                        this.research_diffs.clear();
                                        this.set_toast("已清除能力研究資料", false);
                                        cx.notify();
                                    })),
                                ),
                        )
                        // 快照資訊列
                        .when_some(self.research_before.as_ref(), |d, snap| {
                            d.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(5.0))
                                    .bg(c(SURFACE_PANEL))
                                    .border_1()
                                    .border_color(if same_snap {
                                        c(STATE_SYNCED)
                                    } else {
                                        c(STATE_WARN)
                                    })
                                    .font_family(FONT_HEX)
                                    .text_size(px(11.0))
                                    .text_color(if same_snap {
                                        c(STATE_SYNCED)
                                    } else {
                                        c(STATE_WARN)
                                    })
                                    .child(format!(
                                        "修改前快照：{} ({}) · {:#X} bytes{}",
                                        snap.name,
                                        format_addr_hex(snap.addr),
                                        snap.data.len(),
                                        if same_snap {
                                            ""
                                        } else {
                                            "  ⚠ 與目前選手不同，請重新記錄修改前"
                                        }
                                    )),
                            )
                        })
                        // 虛擬化 6 欄差分表
                        .when(total_diffs > 0, |d| {
                            let rows_ref = filtered_rc.clone();
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c(TEXT_PRIMARY))
                                            .child(format!(
                                                "差分結果：共 {total_diffs} 個 byte 變化（目前顯示 {shown_count} 筆）"
                                            )),
                                    )
                                    // 表頭
                                    .child(
                                        div()
                                            .h(px(24.0))
                                            .px(px(8.0))
                                            .bg(c(SURFACE_RAISED))
                                            .border_1()
                                            .border_color(c(LINE_RULE))
                                            .flex()
                                            .items_center()
                                            .font_family(FONT_HEX)
                                            .text_size(px(11.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c(TEXT_SECONDARY))
                                            .child(div().w(px(74.0)).child("Offset"))
                                            .child(div().w(px(54.0)).child("修改前"))
                                            .child(div().w(px(54.0)).child("修改後"))
                                            .child(div().w(px(54.0)).child("XOR"))
                                            .child(div().w(px(110.0)).child("bit"))
                                            .child(div().flex_1().child("已知區域")),
                                    )
                                    .child(
                                        div()
                                            .h(px(240.0))
                                            .w_full()
                                            .relative()
                                            .bg(c(SURFACE_VOID))
                                            .border_1()
                                            .border_color(c(LINE_HAIR))
                                            .child(
                                                v_virtual_list(
                                                    cx.entity(),
                                                    "research-diff-vlist",
                                                    diff_sizes,
                                                    move |_this, range, _window, cx| {
                                                        range
                                                            .filter_map(|ix| {
                                                                let d = rows_ref.get(ix).copied()?;
                                                                let bits = if d.xor.count_ones() == 1
                                                                {
                                                                    format!(
                                                                        "bit{}",
                                                                        d.xor.trailing_zeros()
                                                                    )
                                                                } else {
                                                                    let mut v = Vec::new();
                                                                    for b in 0..8 {
                                                                        if (d.xor >> b) & 1 == 1 {
                                                                            v.push(format!("{b}"));
                                                                        }
                                                                    }
                                                                    format!("bits {}", v.join(","))
                                                                };
                                                                let reg =
                                                                    known_offset_region(d.off);
                                                                let off_val = d.off;
                                                                Some(
                                                                    div()
                                                                        .id(("diff-row", ix))
                                                                        .h(px(24.0))
                                                                        .w_full()
                                                                        .px(px(8.0))
                                                                        .bg(if ix.is_multiple_of(2) {
                                                                            c(SURFACE_VOID)
                                                                        } else {
                                                                            c(SURFACE_BASE)
                                                                        })
                                                                        .flex()
                                                                        .items_center()
                                                                        .font_family(FONT_HEX)
                                                                        .text_size(px(11.0))
                                                                        .cursor_pointer()
                                                                        .hover(|s| {
                                                                            s.bg(c(SURFACE_HOVER))
                                                                        })
                                                                        .on_click(cx.listener(
                                                                            move |this,
                                                                                  _,
                                                                                  window,
                                                                                  cx| {
                                                                                this.research_offset_input
                                                                                    .update(
                                                                                        cx,
                                                                                        |s, cx| {
                                                                                            s.set_value(
                                                                                                format!("0x{off_val:04X}"),
                                                                                                window,
                                                                                                cx,
                                                                                            );
                                                                                        },
                                                                                    );
                                                                                this.research_loaded_byte = None;
                                                                                cx.notify();
                                                                            },
                                                                        ))
                                                                        .child(
                                                                            div()
                                                                                .w(px(74.0))
                                                                                .text_color(c(
                                                                                    TEXT_LAMP,
                                                                                ))
                                                                                .child(format!(
                                                                                    "+0x{:04X}",
                                                                                    d.off
                                                                                )),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .w(px(54.0))
                                                                                .text_color(c(
                                                                                    TEXT_SECONDARY,
                                                                                ))
                                                                                .child(format!(
                                                                                    "{:02X}",
                                                                                    d.before
                                                                                )),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .w(px(54.0))
                                                                                .text_color(c(
                                                                                    STATE_SYNCED,
                                                                                ))
                                                                                .child(format!(
                                                                                    "{:02X}",
                                                                                    d.after
                                                                                )),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .w(px(54.0))
                                                                                .text_color(c(
                                                                                    STATE_WARN,
                                                                                ))
                                                                                .child(format!(
                                                                                    "{:02X}",
                                                                                    d.xor
                                                                                )),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .w(px(110.0))
                                                                                .text_color(c(
                                                                                    TEXT_PRIMARY,
                                                                                ))
                                                                                .child(bits),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex_1()
                                                                                .font_family(
                                                                                    FONT_UI,
                                                                                )
                                                                                .text_color(c(
                                                                                    TEXT_TERTIARY,
                                                                                ))
                                                                                .child(reg),
                                                                        ),
                                                                )
                                                            })
                                                            .collect()
                                                    },
                                                )
                                                .track_scroll(&self.research_diff_scroll)
                                                .size_full(),
                                            )
                                            .vertical_scrollbar(&self.research_diff_scroll),
                                    ),
                            )
                        }),
                ),
            )
            // 區塊 2：任意 Offset 1-byte 讀寫（嚴格須先載入驗證、切換選手或改 Offset 自動作廢）
            .child(
                sb_block(
                    format!(
                        "任意 Offset 1-byte 讀寫（範圍 0x0000..0x{:04X}）",
                        MAX_RAW_WRITE_OFF - 1
                    ),
                    None,
                )
                .child(
                    div()
                        .p(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(c(TEXT_TERTIARY))
                                .child("相對於目前選手物件讀寫單一 byte；寫入前必須先「載入」核對現值，修改 Offset 或切換選手即需重新載入。"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("Offset"),
                                )
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .child(Input::new(&self.research_offset_input).xsmall()),
                                )
                                .child(
                                    sb_btn("btn-res-load-byte", "載入", BtnKind::Default, frozen, true)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let txt = this
                                                .research_offset_input
                                                .read(cx)
                                                .value()
                                                .to_string();
                                            match parse_research_hex(&txt) {
                                                Some(off) if off < MAX_RAW_WRITE_OFF => {
                                                    let req_id = this.next_research_req_id();
                                                    this.research_pending_read = Some((
                                                        req_id,
                                                        ResearchReadKind::SingleByte(off),
                                                    ));
                                                    this.bridge.read_player_bytes(
                                                        req_id,
                                                        addr,
                                                        name_l.clone(),
                                                        off,
                                                        1,
                                                    );
                                                }
                                                _ => {
                                                    this.set_toast(
                                                        format!(
                                                            "Offset 格式錯誤（請輸入 0x0000..0x{:04X}）",
                                                            MAX_RAW_WRITE_OFF - 1
                                                        ),
                                                        true,
                                                    );
                                                }
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(c(TEXT_SECONDARY))
                                        .child("Value (hex)"),
                                )
                                .child(
                                    div()
                                        .w(px(64.0))
                                        .child(Input::new(&self.research_value_input).xsmall()),
                                )
                                .child(
                                    sb_btn(
                                        "btn-res-write-byte",
                                        "寫入 1 byte",
                                        BtnKind::Strong,
                                        frozen || loaded_match.is_none(),
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let Some((_, off, old)) = loaded_match else {
                                            return;
                                        };
                                        match parse_research_hex(&cur_val_txt) {
                                            Some(v) if v <= 0xFF => {
                                                let nv = v as u8;
                                                this.research_loaded_byte = Some((addr, off, nv));
                                                this.dispatch_write(
                                                    format!("raw_{off:04X}"),
                                                    format!("+0x{off:04X}"),
                                                    format!("0x{old:02X}"),
                                                    format!("0x{nv:02X}"),
                                                    PlayerWriteOp::RawByte {
                                                        offset: off,
                                                        val: nv,
                                                    },
                                                    cx,
                                                );
                                            }
                                            _ => {
                                                this.set_toast("請輸入合法 16 進位 00..FF", true);
                                                cx.notify();
                                            }
                                        }
                                    })),
                                )
                                .when_some(loaded_match, |d, (_, off, val)| {
                                    d.child(
                                        div()
                                            .font_family(FONT_HEX)
                                            .text_size(px(11.0))
                                            .text_color(c(STATE_SYNCED))
                                            .child(format!("已載入 +0x{off:04X} = 0x{val:02X}")),
                                    )
                                }),
                        ),
                ),
            )
            .into_any_element()
    }
}

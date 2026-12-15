//! `PeditApp` 根元件：持有全部 UI 狀態、背景事件循環、非同步排程、快捷鍵與主視窗佈局。

use crate::koshien::{RecruitCandidate, RecruitRegionInfo};
mod events;
mod roster_model;
mod sliders;

use crate::diag::diag_log;
use crate::engine::{EngineHandle, LockConfig, ModeSnapshot, ProcessStatus};
use crate::player::{
    load_lib_checked, load_teams, origlib_path, teams_path, LibEntry, Player, SPEED_UI_MAX,
    STAT_UI_MAX,
};
use crate::star::GROWTH_EXP_N;
use crate::ui::bridge::UiBridge;
use crate::ui::theme::*;
use crate::ui::widgets::{sb_btn, tip, BtnKind};
use crate::ui_state::{GrowthDraft, GuardState, ScanState, WriteTracker};
use gpui_kit::{
    actions,
    base::VirtualListScrollHandle,
    component::{
        input::{InputEvent, InputState},
        resizable::{h_resizable, resizable_panel},
        scroll::ScrollableElement as _,
        slider::{SliderEvent, SliderState, SliderValue},
    },
    div, prelude::FluentBuilder as _, px, App, AppContext as _, Context, Entity, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

actions!(
    prospi_pedit,
    [
        FocusSearch,
        RefreshRoster,
        Tab1,
        Tab2,
        Tab3,
        Tab4,
        Tab5,
        PrevCopy,
        NextCopy,
        DismissOverlay,
    ]
);

pub const KEY_CTX: &str = "ProspiPedit";

pub fn bind_app_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-f", FocusSearch, Some(KEY_CTX)),
        KeyBinding::new("f5", RefreshRoster, Some(KEY_CTX)),
        KeyBinding::new("ctrl-1", Tab1, Some(KEY_CTX)),
        KeyBinding::new("ctrl-2", Tab2, Some(KEY_CTX)),
        KeyBinding::new("ctrl-3", Tab3, Some(KEY_CTX)),
        KeyBinding::new("ctrl-4", Tab4, Some(KEY_CTX)),
        KeyBinding::new("ctrl-5", Tab5, Some(KEY_CTX)),
        KeyBinding::new("alt-left", PrevCopy, Some(KEY_CTX)),
        KeyBinding::new("alt-right", NextCopy, Some(KEY_CTX)),
        KeyBinding::new("escape", DismissOverlay, Some(KEY_CTX)),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppMode {
    Koshien,
    StarProtag,
    StarFull,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KoshienView {
    Sorted,
    Raw,
    Recruit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditTab {
    Abilities,
    Fielding,
    Pitches,
    Special,
    Research,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilFilter {
    All,
    Blue,
    Red,
    Gold,
    Violet,
    ActiveOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlinePicker {
    Personality,
    Mood,
    PrimaryPos,
    BattingStyle,
    RecruitRegion,
    PitchId(usize),
    OrigLib(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResearchReadKind {
    Before,
    CompareAfter,
    SingleByte(usize),
}

#[derive(Clone, Debug)]
pub struct ResearchSnapshot {
    pub addr: usize,
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct ResearchDiff {
    pub off: usize,
    pub before: u8,
    pub after: u8,
    pub xor: u8,
}

#[derive(Clone, Debug)]
pub enum RosterRowItem {
    SectionHeader {
        title: String,
        count: usize,
    },
    TeamHeader {
        tid: u8,
        title: String,
        count: usize,
        expanded: bool,
        hint_player: String,
    },
    TeamRenameRow {
        tid: u8,
    },
    PlayerRow {
        index: usize,
        raw_idx: Option<usize>,
        copies: usize,
        is_star: bool,
    },
    CandidateRow {
        cand_idx: usize,
    },
}

pub struct PlayerSliders {
    pub speed: Entity<SliderState>,
    pub stamina: Entity<SliderState>,
    pub stats: [Entity<SliderState>; 8],
    pub growth_target: Entity<SliderState>,
    pub trust: Entity<SliderState>,
    pub energy: Entity<SliderState>,
    pub academic: Entity<SliderState>,
    pub recruit_eval: Entity<SliderState>,
    pub item: Entity<SliderState>,
    pub book: Entity<SliderState>,
    pub defense: Entity<SliderState>,
    pub field: [Entity<SliderState>; 8],
}

pub struct PeditApp {
    pub(crate) bridge: UiBridge,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) started_at: Instant,

    // 行程與模式狀態
    pub(crate) status: ProcessStatus,
    pub(crate) attach_err: String,
    pub(crate) mode_snap: ModeSnapshot,
    pub(crate) mode: AppMode,
    pub(crate) koshien_view: KoshienView,
    pub(crate) active_tab: EditTab,

    // 名冊與搜尋篩選
    pub(crate) players: Vec<Player>,
    pub(crate) growth_owners: HashSet<usize>,
    pub(crate) dup_rep: HashMap<(u8, String), (usize, usize)>,
    pub(crate) only_pitchers: bool,
    pub(crate) merge_dups: bool,
    pub(crate) grade_filter: Option<u8>,
    pub(crate) collapsed_teams: HashSet<u8>,
    pub(crate) teams: HashMap<u8, String>,
    pub(crate) rename_team: Option<u8>,
    pub(crate) roster_rows_cache: Vec<RosterRowItem>,
    pub(crate) roster_scroll: VirtualListScrollHandle,
    pub(crate) research_diff_scroll: VirtualListScrollHandle,

    // 新生招募（栄冠專用，49 區 × 10 候選 + .debug 100%）
    pub(crate) recruit_regions: Vec<RecruitRegionInfo>,
    pub(crate) recruit_region: Option<usize>,
    pub(crate) recruit_candidates: Vec<RecruitCandidate>,
    pub(crate) recruit_rate_100: bool,
    pub(crate) recruit_rate_msg: String,

    // 選中選手與衍生資料
    pub(crate) selected_addr: Option<usize>,
    pub(crate) selected_roster_idx: Option<usize>,
    pub(crate) selected_cand_idx: Option<usize>,
    pub(crate) cur: Option<Player>,
    pub(crate) growth_base: Option<usize>,
    pub(crate) growth_exp: Option<[i32; GROWTH_EXP_N]>,
    pub(crate) speed_thresholds: Option<[i32; 8]>,
    pub(crate) growth_draft: GrowthDraft,
    pub(crate) pending_growth_seq: Option<u64>,

    // 球種庫與球種頁狀態
    pub(crate) origlib: Vec<LibEntry>,
    pub(crate) origlib_path: PathBuf,
    pub(crate) origlib_corrupt: Option<String>,
    pub(crate) cross_dir: bool,
    pub(crate) orig_picker_all_dirs: bool,
    pub(crate) orig_overview_open: bool,

    // 特殊能力頁狀態
    pub(crate) abil_filter: AbilFilter,

    // 能力研究頁狀態
    pub(crate) research_len: usize,
    pub(crate) research_single_bit_only: bool,
    pub(crate) research_next_req: u64,
    pub(crate) research_pending_read: Option<(u64, ResearchReadKind)>,
    pub(crate) research_before: Option<ResearchSnapshot>,
    pub(crate) research_diffs: Vec<ResearchDiff>,
    pub(crate) research_loaded_byte: Option<(usize, usize, u8)>,

    // 背景鎖定狀態（全數穩定恆亮，零閃爍）
    pub(crate) lock_cfg: LockConfig,
    pub(crate) locked_target: Option<(usize, String)>,
    pub(crate) lock_ticks: usize,
    pub(crate) lock_stale: bool,

    // UI 狀態機、浮層與通知
    pub(crate) write_tracker: WriteTracker,
    pub(crate) scan: ScanState,
    pub(crate) guard: GuardState,
    pub(crate) dock_expanded: bool,
    pub(crate) aob_popover_open: bool,
    pub(crate) log_popover_open: bool,
    pub(crate) inline_picker: Option<InlinePicker>,
    pub(crate) toast: Option<(String, bool, Instant)>,

    // 滑桿節流與輸入控制項
    pub(crate) active_drag_slider: Option<&'static str>,
    pub(crate) last_slider_send: HashMap<&'static str, Instant>,
    pub(crate) pending_slider_flush: HashSet<&'static str>,
    pub(crate) sliders: PlayerSliders,
    pub(crate) search_input: Entity<InputState>,
    pub(crate) team_rename_input: Entity<InputState>,
    pub(crate) abil_search_input: Entity<InputState>,
    pub(crate) orig_search_input: Entity<InputState>,
    pub(crate) research_offset_input: Entity<InputState>,
    pub(crate) research_value_input: Entity<InputState>,

    // 背景協程與訂閱保活
    pub(crate) _subscriptions: Vec<Subscription>,
    pub(crate) _tasks: Vec<gpui_kit::Task<()>>,
}

impl Focusable for PeditApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl PeditApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bridge = UiBridge::spawn();
        let wake_rx = bridge.wake_receiver();
        let focus_handle = cx.focus_handle();

        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜尋姓名（支援平/片假名）"));
        let team_rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("輸入隊伍名稱"));
        let abil_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("篩選變體能力名稱…"));
        let orig_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜尋球種名 / 持有者…"));
        let research_offset_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("0x002D");
            s.set_value("0x002D", window, cx);
            s
        });
        let research_value_input = cx.new(|cx| InputState::new(window, cx).placeholder("00"));

        let mk_slider = |min: f32, max: f32, def: f32, cx: &mut Context<Self>| {
            cx.new(|_| {
                SliderState::new()
                    .min(min)
                    .max(max)
                    .step(1.0)
                    .default_value(def)
            })
        };

        let sliders = PlayerSliders {
            speed: mk_slider(80.0, SPEED_UI_MAX as f32, 140.0, cx),
            stamina: mk_slider(0.0, 99.0, 50.0, cx),
            stats: std::array::from_fn(|_| mk_slider(1.0, STAT_UI_MAX as f32, 50.0, cx)),
            growth_target: mk_slider(0.0, 99.0, 99.0, cx),
            trust: mk_slider(0.0, 200.0, 100.0, cx),
            energy: mk_slider(0.0, 500.0, 250.0, cx),
            academic: mk_slider(25.0, 75.0, 50.0, cx),
            recruit_eval: mk_slider(0.0, 511.0, 0.0, cx),
            item: mk_slider(0.0, 9.0, 0.0, cx),
            book: mk_slider(0.0, 9.0, 0.0, cx),
            defense: mk_slider(0.0, 99.0, 50.0, cx),
            field: std::array::from_fn(|_| mk_slider(0.0, 99.0, 0.0, cx)),
        };

        let mut subs = Vec::new();

        // 搜尋與輸入框事件
        subs.push(cx.subscribe(&search_input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.rebuild_roster_rows(cx);
                cx.notify();
            }
        }));
        subs.push(cx.subscribe(&team_rename_input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.commit_team_rename(cx);
            }
        }));
        subs.push(cx.subscribe(&abil_search_input, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));
        subs.push(cx.subscribe(&orig_search_input, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));
        subs.push(cx.subscribe(&research_offset_input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                // 修改 offset 輸入框立即作廢舊載入值，防錯寫
                this.research_loaded_byte = None;
                cx.notify();
            }
        }));
        subs.push(cx.subscribe(&research_value_input, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));

        // 滑桿事件（Change 即時反映畫面 + 80ms 節流送出；Release 立即送出最終值）
        let bind_slider = |subs: &mut Vec<Subscription>,
                           ent: &Entity<SliderState>,
                           key: &'static str,
                           handler: fn(&mut PeditApp, f32, bool, &mut Context<PeditApp>),
                           cx: &mut Context<Self>| {
            subs.push(cx.subscribe(ent, move |this, _, ev: &SliderEvent, cx| match ev {
                SliderEvent::Change(SliderValue::Single(v)) => {
                    this.active_drag_slider = Some(key);
                    handler(this, *v, false, cx);
                }
                SliderEvent::Release(SliderValue::Single(v)) => {
                    if this.active_drag_slider == Some(key) {
                        this.active_drag_slider = None;
                    }
                    handler(this, *v, true, cx);
                }
                _ => {}
            }));
        };

        bind_slider(&mut subs, &sliders.speed, "speed", Self::on_slider_speed, cx);
        bind_slider(
            &mut subs,
            &sliders.stamina,
            "stamina",
            Self::on_slider_stamina,
            cx,
        );
        bind_slider(
            &mut subs,
            &sliders.growth_target,
            "growth_target",
            Self::on_slider_growth_target,
            cx,
        );
        bind_slider(&mut subs, &sliders.trust, "trust", Self::on_slider_trust, cx);
        bind_slider(
            &mut subs,
            &sliders.energy,
            "energy",
            Self::on_slider_energy,
            cx,
        );
        bind_slider(
            &mut subs,
            &sliders.academic,
            "academic",
            Self::on_slider_academic,
            cx,
        );
        bind_slider(
            &mut subs,
            &sliders.recruit_eval,
            "recruit_eval",
            Self::on_slider_recruit_eval,
            cx,
        );
        bind_slider(&mut subs, &sliders.item, "item", Self::on_slider_item, cx);
        bind_slider(&mut subs, &sliders.book, "book", Self::on_slider_book, cx);
        bind_slider(
            &mut subs,
            &sliders.defense,
            "defense",
            Self::on_slider_defense,
            cx,
        );

        const STAT_KEYS: [&str; 8] = [
            "stat_0", "stat_1", "stat_2", "stat_3", "stat_4", "stat_5", "stat_6", "stat_7",
        ];
        const FIELD_KEYS: [&str; 8] = [
            "field_0", "field_1", "field_2", "field_3", "field_4", "field_5", "field_6", "field_7",
        ];

        for i in 0..8 {
            let sk = STAT_KEYS[i];
            subs.push(cx.subscribe(&sliders.stats[i], move |this, _, ev: &SliderEvent, cx| {
                match ev {
                    SliderEvent::Change(SliderValue::Single(v)) => {
                        this.active_drag_slider = Some(sk);
                        this.on_slider_stat(i, sk, *v, false, cx);
                    }
                    SliderEvent::Release(SliderValue::Single(v)) => {
                        if this.active_drag_slider == Some(sk) {
                            this.active_drag_slider = None;
                        }
                        this.on_slider_stat(i, sk, *v, true, cx);
                    }
                    _ => {}
                }
            }));

            let fk = FIELD_KEYS[i];
            subs.push(cx.subscribe(&sliders.field[i], move |this, _, ev: &SliderEvent, cx| {
                match ev {
                    SliderEvent::Change(SliderValue::Single(v)) => {
                        this.active_drag_slider = Some(fk);
                        this.on_slider_field(i, fk, *v, false, cx);
                    }
                    SliderEvent::Release(SliderValue::Single(v)) => {
                        if this.active_drag_slider == Some(fk) {
                            this.active_drag_slider = None;
                        }
                        this.on_slider_field(i, fk, *v, true, cx);
                    }
                    _ => {}
                }
            }));
        }

        // 事件喚醒協程（零輪詢，每次批次最多排空 64 筆）
        let event_task = cx.spawn_in(window, async move |this, cx| {
            while wake_rx.recv().await.is_ok() {
                loop {
                    let more = this
                        .update_in(cx, |app, window, cx| {
                            let batch = app.bridge.drain_events(64);
                            let count = batch.len();
                            for ev in batch {
                                app.handle_engine_event(ev, window, cx);
                            }
                            if count > 0 {
                                cx.notify();
                            }
                            count == 64
                        })
                        .unwrap_or(false);
                    if !more {
                        break;
                    }
                }
            }
        });

        // 僅於前景活躍頁視圖才觸發的週期任務（斷線／明星模式零無謂背景查詢）
        let timer_task = cx.spawn_in(window, async move |this, cx| {
            let mut tick_sec: u64 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(1))
                    .await;
                tick_sec = tick_sec.wrapping_add(1);
                let alive = this
                    .update_in(cx, |app, _window, cx| {
                        app.on_periodic_tick(tick_sec, cx);
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        });

        let lp = origlib_path();
        let (origlib, origlib_corrupt) = match load_lib_checked(&lp) {
            Ok(v) => {
                diag_log("boot", format!("origlib 載入完成 count={}", v.len()));
                (v, None)
            }
            Err(e) => {
                diag_log("boot", format!("origlib 載入失敗：{e}"));
                (Vec::new(), Some(e))
            }
        };
        let teams = load_teams(&teams_path());
        window.focus(&focus_handle, cx);

        // 啟動時立即向背景 Worker 發出附加與初始名單載入
        bridge.attach();
        bridge.query_mode_snapshot();
        bridge.load_koshien_roster(false);

        let initial_toast = origlib_corrupt
            .as_ref()
            .map(|e| (format!("球種庫讀取異常（已停用寫回以防覆蓋）：{e}"), true, Instant::now()));

        Self {
            bridge,
            focus_handle,
            started_at: Instant::now(),
            status: ProcessStatus::default(),
            attach_err: String::new(),
            mode_snap: ModeSnapshot::default(),
            mode: AppMode::Koshien,
            koshien_view: KoshienView::Sorted,
            active_tab: EditTab::Abilities,
            players: Vec::new(),
            growth_owners: HashSet::new(),
            dup_rep: HashMap::new(),
            only_pitchers: false,
            merge_dups: true,
            grade_filter: None,
            collapsed_teams: HashSet::new(),
            teams,
            rename_team: None,
            roster_rows_cache: Vec::new(),
            roster_scroll: VirtualListScrollHandle::new(),
            research_diff_scroll: VirtualListScrollHandle::new(),
            recruit_regions: Vec::new(),
            recruit_region: None,
            recruit_candidates: Vec::new(),
            recruit_rate_100: false,
            recruit_rate_msg: String::new(),
            selected_addr: None,
            selected_roster_idx: None,
            selected_cand_idx: None,
            cur: None,
            growth_base: None,
            growth_exp: None,
            speed_thresholds: None,
            growth_draft: GrowthDraft::default(),
            pending_growth_seq: None,
            origlib,
            origlib_path: lp,
            origlib_corrupt,
            cross_dir: false,
            orig_picker_all_dirs: false,
            orig_overview_open: false,
            abil_filter: AbilFilter::All,
            research_len: 0x2000,
            research_single_bit_only: true,
            research_next_req: 0,
            research_pending_read: None,
            research_before: None,
            research_diffs: Vec::new(),
            research_loaded_byte: None,
            lock_cfg: LockConfig::default(),
            locked_target: None,
            lock_ticks: 0,
            lock_stale: false,
            write_tracker: WriteTracker::new(),
            scan: ScanState::default(),
            guard: GuardState::new(),
            dock_expanded: false,
            aob_popover_open: false,
            log_popover_open: false,
            inline_picker: None,
            toast: initial_toast,
            active_drag_slider: None,
            last_slider_send: HashMap::new(),
            pending_slider_flush: HashSet::new(),
            sliders,
            search_input,
            team_rename_input,
            abil_search_input,
            orig_search_input,
            research_offset_input,
            research_value_input,
            _subscriptions: subs,
            _tasks: vec![event_task, timer_task],
        }
    }

    pub fn shutdown_handle(&self) -> Arc<Mutex<Option<EngineHandle>>> {
        self.bridge.shutdown_handle()
    }

    pub(crate) fn elapsed_stamp(&self) -> String {
        let s = self.started_at.elapsed().as_secs();
        format!("+{:02}:{:02}", (s / 60) % 100, s % 60)
    }

    pub(crate) fn is_candidate_mode(&self) -> bool {
        self.mode == AppMode::Koshien
            && self.koshien_view == KoshienView::Recruit
            && self.selected_cand_idx.is_some()
    }

    pub(crate) fn should_sync_growth(&self) -> bool {
        !self.is_candidate_mode()
    }

    pub(crate) fn can_sync_cur_from_poll(&self) -> bool {
        self.write_tracker.pending_count() == 0
            && self.active_drag_slider.is_none()
            && self.pending_slider_flush.is_empty()
    }

    pub(crate) fn next_research_req_id(&mut self) -> u64 {
        self.research_next_req = self.research_next_req.wrapping_add(1).max(1);
        self.research_next_req
    }

    pub(crate) fn set_toast(&mut self, msg: impl Into<String>, is_err: bool) {
        self.toast = Some((msg.into(), is_err, Instant::now()));
    }

    // ── 快捷鍵處理

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input.update(cx, |s, cx| s.focus(window, cx));
    }

    fn on_refresh_roster(&mut self, _: &RefreshRoster, _w: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(true, cx);
    }

    fn set_tab(&mut self, tab: EditTab, cx: &mut Context<Self>) {
        if tab == EditTab::Pitches && self.is_candidate_mode() {
            return;
        }
        self.active_tab = tab;
        self.inline_picker = None;
        cx.notify();
    }

    fn on_dismiss_overlay(&mut self, _: &DismissOverlay, _w: &mut Window, cx: &mut Context<Self>) {
        self.aob_popover_open = false;
        self.log_popover_open = false;
        self.inline_picker = None;
        if self.rename_team.take().is_some() {
            self.rebuild_roster_rows(cx);
        }
        self.guard.pending_l2 = None;
        cx.notify();
    }

    // ── 主視窗渲染殼層

    fn render_tabbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_cand = self.is_candidate_mode();
        let tab_btn = |id: &'static str,
                       label: &'static str,
                       tab: EditTab,
                       muted: bool,
                       cx: &mut Context<Self>| {
            let active = self.active_tab == tab;
            div()
                .id(id)
                .h(px(H_TABBAR))
                .px(px(14.0))
                .flex()
                .items_center()
                .gap(px(5.0))
                .border_b_2()
                .border_color(if active {
                    c(TEXT_LAMP)
                } else {
                    c(SURFACE_PANEL).opacity(0.0)
                })
                .bg(if active {
                    c(SURFACE_BASE)
                } else {
                    c(SURFACE_PANEL)
                })
                .font_family(FONT_UI)
                .text_size(px(13.0))
                .font_weight(if active {
                    gpui_kit::FontWeight::BOLD
                } else {
                    gpui_kit::FontWeight::NORMAL
                })
                .text_color(if active {
                    c(TEXT_LAMP)
                } else if muted {
                    c(TEXT_TERTIARY)
                } else {
                    c(TEXT_SECONDARY)
                })
                .cursor_pointer()
                .hover(|s| s.text_color(c(TEXT_PRIMARY)).bg(c(SURFACE_RAISED)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_tab(tab, cx);
                }))
                .child(label)
        };

        div()
            .h(px(H_TABBAR))
            .w_full()
            .bg(c(SURFACE_PANEL))
            .border_b_1()
            .border_color(c(LINE_RULE))
            .px(px(12.0))
            .flex()
            .items_center()
            .justify_between()
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(tab_btn("tab-abilities", "基本能力", EditTab::Abilities, false, cx))
                    .child(tab_btn("tab-fielding", "守備・球路", EditTab::Fielding, false, cx))
                    .when(!is_cand, |d| {
                        d.child(tab_btn("tab-pitches", "球種", EditTab::Pitches, false, cx))
                    })
                    .child(tab_btn("tab-special", "特殊能力", EditTab::Special, false, cx)),
            )
            .child(tab_btn("tab-research", "研究 ⌗", EditTab::Research, true, cx))
    }

    fn render_editor_area(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.cur.is_none() {
            let has_attach_err = !self.status.attached
                && !self.attach_err.is_empty()
                && !self.attach_err.starts_with("找不到行程");
            return div()
                .flex_1()
                .h_full()
                .bg(c(SURFACE_VOID))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .px(px(24.0))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(15.0))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(c(TEXT_SECONDARY))
                        .child(if has_attach_err {
                            "無法附加遊戲行程"
                        } else {
                            "請從左側名冊選擇一位選手"
                        }),
                )
                .child(
                    div()
                        .max_w(px(560.0))
                        .font_family(FONT_UI)
                        .text_size(px(12.0))
                        .text_color(if has_attach_err {
                            c(STATE_DANGER)
                        } else {
                            c(TEXT_TERTIARY)
                        })
                        .child(if has_attach_err {
                            self.attach_err.clone()
                        } else if !self.status.attached {
                            "尚未附加遊戲行程：啟動 eBaseball PRO SPIRIT 後點擊上方「重新附加」".to_string()
                        } else if self.mode == AppMode::Koshien {
                            "栄冠模式會自動偵測部員名單；亦可切換「新生招募」檢視 49 區候選人".to_string()
                        } else {
                            "所有修改即時寫入記憶體並同步鎖定目標；Ctrl+F 可快速搜尋選手".to_string()
                        }),
                )
                .when(has_attach_err, |d| {
                    d.child(
                        div()
                            .pt(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                sb_btn("btn-empty-reattach", "重新附加", BtnKind::Primary, false, true)
                                    .on_click(cx.listener(|this, _, _, cx| this.reattach(cx))),
                            )
                            .child(
                                sb_btn(
                                    "btn-empty-copy-log",
                                    "複製診斷 Log",
                                    BtnKind::Default,
                                    false,
                                    true,
                                )
                                .tooltip(tip(
                                    "複製完整診斷紀錄（含權限、OpenProcess 錯誤碼與探針，對應 pedit.log）",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| this.copy_diag_log(cx))),
                            ),
                    )
                })
                .into_any_element();
        }

        let tab_body = match self.active_tab {
            EditTab::Abilities => self.render_tab_abilities(window, cx).into_any_element(),
            EditTab::Fielding => self.render_tab_fielding(window, cx).into_any_element(),
            EditTab::Pitches => self.render_tab_pitches(window, cx).into_any_element(),
            EditTab::Special => self.render_tab_special(window, cx).into_any_element(),
            EditTab::Research => self.render_tab_research(window, cx).into_any_element(),
        };

        div()
            .flex_1()
            .h_full()
            .min_w_0()
            .bg(c(SURFACE_VOID))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.render_masthead(cx))
            .child(self.render_tabbar(cx))
            .child(
                div()
                    .id("editor-body-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p(px(14.0))
                    .overflow_y_scrollbar()
                    .child(tab_body),
            )
            .into_any_element()
    }
}

impl Render for PeditApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let roster_panel = self.render_roster(window, cx);
        let editor_panel = self.render_editor_area(window, cx);

        div()
            .id("prospi-pedit-root")
            .key_context(KEY_CTX)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_refresh_roster))
            .on_action(cx.listener(|this, _: &Tab1, _, cx| this.set_tab(EditTab::Abilities, cx)))
            .on_action(cx.listener(|this, _: &Tab2, _, cx| this.set_tab(EditTab::Fielding, cx)))
            .on_action(cx.listener(|this, _: &Tab3, _, cx| this.set_tab(EditTab::Pitches, cx)))
            .on_action(cx.listener(|this, _: &Tab4, _, cx| this.set_tab(EditTab::Special, cx)))
            .on_action(cx.listener(|this, _: &Tab5, _, cx| this.set_tab(EditTab::Research, cx)))
            .on_action(cx.listener(|this, _: &PrevCopy, window, cx| this.step_copy(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NextCopy, window, cx| this.step_copy(1, window, cx)))
            .on_action(cx.listener(Self::on_dismiss_overlay))
            .relative()
            .size_full()
            .bg(c(SURFACE_VOID))
            .text_color(c(TEXT_PRIMARY))
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.render_topbar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(
                        h_resizable("main-split")
                            .child(
                                resizable_panel()
                                    .size(px(W_ROSTER_DEFAULT))
                                    .size_range(px(W_ROSTER_MIN)..px(W_ROSTER_MAX))
                                    .fixed()
                                    .child(roster_panel),
                            )
                            .child(resizable_panel().child(editor_panel)),
                    ),
            )
            .child(self.render_dock(cx))
            // 浮層：AOB 解析摘要 Popover
            .when(self.aob_popover_open, |d| {
                d.child(self.render_aob_popover(cx))
            })
            // 浮層：最近 20 筆寫入紀錄 Popover
            .when(self.log_popover_open, |d| {
                d.child(self.render_write_log_popover(cx))
            })
            // 浮層：L2 未觀察等級特能確認彈窗
            .when(self.guard.pending_l2.is_some(), |d| {
                d.child(self.render_l2_confirm_modal(cx))
            })
    }
}

//! 背景 Worker 執行緒實作：行程附加、非阻塞掃描、選手寫入驗證與 0.3s 鎖定迴圈。

use super::protocol::*;
use crate::core::aob::{aob_cache_clear, resolve_globals, ResolvedGlobals};
use crate::core::diag::{diag_log, flush_diag_log};
use crate::core::koshien::{
    clear_koshien_roster_use_limits, clear_koshien_use_limits, clear_negative_roster_cache,
    koshien_item_obj, koshien_modeobj, koshien_pracbuff_days, koshien_roster_cancellable,
    koshien_roster_fast, recruit_available_regions, recruit_candidates, roster_cache_clear,
    set_koshien_items, set_koshien_pracbuff, set_shared_items, shared_items_addr,
    validated_koshien_roster_fast, write_koshien_roster_academic, write_koshien_roster_mood,
    RecruitRatePatchState, KOSHIEN_PRACBUFF_DAYS, SHARED_ITEM_MAX,
};
use crate::core::player::{
    abil_crash_vals, abil_illegal_vals, abil_is_graded, abil_val_causes_crash, abil_val_is_safe,
    clear_rec, clear_recs_for_slot_checked, find_rec_index, max_abil_grades, read_name, sane_name,
    scan_players_cancellable, write_abil_nibble, write_academic, write_ball,
    write_batting_aggression, write_batting_style, write_catcher, write_pack,
    write_plate_discipline, write_player_talent, write_popularity, write_pos, write_rec,
    write_stat, write_zone, Player, ABIL_BYTES, BALL_EMPTY, BALL_MAX_ID, BALL_ORIGINAL, N_BALL,
    N_REC, OFF_ABIL2, OFF_BALL, OFF_BOOK, OFF_DEF, OFF_ENERGY, OFF_GRADE, OFF_ITEM, OFF_MOOD,
    OFF_PERSONALITY, OFF_RECRUIT_EVAL, OFF_STATS, OFF_TRUST, PLAYER_READ, REC,
};
use crate::core::process::{plausible_heap, Proc};
use crate::core::star::{
    apply_growth_result, clear_star_item_uses, find_growth_structs_hot_or_full_cancellable,
    growth_exp_array, growth_struct_for, raise_growth_extra, read_speed_thresholds, set_ball_exp,
    set_field_exp, set_growth_exp, set_growth_exp_native_caps, set_growth_target, star_live_growth,
    star_owner_addr, star_use_array, write_ball_synced, write_ball_synced_partial,
    write_def_synced, write_field_synced, write_pack_synced, write_stat_synced, GROWTH_EXP_MAX,
    GROWTH_FROM_PLAYER,
};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub(super) struct EventSink {
    pub(super) tx: Sender<EngineEvent>,
    pub(super) notifier: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl EventSink {
    fn emit(&self, ev: EngineEvent) {
        match ev {
            EngineEvent::Error(ref msg) => diag_log("error", msg),
            EngineEvent::BulkActionDone {
                ok: false,
                ref message,
                ..
            } => diag_log("bulk", message),
            _ => {}
        }
        if self.tx.send(ev).is_ok() {
            if let Some(ref cb) = self.notifier {
                let _ = catch_unwind(AssertUnwindSafe(|| cb()));
            }
        }
    }
}

/// RAII 守衛：保證 `scan_busy` 歸零；若掃描執行緒 panic，主動回報 `EngineEvent::Error`。
struct BusyGuard {
    busy: Arc<AtomicBool>,
    sink: EventSink,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.busy.store(false, Ordering::Release);
        if thread::panicking() {
            self.sink
                .emit(EngineEvent::Error("背景掃描執行緒發生未預期錯誤並已中止".into()));
        }
    }
}

struct WorkerState {
    proc: Option<Proc>,
    resolved: Option<ResolvedGlobals>,
    recruit_patch: RecruitRatePatchState,
    lock_cfg: LockConfig,
    lock_target: Option<LockTarget>,
    lock_ticks: usize,
    tick_interval: Duration,
    last_tick: Instant,
    scan_busy: Arc<AtomicBool>,
    session_gen: Arc<AtomicU64>,
    active_scan_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    active_scan_joins: Arc<Mutex<Vec<JoinHandle<()>>>>,
    last_koshien_count: Option<usize>,
}

impl WorkerState {
    fn new(
        session_gen: Arc<AtomicU64>,
        active_scan_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
        active_scan_joins: Arc<Mutex<Vec<JoinHandle<()>>>>,
    ) -> Self {
        Self {
            proc: None,
            resolved: None,
            recruit_patch: RecruitRatePatchState::default(),
            lock_cfg: LockConfig::default(),
            lock_target: None,
            lock_ticks: 0,
            tick_interval: Duration::from_millis(DEFAULT_LOCK_TICK_MS),
            last_tick: Instant::now(),
            scan_busy: Arc::new(AtomicBool::new(false)),
            session_gen,
            active_scan_cancel,
            active_scan_joins,
            last_koshien_count: None,
        }
    }

    fn emit_lock_target(&self, sink: &EventSink) {
        let target = self
            .lock_target
            .as_ref()
            .map(|t| (t.addr, t.name.clone()));
        sink.emit(EngineEvent::LockTargetChanged { target });
    }

    /// 若本 instance 曾修改 `.debug` 招募表且原行程仍存活，立刻還原並通知 UI。
    fn restore_recruit_patch_if_active(&mut self, sink: &EventSink) {
        let Some(p) = self.proc.as_ref() else {
            if self.recruit_patch.active_pid().is_some() {
                self.recruit_patch.clear_for_dead_proc();
                sink.emit(EngineEvent::RecruitRateState {
                    enabled: false,
                    pid: None,
                    message: "遊戲行程已結束，招募機率狀態已清除".into(),
                });
            }
            return;
        };
        if !self.recruit_patch.is_active_for(p.pid) {
            return;
        }
        if !p.is_alive() {
            self.recruit_patch.clear_for_dead_proc();
            sink.emit(EngineEvent::RecruitRateState {
                enabled: false,
                pid: None,
                message: "遊戲行程已結束，招募機率狀態已清除".into(),
            });
            return;
        }
        match self.recruit_patch.restore(p) {
            Ok(true) => {
                diag_log("recruit", format!("已自動還原招募機率原始資料表 pid={}", p.pid));
                sink.emit(EngineEvent::RecruitRateState {
                    enabled: false,
                    pid: None,
                    message: "已自動還原招募機率原始資料表".into(),
                });
            }
            Ok(false) => {}
            Err(e) => sink.emit(EngineEvent::Error(e)),
        }
    }

    fn cancel_active_scan(&self) {
        if let Ok(g) = self.active_scan_cancel.lock() {
            if let Some(ref c) = *g {
                c.store(true, Ordering::Release);
            }
        }
    }

    fn bump_session(&self) {
        self.session_gen.fetch_add(1, Ordering::AcqRel);
        self.cancel_active_scan();
    }

    fn status(&self) -> ProcessStatus {
        match &self.proc {
            Some(p) => ProcessStatus {
                attached: true,
                pid: Some(p.pid),
                base: p.base,
                module_size: p.size,
                resolved: self.resolved.as_ref().map(ResolvedSummary::from_resolved),
            },
            None => ProcessStatus::default(),
        }
    }

    /// 確認行程存活；若斷線或換 PID 重連，清除舊鎖定目標、推進世代並發送 `EngineEvent::Status`。
    fn ensure_attached(&mut self, force_reattach: bool, sink: &EventSink) -> Result<(), String> {
        if !force_reattach && self.proc.as_ref().is_some_and(Proc::is_alive) {
            return Ok(());
        }
        let prev_pid = self.proc.as_ref().map(|p| p.pid);
        // 釋放舊 Proc 之前，若原行程仍存活且曾改寫 .debug 招募表，務必先還原
        self.restore_recruit_patch_if_active(sink);
        self.proc = None;
        self.resolved = None;
        aob_cache_clear();
        roster_cache_clear();
        match Proc::attach() {
            Ok(p) => {
                let r = resolve_globals(&p);
                let new_pid = Some(p.pid);
                if prev_pid != new_pid {
                    // 遊戲重開換 PID：清除舊存檔／舊行程的鎖定目標；僅在從既有 PID 切換時推進世代
                    // （避免首次 None -> Some(pid) 懶載入意外取消併發中的 ScanAllPlayers）
                    let had_target = self.lock_target.take().is_some();
                    if had_target {
                        self.emit_lock_target(sink);
                    }
                    if prev_pid.is_some() {
                        self.bump_session();
                    }
                }
                let adopted_patch = self.recruit_patch.detect_existing_patch(&p);
                let adopted_pid = p.pid;
                if force_reattach || prev_pid != new_pid {
                    log_resolved_globals(p.pid, &r);
                }
                self.resolved = Some(r);
                self.proc = Some(p);
                self.last_koshien_count = None;
                if force_reattach || prev_pid != new_pid {
                    sink.emit(EngineEvent::Status(self.status()));
                }
                if adopted_patch {
                    diag_log("recruit", format!("接管既有招募 100% 狀態 pid={adopted_pid}"));
                    sink.emit(EngineEvent::RecruitRateState {
                        enabled: true,
                        pid: Some(adopted_pid),
                        message: "偵測到先前遺留的招募 100% 狀態，已接管追蹤（關閉修改器將自動恢復）".into(),
                    });
                }
                Ok(())
            }
            Err(e) => {
                if let Some(old_pid) = prev_pid {
                    diag_log("attach", format!("原本的遊戲行程已斷線 old_pid={old_pid}"));
                    if self.lock_target.take().is_some() {
                        self.emit_lock_target(sink);
                    }
                    self.last_koshien_count = None;
                    self.bump_session();
                    sink.emit(EngineEvent::Status(self.status()));
                }
                Err(e)
            }
        }
    }

    fn apply_lock_tick(&mut self, sink: &EventSink) {
        if !self.lock_cfg.any_on() {
            return;
        }
        if self.ensure_attached(false, sink).is_err() {
            return;
        }
        let Some(p) = self.proc.as_ref() else {
            return;
        };
        if self.lock_cfg.koshien_items {
            set_koshien_items(p, 99);
        }
        if self.lock_cfg.koshien_limit {
            clear_koshien_use_limits(p);
        }
        if self.lock_cfg.koshien_prac {
            set_koshien_pracbuff(p, KOSHIEN_PRACBUFF_DAYS);
        }
        if self.lock_cfg.shared_items {
            set_shared_items(p, SHARED_ITEM_MAX);
        }
        if self.lock_cfg.star_items {
            clear_star_item_uses(p);
        }
        let mut lock_stale = false;
        if self.lock_cfg.lock_player {
            if let Some(ref t) = self.lock_target {
                let live = read_name(p, t.addr);
                if t.name.is_empty()
                    || live != t.name
                    || !plausible_heap(t.addr)
                    || p.range_overlaps_module(t.addr, PLAYER_READ)
                {
                    lock_stale = true;
                } else {
                    write_pack(p, t.addr, t.speed, t.stamina, t.pack_hi);
                    p.write(t.addr + OFF_STATS, &t.stats);
                    p.write(t.addr + OFF_DEF, &[t.defense]);
                    if abil_crash_vals(&t.abil).is_empty() {
                        p.write(t.addr + OFF_ABIL2, &t.abil);
                    }
                    if self.lock_cfg.lock_balls && lock_balls_valid(&t.balls) {
                        p.write(t.addr + OFF_BALL, &t.balls);
                    }
                }
            }
        }
        self.lock_ticks = self.lock_ticks.wrapping_add(1);
        sink.emit(EngineEvent::LockTick {
            ticks: self.lock_ticks,
            lock_stale,
        });
    }
}

/// 偵測清單中具有成長結構（`+0xB014`）的選手位址（同時 O(1) 檢查 `star_live_growth`，不漏單份主角）。
fn detect_growth_owners(p: &Proc, players: &[Player]) -> Vec<usize> {
    let mut owners = Vec::new();
    if let Some(g) = star_live_growth(p) {
        if let Some(protag_addr) = g.checked_sub(GROWTH_FROM_PLAYER) {
            if players.iter().any(|pl| pl.addr == protag_addr) {
                owners.push(protag_addr);
            }
        }
    }
    let mut groups: HashMap<(u8, &str), Vec<usize>> = HashMap::new();
    for pl in players {
        groups
            .entry((pl.team, pl.name.as_str()))
            .or_default()
            .push(pl.addr);
    }
    for addrs in groups.values() {
        if addrs.len() > 1 || players.len() <= 32 {
            for &addr in addrs {
                if growth_struct_for(p, addr).is_some() {
                    owners.push(addr);
                }
            }
        }
    }
    owners.sort_unstable();
    owners.dedup();
    owners
}

fn log_resolved_globals(pid: u32, r: &ResolvedGlobals) {
    let sum = ResolvedSummary::from_resolved(r);
    let fmt_rva = |opt: Option<usize>| {
        opt.map(|v| format!("{v:#x}"))
            .unwrap_or_else(|| "none".to_string())
    };
    let tag = |from_aob: bool| if from_aob { "AOB" } else { "保底" };
    diag_log(
        "aob",
        format!(
            "pid={pid} koshien={}({}) shared={}({}) star_root={} star_use={}({}) recruit_base={} recruit_bonus={}({})",
            fmt_rva(sum.koshien_static_rva),
            tag(sum.koshien_from_aob),
            fmt_rva(sum.shared_items_rva),
            tag(sum.shared_from_aob),
            fmt_rva(sum.star_root_rva),
            fmt_rva(sum.star_use_ptr_rva),
            tag(sum.star_from_aob),
            fmt_rva(sum.recruit_rate_base_rva),
            fmt_rva(sum.recruit_rate_bonus_rva),
            tag(sum.recruit_rate_from_aob),
        ),
    );
}

pub(super) fn worker_loop(
    rx: Receiver<EngineCommand>,
    sink: EventSink,
    session_gen: Arc<AtomicU64>,
    active_scan_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    active_scan_joins: Arc<Mutex<Vec<JoinHandle<()>>>>,
) {
    let mut st = WorkerState::new(session_gen, active_scan_cancel, active_scan_joins);
    loop {
        let wait = if st.lock_cfg.any_on() {
            st.tick_interval
                .saturating_sub(st.last_tick.elapsed())
                .max(Duration::from_millis(10))
        } else {
            Duration::from_millis(250)
        };

        match rx.recv_timeout(wait) {
            Ok(EngineCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                st.bump_session();
                let _ = catch_unwind(AssertUnwindSafe(|| st.restore_recruit_patch_if_active(&sink)));
                flush_diag_log();
                sink.emit(EngineEvent::ShutdownAck);
                break;
            }
            Ok(cmd) => {
                let res = catch_unwind(AssertUnwindSafe(|| handle_command(&mut st, cmd, &sink)));
                if res.is_err() {
                    sink.emit(EngineEvent::Error("背景指令執行發生未預期 panic，已攔截".into()));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        if st.lock_cfg.any_on() && st.last_tick.elapsed() >= st.tick_interval {
            let res = catch_unwind(AssertUnwindSafe(|| st.apply_lock_tick(&sink)));
            if res.is_err() {
                sink.emit(EngineEvent::Error("背景鎖定迴圈發生未預期 panic，已攔截".into()));
            }
            st.last_tick = Instant::now();
        }
    }
}

fn verify_player_target(
    p: &Proc,
    addr: usize,
    expected_name: Option<&str>,
    require_explicit_name: bool,
) -> Result<(), String> {
    if !plausible_heap(addr) || p.range_overlaps_module(addr, PLAYER_READ) {
        return Err(format!("選手位址不合法或落入主模組區間：{addr:#x}"));
    }
    let live = read_name(p, addr);
    match expected_name {
        Some(want) => {
            if want.is_empty() || !sane_name(&live) || live != want {
                return Err(format!(
                    "選手位址已失效（預期 {want}，現讀 {live}），已拒絕操作"
                ));
            }
        }
        None => {
            if require_explicit_name {
                return Err("此操作要求明確提供 expected_name 以核對目標身分".into());
            }
            if !sane_name(&live) {
                return Err(format!(
                    "目標位址 {addr:#x} 讀不出合法選手姓名（{live}），已拒絕操作"
                ));
            }
        }
    }
    Ok(())
}

fn spawn_bg_scan<F>(st: &WorkerState, name: &str, sink: &EventSink, f: F)
where
    F: FnOnce(Arc<AtomicBool>, u64, Arc<AtomicU64>, BusyGuard) + Send + 'static,
{
    if st.scan_busy.swap(true, Ordering::AcqRel) {
        sink.emit(EngineEvent::Error("已有掃描任務正在進行中".into()));
        return;
    }
    let scan_cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut g) = st.active_scan_cancel.lock() {
        *g = Some(scan_cancel.clone());
    }
    let gen_snap = st.session_gen.load(Ordering::Acquire);
    let gen_arc = st.session_gen.clone();
    let guard = BusyGuard {
        busy: st.scan_busy.clone(),
        sink: sink.clone(),
    };
    let res = thread::Builder::new()
        .name(name.into())
        .spawn(move || f(scan_cancel, gen_snap, gen_arc, guard));
    match res {
        Ok(jh) => {
            if let Ok(mut g) = st.active_scan_joins.lock() {
                g.retain(|h| !h.is_finished());
                g.push(jh);
            }
        }
        Err(e) => {
            st.scan_busy.store(false, Ordering::Release);
            sink.emit(EngineEvent::Error(format!("無法啟動掃描執行緒 {name}：{e}")));
        }
    }
}

fn handle_command(st: &mut WorkerState, cmd: EngineCommand, sink: &EventSink) {
    match cmd {
        EngineCommand::Attach => {
            st.bump_session();
            if let Err(e) = st.ensure_attached(true, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
            }
        }
        EngineCommand::Detach => {
            st.bump_session();
            st.restore_recruit_patch_if_active(sink);
            st.lock_cfg = LockConfig::default();
            if st.lock_target.take().is_some() {
                st.emit_lock_target(sink);
            }
            st.proc = None;
            st.resolved = None;
            sink.emit(EngineEvent::Status(st.status()));
        }
        EngineCommand::CancelScan => {
            st.cancel_active_scan();
        }
        EngineCommand::QueryStatus => {
            if let Some(dead_pid) = st.proc.as_ref().filter(|p| !p.is_alive()).map(|p| p.pid) {
                diag_log("attach", format!("QueryStatus 偵測遊戲行程已結束 pid={dead_pid}"));
                st.restore_recruit_patch_if_active(sink);
                st.proc = None;
                st.resolved = None;
                st.last_koshien_count = None;
                if st.lock_target.take().is_some() {
                    st.emit_lock_target(sink);
                }
                st.bump_session();
            }
            sink.emit(EngineEvent::Status(st.status()));
        }
        EngineCommand::QueryModeSnapshot => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let snap = ModeSnapshot {
                koshien_active: koshien_modeobj(p) != 0,
                koshien_item_obj_found: koshien_item_obj(p).is_some(),
                koshien_pracbuff_days: koshien_pracbuff_days(p),
                shared_items_found: shared_items_addr(p).is_some(),
                star_active: star_owner_addr(p).is_some(),
                star_use_found: star_use_array(p).is_some(),
            };
            sink.emit(EngineEvent::ModeSnapshot(snap));
        }
        EngineCommand::ClearCaches => {
            aob_cache_clear();
            roster_cache_clear();
            if let Some(dead_pid) = st.proc.as_ref().filter(|p| !p.is_alive()).map(|p| p.pid) {
                diag_log("attach", format!("ClearCaches 偵測遊戲行程已結束 pid={dead_pid}"));
                st.restore_recruit_patch_if_active(sink);
                st.proc = None;
                st.resolved = None;
                st.last_koshien_count = None;
                if st.lock_target.take().is_some() {
                    st.emit_lock_target(sink);
                }
                st.bump_session();
            } else if let Some(p) = st.proc.as_ref() {
                st.resolved = Some(resolve_globals(p));
            }
            sink.emit(EngineEvent::Status(st.status()));
        }
        EngineCommand::SetLockConfig(cfg) => {
            st.lock_cfg = cfg;
        }
        EngineCommand::SetLockTarget(t) => {
            if let Some(ref target) = t {
                let bad = abil_crash_vals(&target.abil);
                if !bad.is_empty() {
                    sink.emit(EngineEvent::Error(format!(
                        "拒絕鎖定含必當機特殊能力值的快照：{bad:?}"
                    )));
                    return;
                }
                if !lock_balls_valid(&target.balls) {
                    sink.emit(EngineEvent::Error(
                        "拒絕鎖定含非法球種編碼的快照（需為 36 bytes 且各格符合作業範圍）".into(),
                    ));
                    return;
                }
            }
            st.lock_target = t;
            st.emit_lock_target(sink);
        }
        EngineCommand::LockPlayerLive {
            addr,
            expected_name,
        } => {
            if expected_name.is_empty() {
                sink.emit(EngineEvent::Error(
                    "LockPlayerLive 必須提供非空 expected_name".into(),
                ));
                return;
            }
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            if !plausible_heap(addr) || p.range_overlaps_module(addr, PLAYER_READ) {
                sink.emit(EngineEvent::Error(format!(
                    "選手位址不合法或落入主模組區間：{addr:#x}"
                )));
                return;
            }
            // 單次快照讀取並於同一份資料上核對姓名、特能與球種，徹底消除雙讀 TOCTOU
            match Player::load(p, addr) {
                Some(pl) => {
                    if pl.name != expected_name {
                        sink.emit(EngineEvent::Error(format!(
                            "選手位址已失效（預期 {expected_name}，現讀 {}），已拒絕鎖定",
                            pl.name
                        )));
                        return;
                    }
                    let bad = abil_crash_vals(&pl.abil);
                    if !bad.is_empty() {
                        sink.emit(EngineEvent::Error(format!(
                            "目標選手目前含非法特能值 {bad:?}，已拒絕鎖定"
                        )));
                        return;
                    }
                    let target = LockTarget::from_player(&pl);
                    if !lock_balls_valid(&target.balls) {
                        sink.emit(EngineEvent::Error(
                            "目標選手球種編碼異常，已拒絕鎖定".into(),
                        ));
                        return;
                    }
                    st.lock_target = Some(target);
                    st.emit_lock_target(sink);
                    let growth_base = growth_struct_for(p, addr);
                    let growth_exp = growth_base.and_then(|g| growth_exp_array(p, g));
                    let speed_thresholds = growth_base.and_then(|g| read_speed_thresholds(p, g));
                    sink.emit(EngineEvent::PlayerLoaded {
                        player: pl,
                        growth_base,
                        growth_exp,
                        speed_thresholds,
                    });
                }
                None => sink.emit(EngineEvent::Error(format!("讀取鎖定目標 {addr:#x} 失敗"))),
            }
        }
        EngineCommand::SetTickIntervalMs(ms) => {
            st.tick_interval = Duration::from_millis(ms.max(50));
        }
        EngineCommand::LoadKoshienRoster { allow_full_scan } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let fast = koshien_roster_fast(p);
            if !fast.is_empty() || !allow_full_scan {
                let players: Vec<Player> = fast.iter().filter_map(|&o| Player::load(p, o)).collect();
                let growth_owners = detect_growth_owners(p, &players);
                if st.last_koshien_count != Some(players.len()) {
                    diag_log(
                        "koshien",
                        format!(
                            "快速名單載入 count={} (raw_objs={}, growth_owners={})",
                            players.len(),
                            fast.len(),
                            growth_owners.len()
                        ),
                    );
                    st.last_koshien_count = Some(players.len());
                }
                sink.emit(EngineEvent::KoshienRosterLoaded {
                    players,
                    growth_owners,
                });
                return;
            }
            let (target_pid, target_base, target_size) = (p.pid, p.base, p.size);
            diag_log("koshien", "快速名單為空，啟動背景全掃");
            clear_negative_roster_cache(target_pid);
            let sink2 = sink.clone();
            spawn_bg_scan(
                st,
                "prospi-koshien-scan",
                sink,
                move |cancel, gen_snap, gen_arc, guard| {
                    let result = Proc::reopen_pid(target_pid, target_base, target_size).map(|p2| {
                        let objs = koshien_roster_cancellable(&p2, &cancel);
                        let players: Vec<Player> =
                            objs.iter().filter_map(|&o| Player::load(&p2, o)).collect();
                        let growth_owners = detect_growth_owners(&p2, &players);
                        (players, growth_owners)
                    });
                    // 先釋放 scan_busy，再發事件，避免 UI 收到事件立即重掃被誤判忙碌
                    drop(guard);
                    if cancel.load(Ordering::Acquire)
                        || gen_arc.load(Ordering::Acquire) != gen_snap
                    {
                        diag_log("koshien", "背景名單掃描已取消");
                        sink2.emit(EngineEvent::ScanCancelled);
                        return;
                    }
                    match result {
                        Ok((players, growth_owners)) => {
                            diag_log(
                                "koshien",
                                format!(
                                    "背景名單掃描完成 count={} (growth_owners={})",
                                    players.len(),
                                    growth_owners.len()
                                ),
                            );
                            sink2.emit(EngineEvent::KoshienRosterLoaded {
                                players,
                                growth_owners,
                            });
                        }
                        Err(e) => sink2.emit(EngineEvent::AttachFailed(e)),
                    }
                },
            );
        }
        EngineCommand::LoadRecruitRegions => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let regions = if koshien_roster_fast(p).is_empty() {
                Vec::new()
            } else {
                recruit_available_regions(p)
            };
            sink.emit(EngineEvent::RecruitRegionsLoaded { regions });
        }
        EngineCommand::LoadRecruitCandidates { region } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let candidates = if koshien_roster_fast(p).is_empty() {
                Vec::new()
            } else {
                recruit_candidates(p, region)
            };
            sink.emit(EngineEvent::RecruitCandidatesLoaded { region, candidates });
        }
        EngineCommand::SyncPlayers { targets } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let mut synced = Vec::with_capacity(targets.len());
            for (addr, expected_name) in targets {
                if !plausible_heap(addr) || p.range_overlaps_module(addr, PLAYER_READ) {
                    continue;
                }
                if let Some(pl) = Player::load(p, addr) {
                    if pl.addr == addr && pl.name == expected_name {
                        synced.push(pl);
                    }
                }
            }
            sink.emit(EngineEvent::PlayersSynced { players: synced });
        }
        EngineCommand::SetRecruitRate100 { enable } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            if enable {
                match st.recruit_patch.enable(p) {
                    Ok(()) => {
                        diag_log("recruit", format!("已啟用招募機率 100% pid={}", p.pid));
                        sink.emit(EngineEvent::RecruitRateState {
                            enabled: true,
                            pid: Some(p.pid),
                            message: "已啟用招募機率 100%（tier 1–5 必中，關閉修改器將自動還原）".into(),
                        });
                    }
                    Err(e) => {
                        sink.emit(EngineEvent::RecruitRateState {
                            enabled: st.recruit_patch.is_active_for(p.pid),
                            pid: st.recruit_patch.active_pid(),
                            message: e.clone(),
                        });
                        sink.emit(EngineEvent::Error(e));
                    }
                }
            } else {
                match st.recruit_patch.restore(p) {
                    Ok(restored) => {
                        diag_log(
                            "recruit",
                            format!("停用招募機率 100% pid={} restored={restored}", p.pid),
                        );
                        sink.emit(EngineEvent::RecruitRateState {
                            enabled: false,
                            pid: None,
                            message: if restored {
                                "已恢復遊戲原始招募機率表".into()
                            } else {
                                "招募機率原本即為遊戲原始值".into()
                            },
                        });
                    }
                    Err(e) => {
                        sink.emit(EngineEvent::RecruitRateState {
                            enabled: st.recruit_patch.is_active_for(p.pid),
                            pid: st.recruit_patch.active_pid(),
                            message: e.clone(),
                        });
                        sink.emit(EngineEvent::Error(e));
                    }
                }
            }
        }
        EngineCommand::ResetRecruitRatePatch => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            match st.recruit_patch.restore(p) {
                Ok(restored) => {
                    diag_log(
                        "recruit",
                        format!("手動恢復招募機率 pid={} restored={restored}", p.pid),
                    );
                    sink.emit(EngineEvent::RecruitRateState {
                        enabled: false,
                        pid: None,
                        message: if restored {
                            "已恢復遊戲原始招募機率表".into()
                        } else {
                            "目前無本次修改器套用的招募機率變更".into()
                        },
                    });
                }
                Err(e) => sink.emit(EngineEvent::Error(e)),
            }
        }
        EngineCommand::LoadStarProtagonist => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            if let Some(g) = star_live_growth(p) {
                if let Some(pl_addr) = g.checked_sub(GROWTH_FROM_PLAYER) {
                    if let Some(pl) = Player::load(p, pl_addr) {
                        diag_log("scan", "明星主角快速定位命中 count=1");
                        sink.emit(EngineEvent::StarProtagonistLoaded {
                            players: vec![pl],
                            growth_bases: vec![g],
                        });
                        return;
                    }
                }
            }
            let (target_pid, target_base, target_size) = (p.pid, p.base, p.size);
            diag_log("scan", "明星主角快速定位未命中，啟動背景掃描");
            let sink2 = sink.clone();
            spawn_bg_scan(
                st,
                "prospi-star-scan",
                sink,
                move |cancel, gen_snap, gen_arc, guard| {
                    let result = Proc::reopen_pid(target_pid, target_base, target_size).map(|p2| {
                        let mut players = Vec::new();
                        let mut growth_bases = Vec::new();
                        for g in find_growth_structs_hot_or_full_cancellable(&p2, &cancel) {
                            if cancel.load(Ordering::Acquire) {
                                break;
                            }
                            if let Some(addr) = g.checked_sub(GROWTH_FROM_PLAYER) {
                                if let Some(pl) = Player::load(&p2, addr) {
                                    if sane_name(&pl.name)
                                        && !players.iter().any(|x: &Player| {
                                            x.team == pl.team
                                                && x.name == pl.name
                                                && x.stats == pl.stats
                                                && x.speed == pl.speed
                                                && x.stamina == pl.stamina
                                        })
                                    {
                                        players.push(pl);
                                        growth_bases.push(g);
                                    }
                                }
                            }
                        }
                        (players, growth_bases)
                    });
                    drop(guard);
                    if cancel.load(Ordering::Acquire)
                        || gen_arc.load(Ordering::Acquire) != gen_snap
                    {
                        diag_log("scan", "明星主角背景掃描已取消");
                        sink2.emit(EngineEvent::ScanCancelled);
                        return;
                    }
                    match result {
                        Ok((players, growth_bases)) => {
                            diag_log("scan", format!("明星主角背景掃描完成 count={}", players.len()));
                            sink2.emit(EngineEvent::StarProtagonistLoaded {
                                players,
                                growth_bases,
                            });
                        }
                        Err(e) => sink2.emit(EngineEvent::AttachFailed(e)),
                    }
                },
            );
        }
        EngineCommand::ScanAllPlayers => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let (target_pid, target_base, target_size) = (p.pid, p.base, p.size);
            diag_log("scan", "啟動明星全記憶體掃描");
            let sink2 = sink.clone();
            spawn_bg_scan(
                st,
                "prospi-player-scan",
                sink,
                move |cancel, gen_snap, gen_arc, guard| {
                    let result = Proc::reopen_pid(target_pid, target_base, target_size).map(|p2| {
                        let s_prog = sink2.clone();
                        let c_prog = cancel.clone();
                        let g_prog = gen_arc.clone();
                        let players = scan_players_cancellable(&p2, &cancel, move |done_mb, total_mb| {
                            if !c_prog.load(Ordering::Acquire)
                                && g_prog.load(Ordering::Acquire) == gen_snap
                            {
                                s_prog.emit(EngineEvent::ScanProgress { done_mb, total_mb });
                            }
                        });
                        if cancel.load(Ordering::Acquire) {
                            return (Vec::new(), Vec::new());
                        }
                        let growth_owners = detect_growth_owners(&p2, &players);
                        (players, growth_owners)
                    });
                    drop(guard);
                    if cancel.load(Ordering::Acquire)
                        || gen_arc.load(Ordering::Acquire) != gen_snap
                    {
                        diag_log("scan", "明星全記憶體掃描已取消");
                        sink2.emit(EngineEvent::ScanCancelled);
                        return;
                    }
                    match result {
                        Ok((players, growth_owners)) => {
                            diag_log(
                                "scan",
                                format!(
                                    "明星全記憶體掃描完成 count={} (growth_owners={})",
                                    players.len(),
                                    growth_owners.len()
                                ),
                            );
                            sink2.emit(EngineEvent::ScanCompleted {
                                players,
                                growth_owners,
                            });
                        }
                        Err(e) => sink2.emit(EngineEvent::AttachFailed(e)),
                    }
                },
            );
        }
        EngineCommand::ReloadPlayer {
            addr,
            expected_name,
        } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            if let Err(e) = verify_player_target(p, addr, expected_name.as_deref(), false) {
                sink.emit(EngineEvent::PlayerReloadFailed {
                    addr,
                    error: e.clone(),
                });
                sink.emit(EngineEvent::Error(e));
                return;
            }
            match Player::load(p, addr) {
                Some(player) if sane_name(&player.name) => {
                    let growth_base = growth_struct_for(p, addr);
                    let growth_exp = growth_base.and_then(|g| growth_exp_array(p, g));
                    let speed_thresholds = growth_base.and_then(|g| read_speed_thresholds(p, g));
                    sink.emit(EngineEvent::PlayerLoaded {
                        player,
                        growth_base,
                        growth_exp,
                        speed_thresholds,
                    });
                }
                _ => {
                    let e = format!("讀取選手 {addr:#x} 失敗或姓名不合法");
                    sink.emit(EngineEvent::PlayerReloadFailed {
                        addr,
                        error: e.clone(),
                    });
                    sink.emit(EngineEvent::Error(e));
                }
            }
        }
        EngineCommand::ReadPlayerBytes {
            req_id,
            addr,
            expected_name,
            offset,
            len,
        } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            if let Err(e) = verify_player_target(p, addr, expected_name.as_deref(), false) {
                sink.emit(EngineEvent::Error(e));
                return;
            }
            if len == 0 || offset.saturating_add(len) > MAX_RESEARCH_LEN {
                sink.emit(EngineEvent::Error(format!(
                    "讀取範圍越界（offset={offset:#x}, len={len:#x}，上限 {MAX_RESEARCH_LEN:#x}）"
                )));
                return;
            }
            let Some(target) = addr.checked_add(offset) else {
                sink.emit(EngineEvent::Error("位址加總溢位".into()));
                return;
            };
            if target.checked_add(len).is_none() || p.range_overlaps_module(target, len) {
                sink.emit(EngineEvent::Error("拒絕讀取與主模組重疊之位址範圍".into()));
                return;
            }
            match p.read(target, len) {
                Some(data) if data.len() == len => {
                    sink.emit(EngineEvent::PlayerBytesRead {
                        req_id,
                        addr,
                        offset,
                        data,
                    });
                }
                Some(data) => sink.emit(EngineEvent::Error(format!(
                    "讀取記憶體 {target:#x} 發生短讀（取得 {:#x}/{len:#x} bytes）",
                    data.len()
                ))),
                None => sink.emit(EngineEvent::Error(format!(
                    "讀取記憶體 {target:#x} ({len:#x} bytes) 失敗"
                ))),
            }
        }
        EngineCommand::WritePlayer {
            seq,
            addr,
            expected_name,
            op,
        } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::PlayerWriteFailed {
                    seq,
                    addr,
                    error: e.clone(),
                });
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let require_explicit = matches!(op, PlayerWriteOp::RawByte { .. });
            if let Err(e) =
                verify_player_target(p, addr, expected_name.as_deref(), require_explicit)
            {
                sink.emit(EngineEvent::PlayerWriteFailed {
                    seq,
                    addr,
                    error: e.clone(),
                });
                sink.emit(EngineEvent::Error(e));
                return;
            }
            match execute_player_write(p, addr, op) {
                Ok(detail) => {
                    let player = Player::load(p, addr);
                    let growth_base = growth_struct_for(p, addr);
                    let growth_exp = growth_base.and_then(|g| growth_exp_array(p, g));
                    let speed_thresholds = growth_base.and_then(|g| read_speed_thresholds(p, g));
                    // 同步更新鎖定目標：僅在位址＋姓名吻合時更新；若寫後重讀失敗則作廢舊鎖定避免下一個 tick 回滾
                    if let Some(ref locked) = st.lock_target {
                        if locked.addr == addr {
                            match &player {
                                Some(pl) if pl.name == locked.name => {
                                    st.lock_target = Some(LockTarget::from_player(pl));
                                }
                                _ => {
                                    st.lock_target = None;
                                    st.emit_lock_target(sink);
                                }
                            }
                        }
                    }
                    sink.emit(EngineEvent::PlayerWriteApplied {
                        seq,
                        addr,
                        player,
                        growth_base,
                        growth_exp,
                        speed_thresholds,
                        detail,
                    });
                }
                Err(e) => {
                    sink.emit(EngineEvent::PlayerWriteFailed {
                        seq,
                        addr,
                        error: e.clone(),
                    });
                    sink.emit(EngineEvent::Error(e));
                }
            }
        }
        EngineCommand::SetKoshienAllMood { mood } => {
            if mood > 3 {
                sink.emit(EngineEvent::BulkActionDone {
                    ok: false,
                    message: format!("情緒值無效：{mood}（合法值 0..=3）"),
                    affected: 0,
                });
                return;
            }
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            match validated_koshien_roster_fast(p) {
                Ok(roster) => {
                    let n = write_koshien_roster_mood(p, &roster, mood);
                    let ok = n > 0 && n == roster.len();
                    sink.emit(EngineEvent::BulkActionDone {
                        ok,
                        message: format!("栄冠全隊情緒已設為 {mood}（{n}/{} 人）", roster.len()),
                        affected: n,
                    });
                }
                Err(e) => sink.emit(EngineEvent::BulkActionDone {
                    ok: false,
                    message: e,
                    affected: 0,
                }),
            }
        }
        EngineCommand::SetKoshienAllAcademic { val } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            match validated_koshien_roster_fast(p) {
                Ok(roster) => {
                    let clamped = val.clamp(25, 75);
                    let n = write_koshien_roster_academic(p, &roster, clamped);
                    let ok = n > 0 && n == roster.len();
                    sink.emit(EngineEvent::BulkActionDone {
                        ok,
                        message: format!("栄冠全隊學力已設為 {clamped}（{n}/{} 人）", roster.len()),
                        affected: n,
                    });
                }
                Err(e) => sink.emit(EngineEvent::BulkActionDone {
                    ok: false,
                    message: e,
                    affected: 0,
                }),
            }
        }
        EngineCommand::SetKoshienItemsOnce { val } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let clamped = val.min(9999);
            let ok = set_koshien_items(p, clamped);
            sink.emit(EngineEvent::BulkActionDone {
                ok,
                message: if ok {
                    format!("栄冠道具已全部設為 {clamped}")
                } else {
                    "無法寫入栄冠道具（可能不在栄冠模式）".into()
                },
                affected: usize::from(ok),
            });
        }
        EngineCommand::SetKoshienPracBuffOnce { days } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let clamped = days.clamp(-1, 30_000);
            let ok = set_koshien_pracbuff(p, clamped);
            sink.emit(EngineEvent::BulkActionDone {
                ok,
                message: if ok {
                    format!("練習效果提升天數已設為 {clamped}")
                } else {
                    "無法寫入練習天數（可能不在栄冠模式）".into()
                },
                affected: usize::from(ok),
            });
        }
        EngineCommand::ClearKoshienUseLimitsOnce => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            match validated_koshien_roster_fast(p) {
                Ok(roster) => {
                    let n = clear_koshien_roster_use_limits(p, &roster);
                    let ok = n > 0 && n == roster.len();
                    sink.emit(EngineEvent::BulkActionDone {
                        ok,
                        message: format!(
                            "已清零栄冠全員道具／書籍使用次數（{n}/{} 人）",
                            roster.len()
                        ),
                        affected: n,
                    });
                }
                Err(e) => sink.emit(EngineEvent::BulkActionDone {
                    ok: false,
                    message: e,
                    affected: 0,
                }),
            }
        }
        EngineCommand::SetSharedItemsOnce { val } => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let clamped = val.min(SHARED_ITEM_MAX);
            let ok = set_shared_items(p, clamped);
            sink.emit(EngineEvent::BulkActionDone {
                ok,
                message: if ok {
                    format!("共用道具 49 格已設為 {clamped}")
                } else {
                    "找不到共用道具表".into()
                },
                affected: usize::from(ok),
            });
        }
        EngineCommand::ClearStarItemUsesOnce => {
            if let Err(e) = st.ensure_attached(false, sink) {
                sink.emit(EngineEvent::AttachFailed(e));
                return;
            }
            let Some(p) = st.proc.as_ref() else { return };
            let ok = clear_star_item_uses(p);
            sink.emit(EngineEvent::BulkActionDone {
                ok,
                message: if ok {
                    "明星選手道具使用次數已清零".into()
                } else {
                    "找不到明星選手道具使用次數陣列（可能不在明星模式）".into()
                },
                affected: usize::from(ok),
            });
        }
        EngineCommand::Shutdown => {}
    }
}

fn execute_player_write(p: &Proc, addr: usize, op: PlayerWriteOp) -> Result<String, String> {
    let mut detail = String::from("寫入成功");
    let ok = match op {
        PlayerWriteOp::Stat {
            idx,
            val,
            sync_growth,
        } => {
            if idx >= 8 {
                return Err(format!("能力索引越界：{idx}"));
            }
            if sync_growth {
                write_stat_synced(p, addr, idx, val)
            } else {
                write_stat(p, addr, idx, val)
            }
        }
        PlayerWriteOp::Pack {
            speed,
            stamina,
            pack_hi,
            sync_growth,
        } => {
            if sync_growth {
                write_pack_synced(p, addr, speed, stamina, pack_hi)
            } else {
                write_pack(p, addr, speed, stamina, pack_hi)
            }
        }
        PlayerWriteOp::Defense { val, sync_growth } => {
            if sync_growth {
                write_def_synced(p, addr, val)
            } else {
                p.write(addr + OFF_DEF, &[val])
            }
        }
        PlayerWriteOp::Field {
            idx,
            val,
            sync_growth,
        } => {
            if idx >= 8 {
                return Err(format!("野手守位索引越界：{idx}"));
            }
            if sync_growth {
                write_field_synced(p, addr, idx, val)
            } else {
                p.write(addr + 0x18 + idx, &[val])
            }
        }
        PlayerWriteOp::Ball {
            slot,
            ball,
            sync_growth,
        } => {
            if slot >= N_BALL {
                return Err(format!("球種 slot 越界：{slot}"));
            }
            if ball.id != BALL_EMPTY && ball.id > BALL_MAX_ID {
                return Err(format!("無效的球種 ID：{}", ball.id));
            }
            let prev_id = addr
                .checked_add(OFF_BALL + slot * 3)
                .and_then(|a| p.try_u8_at(a));
            let ok = if sync_growth {
                write_ball_synced(p, addr, slot, &ball)
            } else {
                write_ball(p, addr, slot, &ball)
            };
            // 若從原創球種（ID 36）改回一般球種或空球種，自動清除該槽孤兒原創記錄
            if ok && prev_id == Some(BALL_ORIGINAL) && ball.id != BALL_ORIGINAL {
                let _ = clear_recs_for_slot_checked(p, addr, slot);
            }
            ok
        }
        PlayerWriteOp::BatchBalls { mode, sync_growth } => {
            let Some(pl) = Player::load(p, addr) else {
                return Err("無法讀取選手目前球種清單".into());
            };
            let mut attempted = 0usize;
            let mut succeeded = 0usize;
            for (slot, orig) in pl.balls.iter().enumerate() {
                if orig.id == BALL_EMPTY {
                    continue;
                }
                let mut nb = orig.clone();
                match mode {
                    BatchBallOp::AllMaxPowerControl => {
                        nb.power = 7;
                        nb.control = 7;
                    }
                    BatchBallOp::AllMaxMove => {
                        if slot % 6 == 5 {
                            continue;
                        }
                        nb.move_ = 7;
                    }
                }
                attempted += 1;
                let w = if sync_growth {
                    match mode {
                        BatchBallOp::AllMaxPowerControl => {
                            write_ball_synced_partial(p, addr, slot, &nb, true, false)
                        }
                        BatchBallOp::AllMaxMove => {
                            write_ball_synced_partial(p, addr, slot, &nb, false, true)
                        }
                    }
                } else {
                    write_ball(p, addr, slot, &nb)
                };
                if w {
                    succeeded += 1;
                }
            }
            if attempted > 0 && succeeded < attempted {
                return Err(format!("批量球種寫入部分失敗（{succeeded}/{attempted}）"));
            }
            detail = format!("已批量更新 {succeeded} 顆球種");
            true
        }
        PlayerWriteOp::ApplyOrigRec { slot, raw } => {
            if slot >= N_BALL {
                return Err(format!("球種 slot 越界：{slot}"));
            }
            if raw.len() != REC {
                return Err(format!(
                    "原創球種記錄長度錯誤：預期 {REC} bytes，實際 {}",
                    raw.len()
                ));
            }
            let Some(idx) = find_rec_index(p, addr, slot) else {
                return Err("原創球種 12 筆記錄格已滿或無法讀取".into());
            };
            detail = format!("原創球種記錄已寫入格 #{idx}（slot {slot}）");
            write_rec(p, addr, idx, &raw, slot)
        }
        PlayerWriteOp::ClearOrigRecForSlot { slot } => {
            let cleared = clear_recs_for_slot_checked(p, addr, slot)?;
            detail = format!("已清除 slot {slot} 的 {cleared} 筆原創球種記錄");
            true
        }
        PlayerWriteOp::OrigRec { idx, raw, slot } => {
            if idx >= N_REC || slot >= N_BALL {
                return Err(format!("原創記錄索引或 slot 越界：idx={idx}, slot={slot}"));
            }
            if raw.len() != REC {
                return Err(format!(
                    "原創球種記錄長度錯誤：預期 {REC} bytes，實際 {}",
                    raw.len()
                ));
            }
            write_rec(p, addr, idx, &raw, slot)
        }
        PlayerWriteOp::ClearOrigRec { idx } => {
            if idx >= N_REC {
                return Err(format!("原創記錄索引越界：{idx}"));
            }
            clear_rec(p, addr, idx)
        }
        PlayerWriteOp::AbilNibble {
            nibble,
            val,
            allow_unseen,
        } => {
            if abil_val_causes_crash(nibble, val) {
                return Err(format!("拒絕寫入必當機特殊能力值 n{nibble}={val:#x}"));
            }
            let seen = abil_val_is_safe(nibble, val);
            // L2 拒寫嚴格僅套用於等級特能 (n0..n10)；變體特能 (n11..n27) 允許自由獨立切換並保留非阻擋提示
            if !seen && abil_is_graded(nibble) && !allow_unseen {
                return Err(format!("拒絕寫入未觀察等級特殊能力值 n{nibble}={val:#x}"));
            }
            if !seen {
                detail = format!("已寫入 n{nibble}={val:#x}（⚠ 非標準樣本組合）");
            }
            write_abil_nibble(p, addr, nibble, val)
        }
        PlayerWriteOp::AbilBytes {
            bytes,
            allow_unseen,
        } => {
            let crash = abil_crash_vals(&bytes);
            if !crash.is_empty() {
                return Err(format!("拒絕寫入必當機特殊能力值：{crash:?}"));
            }
            let unseen = abil_illegal_vals(&bytes);
            let unseen_graded: Vec<(usize, u8)> = unseen
                .iter()
                .copied()
                .filter(|&(n, _)| abil_is_graded(n))
                .collect();
            if !unseen_graded.is_empty() && !allow_unseen {
                return Err(format!(
                    "拒絕寫入未觀察等級特殊能力組合：{unseen_graded:?}"
                ));
            }
            if !unseen.is_empty() {
                detail = format!("已寫入特殊能力（⚠ 含 {} 格非標準樣本組合）", unseen.len());
            }
            p.write(addr + OFF_ABIL2, &bytes)
        }
        PlayerWriteOp::MaxAbilGrades => match max_abil_grades(p, addr) {
            Some(n) => {
                detail = format!("特能等級已拉滿（改了 {n} 格）");
                true
            }
            None => false,
        },
        PlayerWriteOp::Catcher { val } => write_catcher(p, addr, val),
        PlayerWriteOp::BattingAggression { grade } => write_batting_aggression(p, addr, grade),
        PlayerWriteOp::PlateDiscipline { grade } => write_plate_discipline(p, addr, grade),
        PlayerWriteOp::Popularity { on } => write_popularity(p, addr, on),
        PlayerWriteOp::BattingStyle { style } => write_batting_style(p, addr, style),
        PlayerWriteOp::Zone { zone } => write_zone(p, addr, &zone),
        PlayerWriteOp::Pos { pos } => write_pos(p, addr, pos),
        PlayerWriteOp::Grade { grade } => {
            if !(1..=3).contains(&grade) {
                return Err(format!("栄冠年級無效：{grade}（合法值 1..=3）"));
            }
            p.write(addr + OFF_GRADE, &[grade])
        }
        PlayerWriteOp::Trust { val } => p.write(addr + OFF_TRUST, &[val.min(200)]),
        PlayerWriteOp::Personality { val } => p.write(addr + OFF_PERSONALITY, &[val.min(7)]),
        PlayerWriteOp::Mood { val } => p.write(addr + OFF_MOOD, &[val.min(3)]),
        PlayerWriteOp::Energy { val } => p.write(addr + OFF_ENERGY, &val.min(500).to_le_bytes()),
        PlayerWriteOp::Academic { val } => write_academic(p, addr, val),
        PlayerWriteOp::Talent { on } => write_player_talent(p, addr, on),
        PlayerWriteOp::RecruitEval { val } => {
            p.write(addr + OFF_RECRUIT_EVAL, &val.min(511).to_le_bytes())
        }
        PlayerWriteOp::Item { item } => p.write(addr + OFF_ITEM, &[item]),
        PlayerWriteOp::Book { book } => p.write(addr + OFF_BOOK, &[book]),
        PlayerWriteOp::ItemBook { item, book } => p.write(addr + OFF_ITEM, &[item, book]),
        PlayerWriteOp::GrowthTarget { target } => {
            let Some(g) = growth_struct_for(p, addr) else {
                return Err("此選手沒有對應的明星成長結構 (+0xB014)".into());
            };
            set_growth_target(p, g, target)
        }
        PlayerWriteOp::SetGrowthExp { val } => {
            let Some(g) = growth_struct_for(p, addr) else {
                return Err("此選手沒有對應的明星成長結構 (+0xB014)".into());
            };
            set_growth_exp(p, g, val.clamp(0, GROWTH_EXP_MAX))
        }
        PlayerWriteOp::SetGrowthExpNativeCaps => {
            let Some(g) = growth_struct_for(p, addr) else {
                return Err("此選手沒有對應的明星成長結構 (+0xB014)".into());
            };
            detail = "已依原生上限填滿 10 格成長經驗值（一般 72600 / 球速 223600）".into();
            set_growth_exp_native_caps(p, g)
        }
        PlayerWriteOp::RaiseFieldAndBallExp => {
            let Some(g) = growth_struct_for(p, addr) else {
                return Err("此選手沒有對應的明星成長結構 (+0xB014)".into());
            };
            let ok_f = set_field_exp(p, g);
            let raised = raise_growth_extra(p, g);
            detail = format!("野手守備經驗值已灌滿，並提升 {raised} 格既有球種經驗值至 51000");
            ok_f
        }
        PlayerWriteOp::SetBallExp { slot } => {
            if slot >= N_BALL {
                return Err(format!("球種 slot 越界：{slot}"));
            }
            let Some(ball_off) = addr.checked_add(OFF_BALL + slot * 3) else {
                return Err("球種位址加總溢位".into());
            };
            match p.try_u8_at(ball_off) {
                Some(id) if id != BALL_EMPTY && id <= BALL_MAX_ID => {}
                Some(BALL_EMPTY) => {
                    return Err(format!(
                        "拒絕為空球種格 slot {slot} 寫入成長經驗值（空球種寫入 EXP 會導致遊戲崩潰）"
                    ));
                }
                Some(id) => {
                    return Err(format!(
                        "球種格 slot {slot} 含有無效球種 ID ({id})，已拒絕寫入 EXP"
                    ));
                }
                None => {
                    return Err(format!("無法讀取球種格 slot {slot}，已拒絕寫入 EXP"));
                }
            }
            let Some(g) = growth_struct_for(p, addr) else {
                return Err("此選手沒有對應的明星成長結構 (+0xB014)".into());
            };
            set_ball_exp(p, g, slot)
        }
        PlayerWriteOp::ApplyGrowthResultOnly => apply_growth_result(p, addr),
        PlayerWriteOp::GrowthMaxAll => {
            let Some(g) = growth_struct_for(p, addr) else {
                return Err("此選手沒有對應的明星成長結構 (+0xB014)".into());
            };
            let ok1 = set_growth_exp_native_caps(p, g);
            let ok2 = set_field_exp(p, g);
            let raised = raise_growth_extra(p, g);
            let ok3 = apply_growth_result(p, addr);
            detail = format!(
                "明星成長已依原生上限灌滿（能力 72600 / 球速 223600 / 球種 51000，額外提升 {raised} 格）"
            );
            ok1 && ok2 && ok3
        }
        PlayerWriteOp::RawByte { offset, val } => {
            if offset >= MAX_RAW_WRITE_OFF {
                return Err(format!(
                    "研究寫入偏移越界：{offset:#x}（上限 {:#x}）",
                    MAX_RAW_WRITE_OFF - 1
                ));
            }
            if (OFF_ABIL2..OFF_ABIL2 + ABIL_BYTES).contains(&offset) {
                let lo_nib = (offset - OFF_ABIL2) * 2;
                if abil_val_causes_crash(lo_nib, val & 0xF)
                    || abil_val_causes_crash(lo_nib + 1, (val >> 4) & 0xF)
                {
                    return Err(format!(
                        "拒絕於特殊能力區 +{offset:#06x} 寫入必當機值 {val:#04x}"
                    ));
                }
            }
            let Some(target) = addr.checked_add(offset) else {
                return Err("研究寫入位址溢位".into());
            };
            if p.range_overlaps_module(target, 1) {
                return Err("拒絕以研究寫入修改主模組區段".into());
            }
            p.write(target, &[val])
        }
    };

    if ok {
        Ok(detail)
    } else {
        Err("記憶體寫入失敗".into())
    }
}

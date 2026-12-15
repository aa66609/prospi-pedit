//! 背景引擎事件處理、週期排程、寫入派發與 L3／剪貼簿工具。

use super::{AppMode, KoshienView, PeditApp};
use crate::engine::{EngineEvent, PlayerWriteOp};
use crate::player::{merge_recs_into_lib, origlib_save_path, save_lib, Player};
use crate::star::GROWTH_FROM_PLAYER;
use crate::ui_state::L3ClickResult;
use gpui_kit::{ClipboardItem, Context, Window};
use std::collections::HashMap;
use std::time::{Duration, Instant};

impl PeditApp {
    fn sync_cur_preserving_identity(&mut self, fresh: Player, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ref prev) = self.cur {
            if prev.addr != fresh.addr || prev.name != fresh.name {
                self.guard.pending_l2 = None;
            }
        }
        self.cur = Some(fresh);
        self.sync_sliders_from_cur(window, cx);
    }

    // ── 背景週期排程（僅在對應活躍視圖執行）

    pub(super) fn on_periodic_tick(&mut self, tick_sec: u64, cx: &mut Context<Self>) {
        let now = Instant::now();
        let mut dirty_ui = self.guard.prune_expired_l3(now);
        if let Some((_, _, at)) = self.toast {
            if now.saturating_duration_since(at) >= Duration::from_secs(5) {
                self.toast = None;
                dirty_ui = true;
            }
        }

        if !self.status.attached || self.scan.is_busy() {
            cx.notify();
            return;
        }
        if self.mode != AppMode::Koshien {
            // 明星模式：每 5 秒輕量查模式快照（供底部 Dock 顯示可用性），不做任何掃描
            if tick_sec.is_multiple_of(5) {
                self.bridge.query_mode_snapshot();
            }
            if dirty_ui {
                cx.notify();
            }
            return;
        }

        if self.koshien_view == KoshienView::Recruit {
            if tick_sec.is_multiple_of(5) {
                self.bridge.query_mode_snapshot();
            }
            if tick_sec.is_multiple_of(2) && self.write_tracker.pending_count() == 0 {
                self.bridge.load_recruit_regions();
                if let Some(region) = self.recruit_region {
                    self.bridge.load_recruit_candidates(region);
                }
            }
            if dirty_ui {
                cx.notify();
            }
            return;
        }

        // 栄冠一般名冊：空名單每 1s 自動重試；已載入每 2s 同步總評、每 5s 驗證名單結構
        if self.players.is_empty() {
            self.bridge.load_koshien_roster(false);
        } else {
            if tick_sec.is_multiple_of(2) && self.write_tracker.pending_count() == 0 {
                let targets: Vec<(usize, String)> = self
                    .players
                    .iter()
                    .map(|p| (p.addr, p.name.clone()))
                    .collect();
                self.bridge.sync_players(targets);
            }
            if tick_sec.is_multiple_of(5) {
                self.bridge.query_mode_snapshot();
                self.bridge.load_koshien_roster(false);
            }
        }
        if dirty_ui {
            cx.notify();
        }
    }

    // ── 背景事件分派

    pub(super) fn handle_engine_event(
        &mut self,
        ev: EngineEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ev {
            EngineEvent::Status(st) => {
                let was_attached = self.status.attached;
                self.status = st;
                if self.status.attached {
                    self.attach_err.clear();
                    if !was_attached {
                        self.bridge.query_mode_snapshot();
                    }
                }
            }
            EngineEvent::ModeSnapshot(snap) => {
                self.mode_snap = snap;
            }
            EngineEvent::AttachFailed(e) => {
                self.status.attached = false;
                self.attach_err = e.clone();
                self.scan.fail(e.clone());
                self.set_toast(e, true);
            }
            EngineEvent::KoshienRosterLoaded {
                players,
                growth_owners,
            } => {
                if self.mode != AppMode::Koshien {
                    return;
                }
                self.scan.finish();
                let prev_addr = self.selected_addr;
                // 若只是暫時離開栄冠畫面讀到空名單而原本已有清單，保留既有清單不閃白
                if players.is_empty() && !self.players.is_empty() {
                    return;
                }
                self.players = players;
                self.growth_owners = growth_owners.into_iter().collect();
                self.rebuild_dups();
                if self.koshien_view != KoshienView::Recruit {
                    if let Some(addr) = prev_addr {
                        if let Some(idx) = self.players.iter().position(|p| p.addr == addr) {
                            self.selected_roster_idx = Some(idx);
                            if self.can_sync_cur_from_poll() {
                                let fresh = self.players[idx].clone();
                                self.sync_cur_preserving_identity(fresh, window, cx);
                                self.guard.clear_frozen();
                            }
                        } else {
                            self.guard.on_context_changed();
                            self.selected_addr = None;
                            self.selected_roster_idx = None;
                            self.cur = None;
                            self.growth_base = None;
                            self.growth_exp = None;
                            self.speed_thresholds = None;
                            if !self.players.is_empty() {
                                self.select_roster_player(0, window, cx);
                            }
                        }
                    } else if !self.players.is_empty() {
                        self.select_roster_player(0, window, cx);
                    }
                }
                self.rebuild_roster_rows(cx);
            }
            EngineEvent::RecruitRegionsLoaded { regions } => {
                self.recruit_regions = regions;
                if self.recruit_region.is_none_or(|r| {
                    !self.recruit_regions.iter().any(|info| info.region == r)
                }) {
                    let prev_reg = self.recruit_region;
                    self.recruit_region = self.recruit_regions.first().map(|r| r.region);
                    if prev_reg != self.recruit_region {
                        self.guard.on_context_changed();
                        self.recruit_candidates.clear();
                        if self.is_candidate_mode() {
                            self.selected_cand_idx = None;
                            self.selected_addr = None;
                            self.cur = None;
                        }
                        self.rebuild_roster_rows(cx);
                    }
                    if let Some(r) = self.recruit_region {
                        self.bridge.load_recruit_candidates(r);
                    }
                }
            }
            EngineEvent::RecruitCandidatesLoaded { region, candidates } => {
                if self.recruit_region != Some(region) {
                    return;
                }
                self.recruit_candidates = candidates;
                if self.mode == AppMode::Koshien && self.koshien_view == KoshienView::Recruit {
                    if let Some(addr) = self.selected_addr {
                        if let Some(ci) = self
                            .recruit_candidates
                            .iter()
                            .position(|c| c.player.addr == addr)
                        {
                            self.selected_cand_idx = Some(ci);
                            if self.can_sync_cur_from_poll() {
                                let fresh = self.recruit_candidates[ci].player.clone();
                                self.sync_cur_preserving_identity(fresh, window, cx);
                                self.guard.clear_frozen();
                            }
                        } else {
                            self.guard.on_context_changed();
                            self.selected_cand_idx = None;
                            self.selected_addr = None;
                            self.cur = None;
                            self.growth_base = None;
                            self.growth_exp = None;
                            self.speed_thresholds = None;
                        }
                    }
                    self.rebuild_roster_rows(cx);
                }
            }
            EngineEvent::PlayersSynced { players } => {
                let mut by_addr: HashMap<usize, Player> =
                    players.into_iter().map(|p| (p.addr, p)).collect();
                for pl in &mut self.players {
                    if let Some(fresh) = by_addr.remove(&pl.addr) {
                        *pl = fresh;
                    }
                }
                if !self.is_candidate_mode() && self.can_sync_cur_from_poll() {
                    if let Some(addr) = self.selected_addr {
                        if let Some(pl) = self.players.iter().find(|p| p.addr == addr).cloned() {
                            self.sync_cur_preserving_identity(pl, window, cx);
                        }
                    }
                }
            }
            EngineEvent::RecruitRateState {
                enabled,
                pid: _,
                message,
            } => {
                self.recruit_rate_100 = enabled;
                self.recruit_rate_msg = message.clone();
                self.set_toast(message, false);
            }
            EngineEvent::StarProtagonistLoaded {
                players,
                growth_bases,
            } => {
                if self.mode != AppMode::StarProtag {
                    return;
                }
                self.scan.finish();
                self.guard.on_context_changed();
                self.players = players;
                self.growth_owners = growth_bases
                    .into_iter()
                    .filter_map(|g| g.checked_sub(GROWTH_FROM_PLAYER))
                    .collect();
                self.rebuild_dups();
                self.selected_addr = None;
                self.selected_roster_idx = None;
                self.cur = None;
                if self.players.is_empty() {
                    self.set_toast("找不到明星主角；請確認已進入明星模式並載入存檔", true);
                } else {
                    self.set_toast(format!("找到 {} 位主角候選", self.players.len()), false);
                    self.select_roster_player(0, window, cx);
                }
                self.rebuild_roster_rows(cx);
            }
            EngineEvent::ScanProgress { done_mb, total_mb } => {
                self.scan.on_progress(done_mb, total_mb, Instant::now());
            }
            EngineEvent::ScanCancelled => {
                self.scan.finish();
                self.set_toast("已取消背景掃描", false);
            }
            EngineEvent::ScanCompleted {
                players,
                growth_owners,
            } => {
                if self.mode != AppMode::StarFull {
                    return;
                }
                self.scan.finish();
                self.guard.on_context_changed();
                let count = players.len();
                self.players = players;
                self.growth_owners = growth_owners.into_iter().collect();
                // 明星全掃預設摺疊 39 隊（搜尋時自動展開）
                self.collapsed_teams = self.players.iter().map(|p| p.team).collect();
                self.rebuild_dups();
                self.selected_addr = None;
                self.selected_roster_idx = None;
                self.cur = None;
                self.set_toast(format!("全記憶體掃描完成，共 {count} 位選手"), false);
                self.rebuild_roster_rows(cx);
            }
            EngineEvent::PlayerLoaded {
                player,
                growth_base,
                growth_exp,
                speed_thresholds,
            } => {
                if self.selected_addr == Some(player.addr) {
                    if let Some(ref cur) = self.cur {
                        if cur.name != player.name {
                            self.guard.set_frozen(format!(
                                "位址姓名不符（預期 {}，現讀 {}）",
                                cur.name, player.name
                            ));
                            return;
                        }
                    }
                    if let Some(pl) = self.players.iter_mut().find(|p| p.addr == player.addr) {
                        *pl = player.clone();
                    }
                    if let Some(c) = self
                        .recruit_candidates
                        .iter_mut()
                        .find(|c| c.player.addr == player.addr)
                    {
                        c.player = player.clone();
                    }
                    self.cur = Some(player);
                    self.growth_base = growth_base;
                    self.growth_exp = growth_exp;
                    self.speed_thresholds = speed_thresholds;
                    self.growth_draft.bind_player(self.selected_addr);
                    self.guard.clear_frozen();
                    self.sync_sliders_from_cur(window, cx);
                }
            }
            EngineEvent::PlayerReloadFailed { addr, error } => {
                if self.selected_addr == Some(addr) {
                    self.guard.set_frozen(error.clone());
                }
                self.set_toast(error, true);
            }
            EngineEvent::PlayerBytesRead {
                req_id,
                addr,
                offset,
                data,
            } => {
                if self.selected_addr != Some(addr) {
                    return;
                }
                let kind = match self.research_pending_read {
                    Some((pending_id, k)) if pending_id == req_id => {
                        self.research_pending_read = None;
                        Some(k)
                    }
                    _ => return,
                };
                self.handle_research_bytes(addr, offset, data, kind, window, cx);
            }
            EngineEvent::PlayerWriteApplied {
                seq,
                addr,
                player,
                growth_base,
                growth_exp,
                speed_thresholds,
                detail,
            } => {
                let stamp = self.elapsed_stamp();
                self.write_tracker.mark_applied(seq, detail.clone(), stamp);
                if self.pending_growth_seq == Some(seq) {
                    self.pending_growth_seq = None;
                    if self.selected_addr == Some(addr) {
                        self.growth_draft.mark_applied();
                    }
                }
                if self.toast.as_ref().is_some_and(|(_, is_err, _)| !*is_err) {
                    self.toast = None;
                }
                let mut pos_changed = false;
                if let Some(ref pl) = player {
                    if let Some(slot_pl) = self.players.iter_mut().find(|p| p.addr == addr) {
                        if slot_pl.pos != pl.pos {
                            pos_changed = true;
                        }
                        *slot_pl = pl.clone();
                    }
                    if let Some(c) = self
                        .recruit_candidates
                        .iter_mut()
                        .find(|c| c.player.addr == addr)
                    {
                        c.player = pl.clone();
                    }
                    if self.selected_addr == Some(addr) {
                        self.growth_base = growth_base;
                        self.growth_exp = growth_exp;
                        self.speed_thresholds = speed_thresholds;
                        if self.can_sync_cur_from_poll() {
                            self.sync_cur_preserving_identity(pl.clone(), window, cx);
                        }
                    }
                }
                if pos_changed {
                    self.rebuild_roster_rows(cx);
                }
            }
            EngineEvent::PlayerWriteFailed { seq, addr, error } => {
                let stamp = self.elapsed_stamp();
                self.write_tracker.mark_failed(seq, error.clone(), stamp);
                if self.pending_growth_seq == Some(seq) {
                    self.pending_growth_seq = None;
                }
                if self.selected_addr == Some(addr)
                    && (error.contains("姓名") || error.contains("失效") || error.contains("位址"))
                {
                    self.guard.set_frozen(error.clone());
                } else if self.selected_addr == Some(addr) && self.write_tracker.pending_count() == 0
                {
                    if let Some(name) = self.cur.as_ref().map(|c| c.name.clone()) {
                        self.bridge.reload_player(addr, name);
                    }
                }
                self.set_toast(error, true);
            }
            EngineEvent::BulkActionDone {
                ok,
                message,
                affected: _,
            } => {
                self.set_toast(message, !ok);
                if ok && self.mode == AppMode::Koshien {
                    self.bridge.query_mode_snapshot();
                    self.bridge.load_koshien_roster(false);
                }
            }
            EngineEvent::LockTargetChanged { target } => {
                self.locked_target = target;
                if self.locked_target.is_none() {
                    self.lock_cfg.lock_player = false;
                    self.lock_stale = false;
                }
            }
            EngineEvent::LockTick { ticks, lock_stale } => {
                self.lock_ticks = ticks;
                self.lock_stale = lock_stale;
            }
            EngineEvent::Error(e) => {
                self.set_toast(e, true);
            }
            EngineEvent::ShutdownAck => {}
        }
    }

    // ── 共用操作與寫入封裝

    pub(crate) fn reattach(&mut self, cx: &mut Context<Self>) {
        self.guard.on_context_changed();
        self.write_tracker.clear_all();
        self.inline_picker = None;
        self.aob_popover_open = false;
        self.bridge.clear_caches();
        self.bridge.attach();
        self.bridge.query_mode_snapshot();
        self.reload_list(false, cx);
    }

    pub(crate) fn collect_origlib(&mut self, cx: &mut Context<Self>) {
        if let Some(ref err) = self.origlib_corrupt {
            self.set_toast(format!("已拒絕寫回 origlib.json（原檔解析錯誤）：{err}"), true);
            cx.notify();
            return;
        }
        let mut n = merge_recs_into_lib(&mut self.origlib, &self.players);
        if let Some(ref c) = self.cur {
            n += merge_recs_into_lib(&mut self.origlib, std::slice::from_ref(c));
        }
        let more = if self.mode == AppMode::StarFull {
            ""
        } else {
            "（切至「明星全掃」再蒐集可得更多）"
        };
        if n == 0 {
            self.set_toast(
                format!("球種庫無新增（共 {} 筆，未覆寫磁碟）{more}", self.origlib.len()),
                false,
            );
            cx.notify();
            return;
        }
        let dst = origlib_save_path();
        match save_lib(&dst, &self.origlib) {
            Ok(()) => self.set_toast(
                format!(
                    "球種庫新增 {n} 筆，共 {} 筆 → {}{more}",
                    self.origlib.len(),
                    dst.display()
                ),
                false,
            ),
            Err(e) => self.set_toast(e, true),
        }
        cx.notify();
    }

    // ── 寫入統一入口（全部強制攜帶 expected_name + seq + WriteTracker）

    pub(crate) fn dispatch_write(
        &mut self,
        field_key: impl Into<String>,
        label: impl Into<String>,
        from_val: impl Into<String>,
        to_val: impl Into<String>,
        op: PlayerWriteOp,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        if self.guard.frozen {
            self.set_toast("位址已凍結，請先重新讀取或重新整理", true);
            return None;
        }
        let cur = self.cur.as_ref()?;
        let addr = cur.addr;
        let name = cur.name.clone();
        let seq = self
            .write_tracker
            .begin_write(addr, name.clone(), field_key, label, from_val, to_val);
        self.bridge.write_player(seq, addr, name, op);
        cx.notify();
        Some(seq)
    }

    // ── L3 兩段確認工具

    pub(crate) fn trigger_l3(
        &mut self,
        action: &str,
        target_addr: Option<usize>,
        cx: &mut Context<Self>,
    ) -> bool {
        match self.guard.click_l3(action, target_addr, Instant::now()) {
            L3ClickResult::BlockedFrozen => {
                self.set_toast("位址已凍結，無法執行此操作", true);
                false
            }
            L3ClickResult::Armed => {
                cx.notify();
                false
            }
            L3ClickResult::Confirmed => {
                cx.notify();
                true
            }
        }
    }

    // ── 剪貼簿複製位址／診斷紀錄

    pub(crate) fn copy_addr(&mut self, addr: usize, cx: &mut Context<Self>) {
        let hex = format!("0x{addr:X}");
        cx.write_to_clipboard(ClipboardItem::new_string(hex.clone()));
        self.set_toast(format!("已複製位址 {hex}"), false);
        cx.notify();
    }

    pub(crate) fn copy_diag_log(&mut self, cx: &mut Context<Self>) {
        let text = crate::diag::read_diag_log();
        if text.is_empty() {
            self.set_toast("目前尚無診斷紀錄可複製", true);
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            let msg = match crate::diag::diag_log_target_label() {
                Some(label) => format!("已複製診斷 Log（對應 {label}），可直接 Ctrl+V 貼上回報"),
                None => "已複製診斷 Log，可直接 Ctrl+V 貼上回報".to_string(),
            };
            self.set_toast(msg, false);
        }
        cx.notify();
    }

}

//! 唯一接觸 [`crate::EngineHandle`] 的 UI 橋接層。
//!
//! - 透過 `async_channel::bounded::<()>(1)` 結合 `EngineHandle::spawn_with_notifier` 實現零輪詢事件喚醒。
//! - 所有玩家單欄寫入在型別層強制攜帶非空 `expected_name: String` 與單調遞增 `seq: u64`。
//! - 視窗正常關閉時呼叫具逾時上限的同步 `EngineHandle::shutdown_timeout`，保證 `.debug` 招募表完成還原。

use crate::engine::{EngineCommand, EngineEvent, EngineHandle, LockConfig, PlayerWriteOp};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct UiBridge {
    handle: Arc<Mutex<Option<EngineHandle>>>,
    events: Receiver<EngineEvent>,
    wake_rx: async_channel::Receiver<()>,
}

impl UiBridge {
    pub fn spawn() -> Self {
        let (wake_tx, wake_rx) = async_channel::bounded::<()>(1);
        let notifier = Arc::new(move || {
            let _ = wake_tx.try_send(());
        });
        let (handle, events) = EngineHandle::spawn_with_notifier(notifier);
        Self {
            handle: Arc::new(Mutex::new(Some(handle))),
            events,
            wake_rx,
        }
    }

    pub fn wake_receiver(&self) -> async_channel::Receiver<()> {
        self.wake_rx.clone()
    }

    /// 供 `on_window_should_close` / `on_app_quit` 持有的同步關閉控制器。
    pub fn shutdown_handle(&self) -> Arc<Mutex<Option<EngineHandle>>> {
        self.handle.clone()
    }

    /// 同步關閉背景 Worker（最多等待 2 秒，確保 `.debug` 招募表還原完成再退出行程）。
    pub fn shutdown_sync(handle: &Arc<Mutex<Option<EngineHandle>>>) {
        if let Some(h) = handle.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = h.shutdown_timeout(Duration::from_secs(2));
        }
    }

    /// 每次喚醒最多排空 `max_batch` 筆事件，避免高頻進度事件餓死主執行緒重繪。
    pub fn drain_events(&self, max_batch: usize) -> Vec<EngineEvent> {
        let mut out = Vec::with_capacity(max_batch.min(64));
        for _ in 0..max_batch {
            match self.events.try_recv() {
                Ok(ev) => out.push(ev),
                Err(_) => break,
            }
        }
        out
    }

    fn send(&self, cmd: EngineCommand) {
        if let Some(ref h) = *self.handle.lock().unwrap_or_else(|e| e.into_inner()) {
            let _ = h.send(cmd);
        }
    }

    pub fn attach(&self) {
        self.send(EngineCommand::Attach);
    }

    pub fn detach(&self) {
        self.send(EngineCommand::Detach);
    }

    pub fn query_status(&self) {
        self.send(EngineCommand::QueryStatus);
    }

    pub fn query_mode_snapshot(&self) {
        self.send(EngineCommand::QueryModeSnapshot);
    }

    pub fn clear_caches(&self) {
        self.send(EngineCommand::ClearCaches);
    }

    pub fn cancel_scan(&self) {
        self.send(EngineCommand::CancelScan);
    }

    pub fn load_koshien_roster(&self, allow_full_scan: bool) {
        self.send(EngineCommand::LoadKoshienRoster { allow_full_scan });
    }

    pub fn load_recruit_regions(&self) {
        self.send(EngineCommand::LoadRecruitRegions);
    }

    pub fn load_recruit_candidates(&self, region: usize) {
        self.send(EngineCommand::LoadRecruitCandidates { region });
    }

    pub fn sync_players(&self, targets: Vec<(usize, String)>) {
        if !targets.is_empty() {
            self.send(EngineCommand::SyncPlayers { targets });
        }
    }

    pub fn load_star_protagonist(&self) {
        self.send(EngineCommand::LoadStarProtagonist);
    }

    pub fn scan_all_players(&self) {
        self.send(EngineCommand::ScanAllPlayers);
    }

    pub fn reload_player(&self, addr: usize, expected_name: String) {
        self.send(EngineCommand::ReloadPlayer {
            addr,
            expected_name: Some(expected_name),
        });
    }

    pub fn read_player_bytes(
        &self,
        req_id: u64,
        addr: usize,
        expected_name: String,
        offset: usize,
        len: usize,
    ) {
        self.send(EngineCommand::ReadPlayerBytes {
            req_id,
            addr,
            expected_name: Some(expected_name),
            offset,
            len,
        });
    }

    /// 所有選手寫入皆強制提供明確 `expected_name` 與追蹤 `seq`，確保 L1 與 WriteTracker 零漏網。
    pub fn write_player(&self, seq: u64, addr: usize, expected_name: String, op: PlayerWriteOp) {
        self.send(EngineCommand::WritePlayer {
            seq,
            addr,
            expected_name: Some(expected_name),
            op,
        });
    }

    pub fn set_recruit_rate_100(&self, enable: bool) {
        self.send(EngineCommand::SetRecruitRate100 { enable });
    }

    pub fn reset_recruit_rate_patch(&self) {
        self.send(EngineCommand::ResetRecruitRatePatch);
    }

    pub fn set_lock_config(&self, cfg: LockConfig) {
        self.send(EngineCommand::SetLockConfig(cfg));
    }

    pub fn lock_player_live(&self, addr: usize, expected_name: String) {
        self.send(EngineCommand::LockPlayerLive {
            addr,
            expected_name,
        });
    }

    pub fn clear_lock_target(&self) {
        self.send(EngineCommand::SetLockTarget(None));
    }

    pub fn set_koshien_pracbuff_once(&self, days: i16) {
        self.send(EngineCommand::SetKoshienPracBuffOnce { days });
    }

    pub fn set_koshien_all_mood(&self, mood: u8) {
        self.send(EngineCommand::SetKoshienAllMood { mood });
    }

    pub fn set_koshien_all_academic(&self, val: u8) {
        self.send(EngineCommand::SetKoshienAllAcademic { val });
    }

    pub fn set_koshien_items_once(&self, val: u32) {
        self.send(EngineCommand::SetKoshienItemsOnce { val });
    }

    pub fn clear_koshien_use_limits_once(&self) {
        self.send(EngineCommand::ClearKoshienUseLimitsOnce);
    }

    pub fn set_shared_items_once(&self, val: u32) {
        self.send(EngineCommand::SetSharedItemsOnce { val });
    }

    pub fn clear_star_item_uses_once(&self) {
        self.send(EngineCommand::ClearStarItemUsesOnce);
    }
}

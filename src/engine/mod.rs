//! 非阻塞背景引擎：專用 Worker 執行緒 ＋ Command/Event Channel API。
//!
//! - UI 執行緒僅透過 [`EngineHandle`] 傳送 [`EngineCommand`] 並接收 [`EngineEvent`]，
//!   **完全不直接接觸 `Proc` 與 Win32 FFI**。
//! - 所有長時間掃描受世代號、獨立取消旗標與 RAII 守衛保護；關閉時自動還原 `.debug` 招募表。

pub mod protocol;
mod worker;

pub use protocol::*;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use worker::{worker_loop, EventSink};

/// 非阻塞 Worker 控制端。
///
/// - 明確呼叫 [`EngineHandle::shutdown`] 會先取消進行中掃描、排空先前指令並等待 Worker 與掃描執行緒回收。
/// - `Drop` 採**非阻塞**設計（發送取消與 `Shutdown` 訊號但不 `join`），避免 UI 執行緒持有鎖時死鎖。
pub struct EngineHandle {
    tx: Sender<EngineCommand>,
    session_gen: Arc<AtomicU64>,
    active_scan_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    active_scan_joins: Arc<Mutex<Vec<JoinHandle<()>>>>,
    join: Option<JoinHandle<()>>,
}

impl EngineHandle {
    pub fn spawn() -> (Self, Receiver<EngineEvent>) {
        Self::spawn_inner(None)
    }

    pub fn spawn_with_notifier(
        notifier: Arc<dyn Fn() + Send + Sync>,
    ) -> (Self, Receiver<EngineEvent>) {
        Self::spawn_inner(Some(notifier))
    }

    fn spawn_inner(notifier: Option<Arc<dyn Fn() + Send + Sync>>) -> (Self, Receiver<EngineEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCommand>();
        let (ev_tx, ev_rx) = mpsc::channel::<EngineEvent>();
        let session_gen = Arc::new(AtomicU64::new(1));
        let active_scan_cancel = Arc::new(Mutex::new(None));
        let active_scan_joins = Arc::new(Mutex::new(Vec::new()));

        let gen_w = session_gen.clone();
        let cancel_w = active_scan_cancel.clone();
        let joins_w = active_scan_joins.clone();
        let sink = EventSink {
            tx: ev_tx,
            notifier,
        };
        let join = thread::Builder::new()
            .name("prospi-worker".into())
            .spawn(move || worker_loop(cmd_rx, sink, gen_w, cancel_w, joins_w))
            .expect("spawn prospi-worker thread");
        (
            Self {
                tx: cmd_tx,
                session_gen,
                active_scan_cancel,
                active_scan_joins,
                join: Some(join),
            },
            ev_rx,
        )
    }

    pub fn sender(&self) -> Sender<EngineCommand> {
        self.tx.clone()
    }

    pub fn send(&self, cmd: EngineCommand) -> Result<(), String> {
        self.tx
            .send(cmd)
            .map_err(|_| "prospi 背景 Worker 已結束".to_string())
    }

    fn signal_cancel_scan(&self) {
        if let Ok(g) = self.active_scan_cancel.lock() {
            if let Some(ref c) = *g {
                c.store(true, Ordering::Release);
            }
        }
    }

    /// 優雅停止背景 Worker（含 `.debug` 招募表還原）、取消並回收所有進行中的掃描執行緒。
    pub fn shutdown(mut self) {
        self.signal_cancel_scan();
        let _ = self.tx.send(EngineCommand::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        let handles: Vec<JoinHandle<()>> = match self.active_scan_joins.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(e) => std::mem::take(&mut *e.into_inner()),
        };
        for sj in handles {
            let _ = sj.join();
        }
    }

    /// 具逾時上限的同步停止（供 GPUI 關窗時呼叫，保證 `.debug` 招募表完成還原且永不卡死）。
    pub fn shutdown_timeout(mut self, timeout: Duration) -> bool {
        self.signal_cancel_scan();
        let _ = self.tx.send(EngineCommand::Shutdown);
        let Some(j) = self.join.take() else {
            return true;
        };
        let deadline = Instant::now() + timeout;
        while !j.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if j.is_finished() {
            let _ = j.join();
            true
        } else {
            false
        }
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        // 非阻塞回收：推進世代、取消進行中掃描並通知 Worker 結束，絕不在 UI 執行緒同步 join 防死鎖
        self.session_gen.fetch_add(1, Ordering::AcqRel);
        self.signal_cancel_scan();
        let _ = self.tx.send(EngineCommand::Shutdown);
        self.join.take();
    }
}


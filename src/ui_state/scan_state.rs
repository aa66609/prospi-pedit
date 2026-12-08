//! 非阻塞背景掃描狀態機與 3 秒移動平均 ETA 推估。

use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanPhase {
    Idle,
    Scanning,
    Cancelling,
}

#[derive(Clone, Debug)]
pub struct ScanState {
    pub phase: ScanPhase,
    pub label: String,
    pub done_mb: usize,
    pub total_mb: usize,
    pub last_error: Option<String>,
    samples: VecDeque<(Instant, usize)>,
}

impl Default for ScanState {
    fn default() -> Self {
        Self {
            phase: ScanPhase::Idle,
            label: String::new(),
            done_mb: 0,
            total_mb: 0,
            last_error: None,
            samples: VecDeque::new(),
        }
    }
}

impl ScanState {
    pub fn start(&mut self, label: impl Into<String>, now: Instant) {
        self.phase = ScanPhase::Scanning;
        self.label = label.into();
        self.done_mb = 0;
        self.total_mb = 0;
        self.last_error = None;
        self.samples.clear();
        self.samples.push_back((now, 0));
    }

    pub fn on_progress(&mut self, done_mb: usize, total_mb: usize, now: Instant) {
        if self.phase == ScanPhase::Idle {
            self.phase = ScanPhase::Scanning;
        }
        self.done_mb = done_mb;
        self.total_mb = total_mb;
        self.samples.push_back((now, done_mb));
        let window = Duration::from_secs(3);
        while self.samples.len() > 2 {
            if let Some(&(t0, _)) = self.samples.front() {
                if now.saturating_duration_since(t0) > window {
                    self.samples.pop_front();
                    continue;
                }
            }
            break;
        }
    }

    pub fn request_cancel(&mut self) {
        if self.phase == ScanPhase::Scanning {
            self.phase = ScanPhase::Cancelling;
        }
    }

    pub fn finish(&mut self) {
        self.phase = ScanPhase::Idle;
        self.samples.clear();
    }

    pub fn fail(&mut self, err: impl Into<String>) {
        self.phase = ScanPhase::Idle;
        self.last_error = Some(err.into());
        self.samples.clear();
    }

    pub fn is_busy(&self) -> bool {
        self.phase != ScanPhase::Idle
    }

    pub fn ratio(&self) -> f32 {
        if self.total_mb == 0 {
            0.0
        } else {
            (self.done_mb as f32 / self.total_mb as f32).clamp(0.0, 1.0)
        }
    }

    /// 依最近 3 秒吞吐量推估剩餘秒數（樣本不足時回傳 `None`）。
    pub fn eta_secs(&self) -> Option<u64> {
        if self.phase != ScanPhase::Scanning || self.total_mb == 0 || self.done_mb >= self.total_mb {
            return None;
        }
        let &(t0, m0) = self.samples.front()?;
        let &(t1, m1) = self.samples.back()?;
        let dt = t1.saturating_duration_since(t0).as_secs_f64();
        if dt < 0.2 || m1 <= m0 {
            return None;
        }
        let rate = (m1 - m0) as f64 / dt;
        if rate <= 0.0 {
            return None;
        }
        let rem = (self.total_mb - self.done_mb) as f64 / rate;
        Some(rem.ceil().min(9999.0) as u64)
    }
}

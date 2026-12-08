//! L0–L4 四層安全防呆狀態機（L1 凍結清除 L2/L3、L3 綁定目標與世代號）。

use crate::player::{abil_is_graded, abil_val_causes_crash, abil_val_is_safe};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const L3_ARM_TTL: Duration = Duration::from_secs(3);

/// L2 待確認的等級特能變更（嚴格僅用於 `n0..n10` 等級特能，絕不阻擋 `n11..n27` 變體獨立 bit）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingL2Confirm {
    pub target_addr: usize,
    pub target_name: String,
    pub nibble: usize,
    pub new_val: u8,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct L3ArmKey {
    pub action: String,
    pub target_addr: Option<usize>,
    pub session_gen: u64,
}

#[derive(Clone, Debug, Default)]
pub struct GuardState {
    pub frozen: bool,
    pub freeze_reason: Option<String>,
    pub allow_unseen_graded: bool,
    pub pending_l2: Option<PendingL2Confirm>,
    armed_l3: HashMap<L3ArmKey, Instant>,
    session_gen: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilWriteGate {
    BlockedL0Crash,
    BlockedL1Frozen,
    NeedsL2Confirm,
    Allow { unseen_warning: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum L3ClickResult {
    BlockedFrozen,
    Armed,
    Confirmed,
}

impl GuardState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn session_gen(&self) -> u64 {
        self.session_gen
    }

    /// 切換選手、副本、模式、地區或檢視時立即遞增世代並清空所有 L2 / L3 確認狀態。
    pub fn on_context_changed(&mut self) {
        self.session_gen = self.session_gen.wrapping_add(1);
        self.pending_l2 = None;
        self.armed_l3.clear();
        self.frozen = false;
        self.freeze_reason = None;
    }

    /// L1 姓名核對不符凍結：立即清除所有待確認 L2 / L3，防止過期彈窗在凍結後寫入。
    pub fn set_frozen(&mut self, reason: impl Into<String>) {
        self.frozen = true;
        self.freeze_reason = Some(reason.into());
        self.pending_l2 = None;
        self.armed_l3.clear();
    }

    pub fn clear_frozen(&mut self) {
        self.frozen = false;
        self.freeze_reason = None;
        self.armed_l3.clear();
    }

    /// 評估單一特能 nibble 寫入防呆等級：
    /// - L0：必當機值（等級格 `4`/`0xC` 或越界）一律硬擋。
    /// - L1：位址失效凍結時一律硬擋。
    /// - L2：僅針對等級特能（`n0..n10`）未出現在 1,491 實機樣本者彈出確認；
    ///   `n11..n27` 68 項變體 bit 永遠直接放行（僅附帶 `unseen_warning` 非阻擋提示）。
    pub fn check_abil_write(&self, nibble: usize, val: u8) -> AbilWriteGate {
        if abil_val_causes_crash(nibble, val) {
            return AbilWriteGate::BlockedL0Crash;
        }
        if self.frozen {
            return AbilWriteGate::BlockedL1Frozen;
        }
        let seen = abil_val_is_safe(nibble, val);
        if !seen && abil_is_graded(nibble) && !self.allow_unseen_graded {
            return AbilWriteGate::NeedsL2Confirm;
        }
        AbilWriteGate::Allow {
            unseen_warning: !seen,
        }
    }

    /// L3 兩段確認：第一次點擊武裝（綁定 `action`、`target_addr` 與目前 `session_gen`），
    /// 3 秒內在同一目標與世代再點一次回傳 `Confirmed`。
    pub fn click_l3(
        &mut self,
        action: &str,
        target_addr: Option<usize>,
        now: Instant,
    ) -> L3ClickResult {
        if self.frozen {
            self.armed_l3.clear();
            return L3ClickResult::BlockedFrozen;
        }
        self.prune_expired_l3(now);
        let key = L3ArmKey {
            action: action.to_string(),
            target_addr,
            session_gen: self.session_gen,
        };
        if let Some(&armed_at) = self.armed_l3.get(&key) {
            if now.saturating_duration_since(armed_at) <= L3_ARM_TTL {
                self.armed_l3.remove(&key);
                return L3ClickResult::Confirmed;
            }
        }
        self.armed_l3.insert(key, now);
        L3ClickResult::Armed
    }

    pub fn is_l3_armed(&self, action: &str, target_addr: Option<usize>, now: Instant) -> bool {
        if self.frozen {
            return false;
        }
        let key = L3ArmKey {
            action: action.to_string(),
            target_addr,
            session_gen: self.session_gen,
        };
        self.armed_l3
            .get(&key)
            .is_some_and(|&at| now.saturating_duration_since(at) <= L3_ARM_TTL)
    }

    pub fn prune_expired_l3(&mut self, now: Instant) -> bool {
        let before = self.armed_l3.len();
        self.armed_l3.retain(|k, &mut at| {
            k.session_gen == self.session_gen && now.saturating_duration_since(at) <= L3_ARM_TTL
        });
        self.armed_l3.len() != before
    }
}

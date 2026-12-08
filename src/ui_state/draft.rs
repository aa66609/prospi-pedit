//! 明星模式目標能力值草稿狀態（明確區分「即時寫入」與「未套用草稿」）。

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrowthDraft {
    pub owner_addr: Option<usize>,
    pub target_stat: i32,
    pub dirty: bool,
}

impl Default for GrowthDraft {
    fn default() -> Self {
        Self {
            owner_addr: None,
            target_stat: 99,
            dirty: false,
        }
    }
}

impl GrowthDraft {
    pub fn bind_player(&mut self, addr: Option<usize>) {
        if self.owner_addr != addr {
            self.owner_addr = addr;
            self.dirty = false;
        }
    }

    pub fn set_target(&mut self, val: i32) {
        let clamped = val.clamp(0, 99);
        if self.target_stat != clamped {
            self.target_stat = clamped;
            self.dirty = true;
        }
    }

    pub fn mark_applied(&mut self) {
        self.dirty = false;
    }
}

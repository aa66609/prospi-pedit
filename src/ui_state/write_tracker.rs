//! 欄位級寫入同步追蹤（`seq` + `target_addr` 綁定）與最近 20 筆寫入紀錄。

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

pub const WRITE_LOG_MAX: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldSyncState {
    Pending { seq: u64 },
    Synced { seq: u64, at: Instant },
    Failed { seq: u64, error: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingWriteMeta {
    pub seq: u64,
    pub field_key: String,
    pub target_addr: usize,
    pub target_name: String,
    pub label: String,
    pub from_val: String,
    pub to_val: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteLogEntry {
    pub seq: u64,
    pub target_addr: usize,
    pub target_name: String,
    pub label: String,
    pub from_val: String,
    pub to_val: String,
    pub ok: bool,
    pub detail: String,
    pub timestamp_hm: String,
}

#[derive(Clone, Debug, Default)]
pub struct WriteTracker {
    next_seq: u64,
    in_flight: HashMap<u64, PendingWriteMeta>,
    field_states: HashMap<(usize, String), FieldSyncState>,
    log: VecDeque<WriteLogEntry>,
}

impl WriteTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_write(
        &mut self,
        target_addr: usize,
        target_name: impl Into<String>,
        field_key: impl Into<String>,
        label: impl Into<String>,
        from_val: impl Into<String>,
        to_val: impl Into<String>,
    ) -> u64 {
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        let seq = self.next_seq;
        let fk = field_key.into();
        let meta = PendingWriteMeta {
            seq,
            field_key: fk.clone(),
            target_addr,
            target_name: target_name.into(),
            label: label.into(),
            from_val: from_val.into(),
            to_val: to_val.into(),
        };
        self.in_flight.insert(seq, meta);
        self.field_states
            .insert((target_addr, fk), FieldSyncState::Pending { seq });
        seq
    }

    pub fn mark_applied(&mut self, seq: u64, detail: impl Into<String>, timestamp_hm: impl Into<String>) {
        let Some(meta) = self.in_flight.remove(&seq) else {
            return;
        };
        let key = (meta.target_addr, meta.field_key.clone());
        let should_update = match self.field_states.get(&key) {
            Some(FieldSyncState::Pending { seq: cur })
            | Some(FieldSyncState::Synced { seq: cur, .. })
            | Some(FieldSyncState::Failed { seq: cur, .. }) => seq >= *cur,
            None => true,
        };
        if should_update {
            self.field_states.insert(
                key,
                FieldSyncState::Synced {
                    seq,
                    at: Instant::now(),
                },
            );
        }
        self.push_log(WriteLogEntry {
            seq,
            target_addr: meta.target_addr,
            target_name: meta.target_name,
            label: meta.label,
            from_val: meta.from_val,
            to_val: meta.to_val,
            ok: true,
            detail: detail.into(),
            timestamp_hm: timestamp_hm.into(),
        });
    }

    pub fn mark_failed(&mut self, seq: u64, error: impl Into<String>, timestamp_hm: impl Into<String>) {
        let Some(meta) = self.in_flight.remove(&seq) else {
            return;
        };
        let err = error.into();
        let key = (meta.target_addr, meta.field_key.clone());
        let should_update = match self.field_states.get(&key) {
            Some(FieldSyncState::Pending { seq: cur })
            | Some(FieldSyncState::Synced { seq: cur, .. })
            | Some(FieldSyncState::Failed { seq: cur, .. }) => seq >= *cur,
            None => true,
        };
        if should_update {
            self.field_states.insert(
                key,
                FieldSyncState::Failed {
                    seq,
                    error: err.clone(),
                },
            );
        }
        self.push_log(WriteLogEntry {
            seq,
            target_addr: meta.target_addr,
            target_name: meta.target_name,
            label: meta.label,
            from_val: meta.from_val,
            to_val: meta.to_val,
            ok: false,
            detail: err,
            timestamp_hm: timestamp_hm.into(),
        });
    }

    fn push_log(&mut self, entry: WriteLogEntry) {
        self.log.push_front(entry);
        while self.log.len() > WRITE_LOG_MAX {
            self.log.pop_back();
        }
    }

    pub fn field_state(&self, target_addr: usize, field_key: &str) -> Option<&FieldSyncState> {
        self.field_states.get(&(target_addr, field_key.to_string()))
    }

    pub fn pending_count(&self) -> usize {
        self.in_flight.len()
    }

    pub fn recent_log(&self) -> &VecDeque<WriteLogEntry> {
        &self.log
    }

    pub fn latest_log(&self) -> Option<&WriteLogEntry> {
        self.log.front()
    }

    pub fn clear_target_states(&mut self, target_addr: usize) {
        self.field_states.retain(|(addr, _), _| *addr != target_addr);
    }

    pub fn clear_all(&mut self) {
        self.in_flight.clear();
        self.field_states.clear();
    }
}

//! 引擎命令／事件協定與背景鎖定資料型別（純資料結構，不含 Win32 呼叫）。

use crate::core::aob::ResolvedGlobals;
use crate::core::koshien::{RecruitCandidate, RecruitRegionInfo};
use crate::core::player::{Ball, Player, ABIL_BYTES, BALL_EMPTY, BALL_MAX_ID, N_BALL, ZONE_N};
use crate::core::star::GROWTH_EXP_N;

pub const DEFAULT_LOCK_TICK_MS: u64 = 300;
/// 研究用單一選手快照讀取的最大範圍（64 KB）。
pub const MAX_RESEARCH_LEN: usize = 0x10000;
/// 研究用單一 byte 寫入的最大選手偏移上限（16 KB，對齊 `pedit` 單一選手研究視窗）。
pub const MAX_RAW_WRITE_OFF: usize = 0x4000;

/// 背景持續鎖定的目標選手快照（每次重寫前會先核對姓名防搬家誤寫）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockTarget {
    pub addr: usize,
    pub name: String,
    pub stats: [u8; 8],
    pub defense: u8,
    pub speed: u16,
    pub stamina: u16,
    pub pack_hi: u16,
    pub abil: [u8; ABIL_BYTES],
    /// 12 slot × 3 bytes，已透過 `Ball::encode()` 編碼為合法記憶體格式。
    pub balls: Vec<u8>,
}

impl LockTarget {
    pub fn from_player(pl: &Player) -> Self {
        let mut balls = Vec::with_capacity(N_BALL * 3);
        for slot in 0..N_BALL {
            let enc = pl
                .balls
                .get(slot)
                .map(Ball::encode)
                .unwrap_or([BALL_EMPTY, 0, 0]);
            balls.extend_from_slice(&enc);
        }
        Self {
            addr: pl.addr,
            name: pl.name.clone(),
            stats: pl.stats,
            defense: pl.defense,
            speed: pl.speed,
            stamina: pl.stamina,
            pack_hi: pl.pack_hi & 0xC000,
            abil: pl.abil,
            balls,
        }
    }
}

/// 驗證 `LockTarget.balls`（12 slot × 3 bytes）是否皆為合法記憶體編碼，防止手動建構畸形位元組。
pub fn lock_balls_valid(balls: &[u8]) -> bool {
    if balls.len() != N_BALL * 3 {
        return false;
    }
    for chunk in balls.as_chunks::<3>().0 {
        let (id, pw, ct) = (chunk[0], chunk[1], chunk[2]);
        if id == BALL_EMPTY {
            if pw != 0 || ct != 0 {
                return false;
            }
        } else if id > BALL_MAX_ID || pw > 63 || ct > 7 {
            return false;
        }
    }
    true
}

/// 0.3s 背景鎖定迴圈的開關組態。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockConfig {
    pub koshien_items: bool,
    pub koshien_limit: bool,
    pub koshien_prac: bool,
    pub shared_items: bool,
    pub star_items: bool,
    pub lock_player: bool,
    pub lock_balls: bool,
}

impl LockConfig {
    pub fn any_on(&self) -> bool {
        self.koshien_items
            || self.koshien_limit
            || self.koshien_prac
            || self.shared_items
            || self.star_items
            || self.lock_player
    }
}

/// 靜態全域位址解析摘要（所有偏移皆為相對於主模組 `base` 的 RVA）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedSummary {
    pub koshien_static_rva: Option<usize>,
    pub shared_items_rva: Option<usize>,
    pub star_root_rva: Option<usize>,
    pub star_use_ptr_rva: Option<usize>,
    pub recruit_rate_base_rva: Option<usize>,
    pub recruit_rate_bonus_rva: Option<usize>,
    pub koshien_from_aob: bool,
    pub shared_from_aob: bool,
    pub star_from_aob: bool,
    pub recruit_rate_from_aob: bool,
}

impl ResolvedSummary {
    pub fn from_resolved(r: &ResolvedGlobals) -> Self {
        let rva = |list: &[usize]| list.first().and_then(|&a| a.checked_sub(r.base));
        Self {
            koshien_static_rva: rva(&r.koshien_statics),
            shared_items_rva: rva(&r.shared_items),
            star_root_rva: rva(&r.star_roots),
            star_use_ptr_rva: rva(&r.star_use_ptrs),
            recruit_rate_base_rva: rva(&r.recruit_rate_bases),
            recruit_rate_bonus_rva: rva(&r.recruit_rate_bonuses),
            koshien_from_aob: r.koshien_from_aob,
            shared_from_aob: r.shared_from_aob,
            star_from_aob: r.star_from_aob,
            recruit_rate_from_aob: r.recruit_rate_from_aob,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessStatus {
    pub attached: bool,
    pub pid: Option<u32>,
    pub base: usize,
    pub module_size: usize,
    pub resolved: Option<ResolvedSummary>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModeSnapshot {
    pub koshien_active: bool,
    pub koshien_item_obj_found: bool,
    pub koshien_pracbuff_days: Option<i16>,
    pub shared_items_found: bool,
    pub star_active: bool,
    pub star_use_found: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchBallOp {
    AllMaxPowerControl,
    AllMaxMove,
}

#[derive(Clone, Debug)]
pub enum PlayerWriteOp {
    Stat { idx: usize, val: u8, sync_growth: bool },
    Pack { speed: u16, stamina: u16, pack_hi: u16, sync_growth: bool },
    Defense { val: u8, sync_growth: bool },
    Field { idx: usize, val: u8, sync_growth: bool },
    Ball { slot: usize, ball: Ball, sync_growth: bool },
    BatchBalls { mode: BatchBallOp, sync_growth: bool },
    ApplyOrigRec { slot: usize, raw: Vec<u8> },
    ClearOrigRecForSlot { slot: usize },
    OrigRec { idx: usize, raw: Vec<u8>, slot: usize },
    ClearOrigRec { idx: usize },
    AbilNibble { nibble: usize, val: u8, allow_unseen: bool },
    AbilBytes { bytes: [u8; ABIL_BYTES], allow_unseen: bool },
    MaxAbilGrades,
    Catcher { val: u8 },
    BattingAggression { grade: u8 },
    PlateDiscipline { grade: u8 },
    Popularity { on: bool },
    BattingStyle { style: u8 },
    Zone { zone: [i8; ZONE_N] },
    Pos { pos: u8 },
    Grade { grade: u8 },
    Trust { val: u8 },
    Personality { val: u8 },
    Mood { val: u8 },
    Energy { val: u16 },
    Academic { val: u8 },
    Talent { on: bool },
    RecruitEval { val: u16 },
    /// 單獨寫入栄冠道具已使用次數（`+0x1511`），不覆蓋書籍計數。
    Item { item: u8 },
    /// 單獨寫入栄冠書籍已使用次數（`+0x1512`），不覆蓋道具計數。
    Book { book: u8 },
    /// 同時寫入道具與書籍計數（`+0x1511..+0x1512`）。
    ItemBook { item: u8, book: u8 },
    GrowthTarget { target: i32 },
    SetGrowthExp { val: i32 },
    /// 僅依原生上限填滿 10 格成長經驗值（能力 72,600／球速 223,600），不更動守備／球種與即時顯示能力。
    SetGrowthExpNativeCaps,
    RaiseFieldAndBallExp,
    SetBallExp { slot: usize },
    ApplyGrowthResultOnly,
    /// 明星模式：依原生上限灌滿（一般能力／守備 `72600`、球速 `223600`、既有球種 `51000`）並立即套用顯示值。
    GrowthMaxAll,
    /// 能力研究用單一 byte 寫入（需提供 `expected_name`，且 `offset < 0x4000`）。
    RawByte { offset: usize, val: u8 },
}

#[derive(Clone, Debug)]
pub enum EngineCommand {
    Attach,
    Detach,
    QueryStatus,
    QueryModeSnapshot,
    ClearCaches,
    /// 中止目前正在進行中的背景掃描（不中斷 Worker）。
    CancelScan,
    LoadKoshienRoster { allow_full_scan: bool },
    LoadRecruitRegions,
    LoadRecruitCandidates { region: usize },
    /// 輕量同步已知 Player Object 的最新數值與總評（僅重讀既有位址，絕不掃描全記憶體）。
    SyncPlayers { targets: Vec<(usize, String)> },
    LoadStarProtagonist,
    ScanAllPlayers,
    ReloadPlayer {
        addr: usize,
        expected_name: Option<String>,
    },
    ReadPlayerBytes {
        req_id: u64,
        addr: usize,
        expected_name: Option<String>,
        offset: usize,
        len: usize,
    },
    WritePlayer {
        seq: u64,
        addr: usize,
        expected_name: Option<String>,
        op: PlayerWriteOp,
    },
    SetRecruitRate100 { enable: bool },
    ResetRecruitRatePatch,
    SetKoshienAllMood { mood: u8 },
    SetKoshienAllAcademic { val: u8 },
    SetKoshienItemsOnce { val: u32 },
    SetKoshienPracBuffOnce { days: i16 },
    ClearKoshienUseLimitsOnce,
    SetSharedItemsOnce { val: u32 },
    ClearStarItemUsesOnce,
    SetLockConfig(LockConfig),
    SetLockTarget(Option<LockTarget>),
    /// 由 Worker 端直接讀取最新記憶體建立鎖定目標快照（徹底消除 UI 舊快照覆蓋風險）。
    LockPlayerLive { addr: usize, expected_name: String },
    SetTickIntervalMs(u64),
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum EngineEvent {
    Status(ProcessStatus),
    ModeSnapshot(ModeSnapshot),
    AttachFailed(String),
    KoshienRosterLoaded {
        players: Vec<Player>,
        growth_owners: Vec<usize>,
    },
    RecruitRegionsLoaded {
        regions: Vec<RecruitRegionInfo>,
    },
    RecruitCandidatesLoaded {
        region: usize,
        candidates: Vec<RecruitCandidate>,
    },
    PlayersSynced {
        players: Vec<Player>,
    },
    RecruitRateState {
        enabled: bool,
        pid: Option<u32>,
        message: String,
    },
    StarProtagonistLoaded {
        players: Vec<Player>,
        growth_bases: Vec<usize>,
    },
    ScanProgress { done_mb: usize, total_mb: usize },
    /// 背景掃描因 `CancelScan`、`Detach`、`Attach` 或 `Shutdown` 而中止。
    ScanCancelled,
    ScanCompleted {
        players: Vec<Player>,
        growth_owners: Vec<usize>,
    },
    PlayerLoaded {
        player: Player,
        growth_base: Option<usize>,
        growth_exp: Option<[i32; GROWTH_EXP_N]>,
        speed_thresholds: Option<[i32; 8]>,
    },
    PlayerReloadFailed {
        addr: usize,
        error: String,
    },
    PlayerBytesRead {
        req_id: u64,
        addr: usize,
        offset: usize,
        data: Vec<u8>,
    },
    PlayerWriteApplied {
        seq: u64,
        addr: usize,
        player: Option<Player>,
        growth_base: Option<usize>,
        growth_exp: Option<[i32; GROWTH_EXP_N]>,
        speed_thresholds: Option<[i32; 8]>,
        detail: String,
    },
    PlayerWriteFailed {
        seq: u64,
        addr: usize,
        error: String,
    },
    BulkActionDone {
        ok: bool,
        message: String,
        affected: usize,
    },
    LockTargetChanged {
        target: Option<(usize, String)>,
    },
    LockTick { ticks: usize, lock_stale: bool },
    Error(String),
    ShutdownAck,
}


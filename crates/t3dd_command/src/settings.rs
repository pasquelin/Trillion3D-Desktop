//! The values of the settings this crate reads (docs/design/commandes.md §9.4), as plain
//! values. The settings themselves are declared by the facade, in `CommandCoreSettings`:
//! `t3dd_settings` depends on this crate, so it cannot declare them itself. This crate gives
//! what the declaration needs, written once: each default (none depends on the machine),
//! each bound, and the plain values the facade hands back at construction
//! (`RegistryBuilder::new`) and at each new version (`Registry::apply_settings`, from node S3
//! of the service lot).
//!
//! Numbers and choices go to atomic words read without a lock. The two paths go through a
//! cell of atomic words written by one writer and read by copy (`PathCell`): the newest
//! value wins, a read torn by a write is detected and read again, nothing allocates on the
//! frame. The settings of scope `track` (`command.boundary_budget_permille`,
//! `command.busy_retry_permille`, `command.play.*`) do not come here: node 1 reads them in
//! the version applied to the world of its track and hands them in `BoundaryInput`.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::path::PathBuf;

/// The defaults of the settings, each with its reason in the table of §9.4.
pub mod defaults {
    /// `link.max_waiting_calls`: a few dozen agents, each with a few waits.
    pub const MAX_WAITING_CALLS: u32 = 256;
    /// `command.boundary_budget_permille`: 3 % of a step, 97 % left to the systems.
    pub const BOUNDARY_BUDGET_PERMILLE: u32 = 30;
    /// `command.inbound_capacity`: a burst of an agent of a few hundred calls fits.
    pub const INBOUND_CAPACITY: u32 = 1024;
    /// `command.outbound_capacity`: it only sets how often envelopes wait, never the
    /// correctness.
    pub const OUTBOUND_CAPACITY: u32 = 1024;
    /// `command.busy_retry_permille`: a place frees at the next boundary at the latest.
    pub const BUSY_RETRY_PERMILLE: u32 = 1000;
    /// `command.play.max_per_second`: several devices and continuous inputs of an honest
    /// player.
    pub const PLAY_MAX_PER_SECOND: u32 = 600;
    /// `command.play.max_lead_ms`: a round trip of 200 ms and its margin.
    pub const PLAY_MAX_LEAD_MS: u32 = 250;
    /// `command.play.max_players`: split screen, local tests, a channel of a shooter.
    pub const PLAY_MAX_PLAYERS: u32 = 64;
    /// `command.play.seq_sources_per_player`: a connection, a replay, two in reserve.
    pub const PLAY_SEQ_SOURCES_PER_PLAYER: u32 = 4;
    /// `command.suggestions`: enough for a typo, little for the context of an agent.
    pub const SUGGESTIONS: u32 = 3;
    /// `command.batch_max_steps`: a batch applies at one boundary.
    pub const BATCH_MAX_STEPS: u32 = 1000;
    /// `command.list_limit`: a page of the index under 10 KiB.
    pub const LIST_LIMIT: u32 = 100;
    /// `command.list_limit_max`: an answer under 100 KiB.
    pub const LIST_LIMIT_MAX: u32 = 1000;
    /// `job.wait_max_ms`: a wait under a transport delay of 60 s.
    pub const JOB_WAIT_MAX_MS: u32 = 50_000;
    /// `job.finished_kept`: an agent coming back late reads the end.
    pub const JOB_FINISHED_KEPT: u32 = 20;
    /// `job.max_running`: as many jobs as calls a track holds, so that a burst of jobs
    /// finds its places.
    pub const JOB_MAX_RUNNING: u32 = INBOUND_CAPACITY;
    /// `job.checkpoint_kept`: the last cut renders, without filling the disk.
    pub const JOB_CHECKPOINT_KEPT: u32 = 4;
    /// `job.checkpoint_lock_grace_ms`: a lock of a checkpoint left alone is erased only once
    /// this old, well past the moment between its creation and its taking.
    pub const JOB_CHECKPOINT_LOCK_GRACE_MS: u32 = 60_000;
    /// `event.ring_capacity`: a few seconds of a frequent topic.
    pub const EVENT_RING_CAPACITY: u32 = 1024;
    /// `event.max_subscriptions`.
    pub const EVENT_MAX_SUBSCRIPTIONS: u32 = 64;
    /// `event.read_limit`: a few seconds of a frequent topic per read.
    pub const EVENT_READ_LIMIT: u32 = 256;
    /// `event.read_limit_max`: a default ring in four reads.
    pub const EVENT_READ_LIMIT_MAX: u32 = 4096;
    /// `event.read_wait_max_ms`: as `job.wait_max_ms`.
    pub const EVENT_READ_WAIT_MAX_MS: u32 = 50_000;
    /// `confirmation.ttl_ms`: the time a person reads a plan and answers.
    pub const CONFIRMATION_TTL_MS: u32 = 300_000;
    /// `confirmation.max_pending`: a person decides a few requests at a time.
    pub const CONFIRMATION_MAX_PENDING: u32 = 16;
    /// `gesture.max_duration_ms`: ten minutes cover an interrupted input.
    pub const GESTURE_MAX_DURATION_MS: u32 = 600_000;
    /// `gesture.max_open`: a person holds one gesture at a time, and a margin.
    pub const GESTURE_MAX_OPEN: u32 = 8;
    /// `history.max_steps`.
    pub const HISTORY_MAX_STEPS: u32 = 1000;
    /// `history.max_bytes`: 64 MiB per document.
    pub const HISTORY_MAX_BYTES: u64 = 64 << 20;
    /// The share of the memory allowed to the process that every history may take
    /// (`history.max_total_bytes`, derived): an eighth.
    pub const HISTORY_TOTAL_SHARE_DIVISOR: u64 = 8;
    /// The lower bound of `history.max_total_bytes`: 4 MiB.
    pub const HISTORY_TOTAL_MIN_BYTES: u64 = 4 << 20;
    /// `session.calls_capacity`.
    pub const SESSION_CALLS_CAPACITY: u32 = 4096;
    /// `session.args_log_bytes`: 4 096 calls of 1 KiB.
    pub const SESSION_ARGS_LOG_BYTES: u64 = 4 << 20;
    /// `persist.backups_kept`: a few successive writes of one file.
    pub const PERSIST_BACKUPS_KEPT: u32 = 5;
    /// `script.stop_on_error`.
    pub const SCRIPT_STOP_ON_ERROR: bool = true;
    /// `command.search.field_weights`: name, summary, details, examples (BM25F).
    pub const SEARCH_FIELD_WEIGHTS: [f64; 4] = [2.0, 1.5, 1.0, 1.0];
    /// `command.search.bm25_k1`: the usual value.
    pub const SEARCH_BM25_K1: f64 = 1.2;
    /// `command.search.bm25_b`: the usual value.
    pub const SEARCH_BM25_B: f64 = 0.75;
    /// `command.search.stop_words`: a short English list of articles, prepositions and
    /// pronouns, present in almost every summary.
    pub const SEARCH_STOP_WORDS: &[&str] = &[
        "the", "a", "an", "of", "to", "in", "on", "for", "my", "this", "that", "with", "and", "or",
        "all", "it", "its", "is", "be", "by", "at", "from", "as", "into",
    ];
    /// The folder under the folder of data of the user that holds the kept copies.
    pub const BACKUP_SUBDIR: &str = "t3dd/backup";
    /// The folder under the folder of data of the user that holds the checkpoints of jobs.
    pub const CHECKPOINT_SUBDIR: &str = "t3dd/jobs";
}

/// The bounds of the settings, inclusive, as the facade declares them.
pub mod bounds {
    /// `link.max_waiting_calls`.
    pub const MAX_WAITING_CALLS: (u32, u32) = (1, 65_536);
    /// `command.boundary_budget_permille`; 0 is without limit.
    pub const BOUNDARY_BUDGET_PERMILLE: (u32, u32) = (0, 1000);
    /// `command.inbound_capacity`, `command.outbound_capacity`.
    pub const QUEUE_CAPACITY: (u32, u32) = (16, 65_536);
    /// `command.busy_retry_permille`.
    pub const BUSY_RETRY_PERMILLE: (u32, u32) = (1, 100_000);
    /// `command.suggestions`.
    pub const SUGGESTIONS: (u32, u32) = (0, 16);
    /// `command.batch_max_steps`.
    pub const BATCH_MAX_STEPS: (u32, u32) = (1, 100_000);
    /// `command.list_limit`: its upper bound is `command.list_limit_max`, checked by the
    /// declaration.
    pub const LIST_LIMIT: (u32, u32) = (1, 100_000);
    /// `command.list_limit_max`.
    pub const LIST_LIMIT_MAX: (u32, u32) = (1, 100_000);
    /// `event.max_subscriptions`.
    pub const EVENT_MAX_SUBSCRIPTIONS: (u32, u32) = (1, 4096);
    /// `event.read_limit`: its upper bound is `event.read_limit_max`, checked by the
    /// declaration.
    pub const EVENT_READ_LIMIT: (u32, u32) = (1, 1_048_576);
    /// `event.read_limit_max`.
    pub const EVENT_READ_LIMIT_MAX: (u32, u32) = (1, 1_048_576);
    /// `confirmation.ttl_ms`.
    pub const CONFIRMATION_TTL_MS: (u32, u32) = (1000, 86_400_000);
    /// `confirmation.max_pending`.
    pub const CONFIRMATION_MAX_PENDING: (u32, u32) = (1, 1024);
    /// `gesture.max_duration_ms`.
    pub const GESTURE_MAX_DURATION_MS: (u32, u32) = (1000, 86_400_000);
    /// `gesture.max_open`: per track.
    pub const GESTURE_MAX_OPEN: (u32, u32) = (1, 256);
    /// `history.max_steps`: per document.
    pub const HISTORY_MAX_STEPS: (u32, u32) = (1, 1_000_000);
    /// `history.max_bytes`: per document, 1 MiB to 16 GiB.
    pub const HISTORY_MAX_BYTES: (u64, u64) = (1 << 20, 16 << 30);
    /// `history.max_total_bytes`: from 4 MiB; its upper bound is `memory.allowed_bytes`,
    /// checked by the declaration.
    pub const HISTORY_MAX_TOTAL_BYTES_MIN: u64 = super::defaults::HISTORY_TOTAL_MIN_BYTES;
    /// `session.calls_capacity`: per track.
    pub const SESSION_CALLS_CAPACITY: (u32, u32) = (0, 1_048_576);
    /// `session.args_log_bytes`: per source, up to 1 GiB.
    pub const SESSION_ARGS_LOG_BYTES: (u64, u64) = (0, 1 << 30);
    /// `job.checkpoint_kept`: per job.
    pub const JOB_CHECKPOINT_KEPT: (u32, u32) = (1, 1024);
    /// `job.checkpoint_lock_grace_ms`: from one second to a day.
    pub const JOB_CHECKPOINT_LOCK_GRACE_MS: (u32, u32) = (1_000, 86_400_000);
    /// `job.wait_max_ms`, `event.read_wait_max_ms`.
    pub const WAIT_MAX_MS: (u32, u32) = (0, 3_599_000);
    /// `job.finished_kept`.
    pub const JOB_FINISHED_KEPT: (u32, u32) = (0, 4096);
    /// `job.max_running`: its places are taken at the freeze.
    pub const JOB_MAX_RUNNING: (u32, u32) = (1, 65_536);
    /// `event.ring_capacity`.
    pub const EVENT_RING_CAPACITY: (u32, u32) = (64, 1_048_576);
    /// `persist.backups_kept`: never zero kept copy.
    pub const PERSIST_BACKUPS_KEPT: (u32, u32) = (1, 100);
    /// `command.search.synonyms`: pairs.
    pub const SEARCH_SYNONYMS_MAX: usize = 4096;
    /// `command.search.stop_words`: words.
    pub const SEARCH_STOP_WORDS_MAX: usize = 256;
    /// Each of `command.search.field_weights`.
    pub const SEARCH_FIELD_WEIGHT: (f64, f64) = (0.0, 10.0);
    /// `command.search.bm25_k1`.
    pub const SEARCH_BM25_K1: (f64, f64) = (0.0, 3.0);
    /// `command.search.bm25_b`.
    pub const SEARCH_BM25_B: (f64, f64) = (0.0, 1.0);
}

/// How the files of a `persist` write are made durable (`persist.sync`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PersistSync {
    /// Every temporary, copy and record synced, then the folders: the default, measured.
    #[default]
    Full,
    /// Nothing synced: trials and benches only.
    None,
}

/// How the search folds a word (`command.search.stemming`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Stemming {
    /// The English plural brought back to the singular: the domains are singular.
    #[default]
    Plural,
    /// Words as written.
    None,
}

/// The settings of the search, read when the catalogue is frozen.
#[derive(Clone, PartialEq, Debug)]
pub struct SearchSettings {
    /// `command.search.synonyms`: pairs of common words and words of the catalogue; they
    /// widen the query, never the index.
    pub synonyms: Vec<(String, String)>,
    /// `command.search.stemming`.
    pub stemming: Stemming,
    /// `command.search.stop_words`.
    pub stop_words: Vec<String>,
    /// `command.search.field_weights`: name, summary, details, examples.
    pub field_weights: [f64; 4],
    /// `command.search.bm25_k1`.
    pub bm25_k1: f64,
    /// `command.search.bm25_b`.
    pub bm25_b: f64,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            synonyms: Vec::new(),
            stemming: Stemming::Plural,
            stop_words: defaults::SEARCH_STOP_WORDS
                .iter()
                .map(|word| (*word).to_owned())
                .collect(),
            field_weights: defaults::SEARCH_FIELD_WEIGHTS,
            bm25_k1: defaults::SEARCH_BM25_K1,
            bm25_b: defaults::SEARCH_BM25_B,
        }
    }
}

/// The plain values of the global settings this crate reads, as the facade hands them.
#[derive(Clone, PartialEq, Debug)]
pub struct CommandSettingsValues {
    /// `link.max_waiting_calls`.
    pub max_waiting_calls: u32,
    /// `command.inbound_capacity`: calls per track.
    pub inbound_capacity: u32,
    /// `command.outbound_capacity`: envelopes.
    pub outbound_capacity: u32,
    /// `command.suggestions`: near names given for an unknown command.
    pub suggestions: u32,
    /// `command.batch_max_steps`.
    pub batch_max_steps: u32,
    /// `command.list_limit`.
    pub list_limit: u32,
    /// `command.list_limit_max`.
    pub list_limit_max: u32,
    /// `job.wait_max_ms`.
    pub job_wait_max_ms: u32,
    /// `job.finished_kept`.
    pub job_finished_kept: u32,
    /// `job.max_running`: the jobs running or paused at once; the table of jobs takes its
    /// places at the freeze, a lower value applies at once.
    pub job_max_running: u32,
    /// `job.checkpoint_kept`.
    pub job_checkpoint_kept: u32,
    /// `job.checkpoint_lock_grace_ms`.
    pub job_checkpoint_lock_grace_ms: u32,
    /// `event.ring_capacity`.
    pub event_ring_capacity: u32,
    /// `event.max_subscriptions`.
    pub event_max_subscriptions: u32,
    /// `event.read_limit`.
    pub event_read_limit: u32,
    /// `event.read_limit_max`.
    pub event_read_limit_max: u32,
    /// `event.read_wait_max_ms`.
    pub event_read_wait_max_ms: u32,
    /// `confirmation.ttl_ms`.
    pub confirmation_ttl_ms: u32,
    /// `confirmation.max_pending`.
    pub confirmation_max_pending: u32,
    /// `gesture.max_duration_ms`.
    pub gesture_max_duration_ms: u32,
    /// `gesture.max_open`.
    pub gesture_max_open: u32,
    /// `history.max_steps`.
    pub history_max_steps: u32,
    /// `history.max_bytes`.
    pub history_max_bytes: u64,
    /// `history.max_total_bytes`.
    pub history_max_total_bytes: u64,
    /// `session.calls_capacity`.
    pub session_calls_capacity: u32,
    /// `session.calls_file`: none by default.
    pub session_calls_file: Option<PathBuf>,
    /// `session.args_log_bytes`.
    pub session_args_log_bytes: u64,
    /// `persist.backups_kept`.
    pub persist_backups_kept: u32,
    /// `persist.sync`.
    pub persist_sync: PersistSync,
    /// `persist.backup_dir`: derived from the fact `os.user_data_dir`; absent when the
    /// system gives no folder of data (`persist.no_data_dir`).
    pub persist_backup_dir: Option<PathBuf>,
    /// `job.checkpoint_dir`: derived from the same fact.
    pub job_checkpoint_dir: Option<PathBuf>,
    /// `script.stop_on_error`.
    pub script_stop_on_error: bool,
    /// The settings of the search.
    pub search: SearchSettings,
}

impl CommandSettingsValues {
    /// Every default, the folders derived from the folder of data of the user (the fact
    /// `os.user_data_dir`, absent when the system gives none) and the bound of the history
    /// from the memory allowed to the process (`memory.allowed_bytes`).
    pub fn with_rules(user_data_dir: Option<PathBuf>, memory_allowed_bytes: u64) -> Self {
        Self {
            max_waiting_calls: defaults::MAX_WAITING_CALLS,
            inbound_capacity: defaults::INBOUND_CAPACITY,
            outbound_capacity: defaults::OUTBOUND_CAPACITY,
            suggestions: defaults::SUGGESTIONS,
            batch_max_steps: defaults::BATCH_MAX_STEPS,
            list_limit: defaults::LIST_LIMIT,
            list_limit_max: defaults::LIST_LIMIT_MAX,
            job_wait_max_ms: defaults::JOB_WAIT_MAX_MS,
            job_finished_kept: defaults::JOB_FINISHED_KEPT,
            job_max_running: defaults::JOB_MAX_RUNNING,
            job_checkpoint_kept: defaults::JOB_CHECKPOINT_KEPT,
            job_checkpoint_lock_grace_ms: defaults::JOB_CHECKPOINT_LOCK_GRACE_MS,
            event_ring_capacity: defaults::EVENT_RING_CAPACITY,
            event_max_subscriptions: defaults::EVENT_MAX_SUBSCRIPTIONS,
            event_read_limit: defaults::EVENT_READ_LIMIT,
            event_read_limit_max: defaults::EVENT_READ_LIMIT_MAX,
            event_read_wait_max_ms: defaults::EVENT_READ_WAIT_MAX_MS,
            confirmation_ttl_ms: defaults::CONFIRMATION_TTL_MS,
            confirmation_max_pending: defaults::CONFIRMATION_MAX_PENDING,
            gesture_max_duration_ms: defaults::GESTURE_MAX_DURATION_MS,
            gesture_max_open: defaults::GESTURE_MAX_OPEN,
            history_max_steps: defaults::HISTORY_MAX_STEPS,
            history_max_bytes: defaults::HISTORY_MAX_BYTES,
            history_max_total_bytes: history_total_bytes_rule(memory_allowed_bytes),
            session_calls_capacity: defaults::SESSION_CALLS_CAPACITY,
            session_calls_file: None,
            session_args_log_bytes: defaults::SESSION_ARGS_LOG_BYTES,
            persist_backups_kept: defaults::PERSIST_BACKUPS_KEPT,
            persist_sync: PersistSync::Full,
            persist_backup_dir: user_data_dir
                .as_ref()
                .map(|dir| dir.join(defaults::BACKUP_SUBDIR)),
            job_checkpoint_dir: user_data_dir.map(|dir| dir.join(defaults::CHECKPOINT_SUBDIR)),
            script_stop_on_error: defaults::SCRIPT_STOP_ON_ERROR,
            search: SearchSettings::default(),
        }
    }
}

/// The rule of `history.max_total_bytes`: an eighth of the memory allowed to the process,
/// at least the lower bound.
pub fn history_total_bytes_rule(memory_allowed_bytes: u64) -> u64 {
    (memory_allowed_bytes / defaults::HISTORY_TOTAL_SHARE_DIVISOR)
        .max(defaults::HISTORY_TOTAL_MIN_BYTES)
}

/// The fields of `CommandSettingsValues` that changed, one bit each, by the rank of
/// `SettingField`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct CommandSettingsChanged(pub u64);

impl CommandSettingsChanged {
    /// Every field.
    pub const ALL: Self = Self(u64::MAX);

    /// Whether the field of rank `field` changed.
    pub const fn has(self, field: SettingField) -> bool {
        self.0 & (1 << field as u64) != 0
    }

    /// With the field of rank `field`.
    pub const fn with(self, field: SettingField) -> Self {
        Self(self.0 | (1 << field as u64))
    }
}

/// The fields of `CommandSettingsValues`, by rank: the bit of each in
/// `CommandSettingsChanged`. A rank, not an order of the structure: a field added takes the
/// next rank.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum SettingField {
    /// `command.inbound_capacity`.
    InboundCapacity,
    /// `command.outbound_capacity`.
    OutboundCapacity,
    /// `command.suggestions`.
    Suggestions,
    /// `command.batch_max_steps`.
    BatchMaxSteps,
    /// `command.list_limit`.
    ListLimit,
    /// `command.list_limit_max`.
    ListLimitMax,
    /// `job.wait_max_ms`.
    JobWaitMaxMs,
    /// `job.finished_kept`.
    JobFinishedKept,
    /// `job.checkpoint_kept`.
    JobCheckpointKept,
    /// `event.ring_capacity`.
    EventRingCapacity,
    /// `event.max_subscriptions`.
    EventMaxSubscriptions,
    /// `event.read_limit`.
    EventReadLimit,
    /// `event.read_limit_max`.
    EventReadLimitMax,
    /// `event.read_wait_max_ms`.
    EventReadWaitMaxMs,
    /// `confirmation.ttl_ms`.
    ConfirmationTtlMs,
    /// `confirmation.max_pending`.
    ConfirmationMaxPending,
    /// `gesture.max_duration_ms`.
    GestureMaxDurationMs,
    /// `gesture.max_open`.
    GestureMaxOpen,
    /// `history.max_steps`.
    HistoryMaxSteps,
    /// `history.max_bytes`.
    HistoryMaxBytes,
    /// `history.max_total_bytes`.
    HistoryMaxTotalBytes,
    /// `session.calls_capacity`.
    SessionCallsCapacity,
    /// `session.calls_file`.
    SessionCallsFile,
    /// `session.args_log_bytes`.
    SessionArgsLogBytes,
    /// `persist.backups_kept`.
    PersistBackupsKept,
    /// `persist.sync`.
    PersistSync,
    /// `persist.backup_dir`.
    PersistBackupDir,
    /// `job.checkpoint_dir`.
    JobCheckpointDir,
    /// `script.stop_on_error`.
    ScriptStopOnError,
    /// The settings of the search (applied at the next freeze).
    Search,
    /// `job.max_running`.
    JobMaxRunning,
    /// `link.max_waiting_calls`.
    MaxWaitingCalls,
    /// `job.checkpoint_lock_grace_ms`.
    JobCheckpointLockGraceMs,
}

/// The bytes a path setting may hold: the long paths of Windows (32 767 units), the
/// largest of the systems served; a path longer than that is refused by every system.
pub const PATH_SETTING_MAX_BYTES: usize = 32 * 1024;

/// Why a path setting is refused.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PathRefusal {
    /// Longer than `PATH_SETTING_MAX_BYTES`.
    TooLong,
    /// Not text: the settings, the files and the messages of the engine are UTF-8.
    NotText,
}

impl PathRefusal {
    /// The refusal of `path`, if any.
    pub fn of(path: &std::path::Path) -> Option<Self> {
        Self::text(path).err()
    }

    /// The text of `path`, or why it is refused.
    fn text(path: &std::path::Path) -> Result<&str, Self> {
        let text = path.to_str().ok_or(Self::NotText)?;
        if text.len() > PATH_SETTING_MAX_BYTES {
            return Err(Self::TooLong);
        }
        Ok(text)
    }

    /// The refusal of `path`, if any, with its code: what the declaration of a path
    /// setting runs when it is written, so that the refusal reaches its writer.
    pub fn check(path: &std::path::Path) -> Result<(), crate::error::CommandError> {
        match Self::of(path) {
            None => Ok(()),
            Some(Self::NotText) => Err(crate::error::built(
                crate::codes::PATH_NOT_TEXT,
                format!("the path {} is not text", path.display()),
            )),
            Some(Self::TooLong) => Err(crate::error::built(
                crate::codes::LIMIT_EXCEEDED,
                format!("a path setting holds at most {PATH_SETTING_MAX_BYTES} bytes"),
            )),
        }
    }
}

/// The words of a cell of a path: its length, then its bytes.
const PATH_CELL_WORDS: usize = 1 + PATH_SETTING_MAX_BYTES / 8;

/// A path setting, written by one writer and read by copy without a lock: a stamp, odd while
/// written, then the length and the bytes in atomic words. A read sees the stamp even and
/// unchanged around its copy, or reads again. Nothing allocates on the writer's side.
pub(crate) struct PathCell {
    stamp: AtomicU64,
    words: Box<[AtomicU64]>,
}

impl PathCell {
    /// A cell holding `path`.
    pub(crate) fn new(path: Option<&PathBuf>) -> Self {
        let cell = Self {
            stamp: AtomicU64::new(0),
            words: (0..PATH_CELL_WORDS).map(|_| AtomicU64::new(0)).collect(),
        };
        // A path refused leaves the cell empty: the declaration refused it before.
        let _refused = cell.write(path);
        cell
    }

    /// Writes `path` (none: empty). A path refused (`PathRefusal`) is not written: the
    /// cell keeps its value, and the refusal is given back.
    pub(crate) fn write(&self, path: Option<&PathBuf>) -> Result<(), PathRefusal> {
        let bytes = match path {
            None => &[][..],
            Some(path) => PathRefusal::text(path)?.as_bytes(),
        };
        let stamp = self.stamp.load(Ordering::Relaxed);
        self.stamp.store(stamp | 1, Ordering::Relaxed);
        core::sync::atomic::fence(Ordering::Release);
        let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.words[0].store(length, Ordering::Relaxed);
        for (word, chunk) in self.words[1..].iter().zip(bytes.chunks(8)) {
            let mut eight = [0_u8; 8];
            eight[..chunk.len()].copy_from_slice(chunk);
            word.store(u64::from_le_bytes(eight), Ordering::Relaxed);
        }
        self.stamp.store((stamp | 1) + 1, Ordering::Release);
        Ok(())
    }

    /// Reads the path, off the frame.
    pub(crate) fn read(&self) -> Option<PathBuf> {
        loop {
            let before = self.stamp.load(Ordering::Acquire);
            if before & 1 == 1 {
                core::hint::spin_loop();
                continue;
            }
            let length = usize::try_from(self.words[0].load(Ordering::Relaxed))
                .unwrap_or(usize::MAX)
                .min(PATH_SETTING_MAX_BYTES);
            let mut bytes = Vec::with_capacity(length);
            for word in self.words[1..].iter().take(length.div_ceil(8)) {
                bytes.extend_from_slice(&word.load(Ordering::Relaxed).to_le_bytes());
            }
            bytes.truncate(length);
            core::sync::atomic::fence(Ordering::Acquire);
            if self.stamp.load(Ordering::Relaxed) != before {
                continue;
            }
            if bytes.is_empty() {
                return None;
            }
            return String::from_utf8(bytes).ok().map(PathBuf::from);
        }
    }
}

/// The global settings, live: atomic words read without a lock, written by
/// `Registry::apply_settings`.
pub(crate) struct LiveSettings {
    pub(crate) max_waiting_calls: AtomicU32,
    pub(crate) suggestions: AtomicU32,
    pub(crate) batch_max_steps: AtomicU32,
    pub(crate) list_limit: AtomicU32,
    pub(crate) list_limit_max: AtomicU32,
    pub(crate) job_wait_max_ms: AtomicU32,
    pub(crate) job_finished_kept: AtomicU32,
    pub(crate) job_max_running: AtomicU32,
    pub(crate) job_checkpoint_kept: AtomicU32,
    pub(crate) job_checkpoint_lock_grace_ms: AtomicU32,
    pub(crate) event_ring_capacity: AtomicU32,
    pub(crate) event_max_subscriptions: AtomicU32,
    pub(crate) event_read_limit: AtomicU32,
    pub(crate) event_read_limit_max: AtomicU32,
    pub(crate) event_read_wait_max_ms: AtomicU32,
    pub(crate) confirmation_ttl_ms: AtomicU32,
    pub(crate) confirmation_max_pending: AtomicU32,
    pub(crate) gesture_max_duration_ms: AtomicU32,
    pub(crate) gesture_max_open: AtomicU32,
    pub(crate) history_max_steps: AtomicU32,
    pub(crate) history_max_bytes: AtomicU64,
    pub(crate) history_max_total_bytes: AtomicU64,
    pub(crate) session_calls_capacity: AtomicU32,
    pub(crate) session_args_log_bytes: AtomicU64,
    pub(crate) persist_backups_kept: AtomicU32,
    pub(crate) persist_sync_full: AtomicBool,
    pub(crate) script_stop_on_error: AtomicBool,
    pub(crate) inbound_capacity: AtomicU32,
    pub(crate) outbound_capacity: AtomicU32,
    pub(crate) persist_backup_dir: PathCell,
    pub(crate) job_checkpoint_dir: PathCell,
    pub(crate) session_calls_file: PathCell,
}

impl LiveSettings {
    /// The live settings of `values`.
    pub(crate) fn new(values: &CommandSettingsValues) -> Self {
        let live = Self {
            max_waiting_calls: AtomicU32::new(0),
            suggestions: AtomicU32::new(0),
            batch_max_steps: AtomicU32::new(0),
            list_limit: AtomicU32::new(0),
            list_limit_max: AtomicU32::new(0),
            job_wait_max_ms: AtomicU32::new(0),
            job_finished_kept: AtomicU32::new(0),
            job_max_running: AtomicU32::new(0),
            job_checkpoint_kept: AtomicU32::new(0),
            job_checkpoint_lock_grace_ms: AtomicU32::new(0),
            event_ring_capacity: AtomicU32::new(0),
            event_max_subscriptions: AtomicU32::new(0),
            event_read_limit: AtomicU32::new(0),
            event_read_limit_max: AtomicU32::new(0),
            event_read_wait_max_ms: AtomicU32::new(0),
            confirmation_ttl_ms: AtomicU32::new(0),
            confirmation_max_pending: AtomicU32::new(0),
            gesture_max_duration_ms: AtomicU32::new(0),
            gesture_max_open: AtomicU32::new(0),
            history_max_steps: AtomicU32::new(0),
            history_max_bytes: AtomicU64::new(0),
            history_max_total_bytes: AtomicU64::new(0),
            session_calls_capacity: AtomicU32::new(0),
            session_args_log_bytes: AtomicU64::new(0),
            persist_backups_kept: AtomicU32::new(0),
            persist_sync_full: AtomicBool::new(true),
            script_stop_on_error: AtomicBool::new(true),
            inbound_capacity: AtomicU32::new(0),
            outbound_capacity: AtomicU32::new(0),
            // Empty until `apply` writes every field below.
            persist_backup_dir: PathCell::new(None),
            job_checkpoint_dir: PathCell::new(None),
            session_calls_file: PathCell::new(None),
        };
        // The values of the construction passed the declaration: none is refused here.
        let _refused = live.apply(values, CommandSettingsChanged::ALL);
        live
    }

    /// Applies the changed fields of `values`. Never allocates. The path fields refused
    /// (`PathRefusal`), which keep their value.
    pub(crate) fn apply(
        &self,
        values: &CommandSettingsValues,
        changed: CommandSettingsChanged,
    ) -> CommandSettingsChanged {
        use SettingField as F;
        let words: [(F, &AtomicU32, u32); 24] = [
            (
                F::MaxWaitingCalls,
                &self.max_waiting_calls,
                values.max_waiting_calls,
            ),
            (F::Suggestions, &self.suggestions, values.suggestions),
            (
                F::BatchMaxSteps,
                &self.batch_max_steps,
                values.batch_max_steps,
            ),
            (F::ListLimit, &self.list_limit, values.list_limit),
            (F::ListLimitMax, &self.list_limit_max, values.list_limit_max),
            (
                F::JobWaitMaxMs,
                &self.job_wait_max_ms,
                values.job_wait_max_ms,
            ),
            (
                F::JobFinishedKept,
                &self.job_finished_kept,
                values.job_finished_kept,
            ),
            (
                F::JobCheckpointKept,
                &self.job_checkpoint_kept,
                values.job_checkpoint_kept,
            ),
            (
                F::JobCheckpointLockGraceMs,
                &self.job_checkpoint_lock_grace_ms,
                values.job_checkpoint_lock_grace_ms,
            ),
            (
                F::EventRingCapacity,
                &self.event_ring_capacity,
                values.event_ring_capacity,
            ),
            (
                F::EventMaxSubscriptions,
                &self.event_max_subscriptions,
                values.event_max_subscriptions,
            ),
            (
                F::EventReadLimit,
                &self.event_read_limit,
                values.event_read_limit,
            ),
            (
                F::EventReadLimitMax,
                &self.event_read_limit_max,
                values.event_read_limit_max,
            ),
            (
                F::EventReadWaitMaxMs,
                &self.event_read_wait_max_ms,
                values.event_read_wait_max_ms,
            ),
            (
                F::ConfirmationTtlMs,
                &self.confirmation_ttl_ms,
                values.confirmation_ttl_ms,
            ),
            (
                F::ConfirmationMaxPending,
                &self.confirmation_max_pending,
                values.confirmation_max_pending,
            ),
            (
                F::GestureMaxDurationMs,
                &self.gesture_max_duration_ms,
                values.gesture_max_duration_ms,
            ),
            (
                F::GestureMaxOpen,
                &self.gesture_max_open,
                values.gesture_max_open,
            ),
            (
                F::HistoryMaxSteps,
                &self.history_max_steps,
                values.history_max_steps,
            ),
            (
                F::SessionCallsCapacity,
                &self.session_calls_capacity,
                values.session_calls_capacity,
            ),
            (
                F::PersistBackupsKept,
                &self.persist_backups_kept,
                values.persist_backups_kept,
            ),
            (
                F::InboundCapacity,
                &self.inbound_capacity,
                values.inbound_capacity,
            ),
            (
                F::OutboundCapacity,
                &self.outbound_capacity,
                values.outbound_capacity,
            ),
            (
                F::JobMaxRunning,
                &self.job_max_running,
                values.job_max_running,
            ),
        ];
        for (field, word, value) in words {
            if changed.has(field) {
                word.store(value, Ordering::Relaxed);
            }
        }
        let wide: [(F, &AtomicU64, u64); 3] = [
            (
                F::HistoryMaxBytes,
                &self.history_max_bytes,
                values.history_max_bytes,
            ),
            (
                F::HistoryMaxTotalBytes,
                &self.history_max_total_bytes,
                values.history_max_total_bytes,
            ),
            (
                F::SessionArgsLogBytes,
                &self.session_args_log_bytes,
                values.session_args_log_bytes,
            ),
        ];
        for (field, word, value) in wide {
            if changed.has(field) {
                word.store(value, Ordering::Relaxed);
            }
        }
        if changed.has(F::PersistSync) {
            self.persist_sync_full
                .store(values.persist_sync == PersistSync::Full, Ordering::Relaxed);
        }
        if changed.has(F::ScriptStopOnError) {
            self.script_stop_on_error
                .store(values.script_stop_on_error, Ordering::Relaxed);
        }
        let mut refused = CommandSettingsChanged::default();
        for (field, cell, value) in [
            (
                F::PersistBackupDir,
                &self.persist_backup_dir,
                &values.persist_backup_dir,
            ),
            (
                F::JobCheckpointDir,
                &self.job_checkpoint_dir,
                &values.job_checkpoint_dir,
            ),
            (
                F::SessionCallsFile,
                &self.session_calls_file,
                &values.session_calls_file,
            ),
        ] {
            if changed.has(field) && cell.write(value.as_ref()).is_err() {
                refused.0 |= 1 << field as u32;
            }
        }
        refused
    }

    /// A number, read.
    pub(crate) fn get(word: &AtomicU32) -> u32 {
        word.load(Ordering::Relaxed)
    }

    /// The way of syncing, read.
    pub(crate) fn persist_sync(&self) -> PersistSync {
        if self.persist_sync_full.load(Ordering::Relaxed) {
            PersistSync::Full
        } else {
            PersistSync::None
        }
    }
}

/// The two settings of scope `track` of the boundary, read by node 1 from the version of
/// settings applied to the world of its track, with the duration of a step of the track.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BoundaryBudget {
    /// `command.boundary_budget_permille`: thousandths of a step for the commands of the
    /// surfaces; 0 is without limit.
    pub budget_permille: u32,
    /// `command.busy_retry_permille`: the delay advised with `busy`, in thousandths of a
    /// step.
    pub busy_retry_permille: u32,
    /// The duration of one step of the track, in nanoseconds.
    pub step_ns: u64,
}

impl BoundaryBudget {
    /// The defaults, for a step of `step_ns`.
    pub const fn with_defaults(step_ns: u64) -> Self {
        Self {
            budget_permille: defaults::BOUNDARY_BUDGET_PERMILLE,
            busy_retry_permille: defaults::BUSY_RETRY_PERMILLE,
            step_ns,
        }
    }

    /// The budget of the boundary in nanoseconds; `None` without limit.
    pub fn budget_ns(self) -> Option<u64> {
        (self.budget_permille != 0).then(|| permille_of(self.step_ns, self.budget_permille))
    }

    /// The delay advised with `busy`, in milliseconds, rounded up.
    pub fn retry_after_ms(self) -> u64 {
        permille_of(self.step_ns, self.busy_retry_permille).div_ceil(NS_PER_MS)
    }
}

/// Nanoseconds in a millisecond.
pub(crate) const NS_PER_MS: u64 = 1_000_000;

/// Thousandths in a whole.
const PERMILLE: u64 = 1000;

/// `permille` thousandths of `value`, without overflow.
fn permille_of(value: u64, permille: u32) -> u64 {
    u64::try_from(u128::from(value) * u128::from(permille) / u128::from(PERMILLE))
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_cell_keeps_the_newest_path() {
        let first = PathBuf::from("/data/t3dd/backup");
        let cell = PathCell::new(Some(&first));
        assert_eq!(cell.read(), Some(first));
        let second = PathBuf::from("/elsewhere/backup");
        assert_eq!(cell.write(Some(&second)), Ok(()));
        assert_eq!(cell.read(), Some(second.clone()));
        // A long path of Windows fits; past the cell, refused.
        let windows = PathBuf::from("x".repeat(32_767));
        assert_eq!(cell.write(Some(&windows)), Ok(()));
        assert_eq!(cell.read(), Some(windows.clone()));
        let long = PathBuf::from("x".repeat(PATH_SETTING_MAX_BYTES + 1));
        assert_eq!(cell.write(Some(&long)), Err(PathRefusal::TooLong));
        assert_eq!(cell.read(), Some(windows));
        assert_eq!(cell.write(Some(&second)), Ok(()));
        assert_eq!(cell.write(None), Ok(()));
        assert_eq!(cell.read(), None);
        assert!(PathRefusal::check(&long).is_err());
        assert!(PathRefusal::check(&second).is_ok());
    }

    #[test]
    fn budget_is_a_share_of_the_step() {
        let step = 8_333_333;
        let budget = BoundaryBudget::with_defaults(step);
        assert_eq!(budget.budget_ns(), Some(249_999));
        assert_eq!(budget.retry_after_ms(), 9);
        let unlimited = BoundaryBudget {
            budget_permille: 0,
            ..budget
        };
        assert_eq!(unlimited.budget_ns(), None);
    }

    #[test]
    fn history_bound_is_an_eighth_of_the_memory() {
        assert_eq!(history_total_bytes_rule(8 << 30), 1 << 30);
        assert_eq!(
            history_total_bytes_rule(0),
            defaults::HISTORY_TOTAL_MIN_BYTES
        );
    }
}

//! The values of the settings this crate reads (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md §9.4), as plain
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
//! `command.busy_retry_permille`, `command.undo_wait_permille`, `command.play.*`) do not come
//! here: node 1 reads them in the version applied to the world of its track and hands them in
//! `BoundaryInput`.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::path::PathBuf;

use t3dd_base::{KIB, NS_PER_MS, NS_PER_SECOND, PERMILLE};

/// Fixed (math): thousandths in a whole, `t3dd_base::PERMILLE` in the width of the settings
/// written per mille.
pub(crate) const PERMILLE_WHOLE: u32 = t3dd_base::PERMILLE_U32;

/// Fixed (math): bytes in a kibibyte, `t3dd_base::KIB` in the width of a length in memory,
/// narrowed exactly at compile time.
const KIB_BYTES: usize = t3dd_base::exact_usize_of_u64(KIB);

/// The defaults of the settings, each written once, with its reason in the table of §9.4: the
/// declaration of the facade (`CommandCoreSettings`) names these constants, never a copy
/// (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md,
/// point 7). None depends on the machine.
pub mod defaults {
    use t3dd_base::MIB;

    /// Setting default (command.max_waiting_calls): a few dozen agents, each with a few
    /// waits, per source.
    pub const MAX_WAITING_CALLS: u32 = 256;
    /// Setting default (command.boundary_budget_permille): 3 % of a step, 97 % left to the
    /// systems.
    pub const BOUNDARY_BUDGET_PERMILLE: u32 = 30;
    /// Setting default (command.inbound_capacity): a burst of an agent of a few hundred calls
    /// fits.
    pub const INBOUND_CAPACITY: u32 = 1024;
    /// Setting default (command.outbound_capacity): it only sets how often envelopes wait,
    /// never the correctness.
    pub const OUTBOUND_CAPACITY: u32 = 1024;
    /// Setting default (command.busy_retry_permille): a place frees at the next boundary at
    /// the latest, one step.
    pub const BUSY_RETRY_PERMILLE: u32 = super::PERMILLE_WHOLE;
    /// Setting default (command.undo_wait_permille): half the queue for the calls that wait for a
    /// long undo, a burst of an agent of a few hundred calls; the other half always left to the
    /// calls on the other documents.
    pub const UNDO_WAIT_PERMILLE: u32 = super::PERMILLE_WHOLE / 2;
    /// Setting default (command.play.max_per_second): several devices and continuous inputs
    /// of an honest player.
    pub const PLAY_MAX_PER_SECOND: u32 = 600;
    /// Setting default (command.play.max_lead_ms): a round trip of 200 ms and its margin.
    pub const PLAY_MAX_LEAD_MS: u32 = 250;
    /// Setting default (command.play.max_players): split screen, local tests, a channel of a
    /// shooter.
    pub const PLAY_MAX_PLAYERS: u32 = 64;
    /// Setting default (command.play.seq_sources_per_player): a connection, a replay, two in
    /// reserve.
    pub const PLAY_SEQ_SOURCES_PER_PLAYER: u32 = 4;

    /// Setting default (command.play.held_per_player): the ten fingers of a person on a keyboard,
    /// with the buttons of a mouse and of a pad, several times over.
    pub const PLAY_HELD_PER_PLAYER: u32 = 64;
    /// Setting default (command.suggestions): enough for a typo, little for the context of an
    /// agent.
    pub const SUGGESTIONS: u32 = 3;
    /// Setting default (command.batch_max_steps): a batch applies at one boundary.
    pub const BATCH_MAX_STEPS: u32 = 1000;
    /// Setting default (command.request_keys_kept): the calls a client may have to call again
    /// after a cut or a wait that ran out, with room.
    pub const REQUEST_KEYS_KEPT: u32 = 256;
    /// Setting default (command.request_keys_bytes): the answers of the calls that write are
    /// the effective state after their application, of the order of a KiB; 256 keys of a page
    /// of the catalogue (64 KiB) make 16 MiB.
    pub const REQUEST_KEYS_BYTES: u64 = 16 * MIB;
    /// Setting default (command.list_limit): a page of the index under 10 KiB.
    pub const LIST_LIMIT: u32 = 100;
    /// Setting default (command.list_limit_max): an answer under 100 KiB.
    pub const LIST_LIMIT_MAX: u32 = 1000;
    /// Setting default (job.wait_max_ms): a wait under a transport delay of 60 s.
    pub const JOB_WAIT_MAX_MS: u32 = 50_000;
    /// Setting default (command.stop_wait_max_ms): calls that do not move for a second are
    /// held by a reader that reads no more; a person who asked the stop waits no longer than
    /// that for it.
    pub const STOP_WAIT_MAX_MS: u32 = 1000;
    /// Setting default (job.finished_kept): an agent coming back late reads the end.
    pub const JOB_FINISHED_KEPT: u32 = 20;
    /// Setting default (job.max_running): as many jobs as calls a track holds, so that a
    /// burst of jobs finds its places.
    pub const JOB_MAX_RUNNING: u32 = INBOUND_CAPACITY;
    /// Setting default (job.checkpoint_kept): the last cut renders, without filling the
    /// disk.
    pub const JOB_CHECKPOINT_KEPT: u32 = 4;
    /// Setting default (event.ring_capacity): a few seconds of a frequent topic.
    pub const EVENT_RING_CAPACITY: u32 = 1024;
    /// Setting default (event.max_subscriptions): a few subscriptions per client.
    pub const EVENT_MAX_SUBSCRIPTIONS: u32 = 64;
    /// Setting default (event.source_subscriptions_divisor): a quarter of the places of a topic
    /// for one connection: a reader follows a few topics, and the other connections keep places.
    pub const EVENT_SOURCE_SUBSCRIPTIONS_DIVISOR: u32 = 4;
    /// Setting default (event.max_source_subscriptions): the rule at the defaults of
    /// `event.max_subscriptions` and `event.source_subscriptions_divisor`. At most
    /// `event.max_subscriptions`, checked by `event.*`; at equality, one connection alone may
    /// take every place of a topic.
    pub const EVENT_MAX_SOURCE_SUBSCRIPTIONS: u32 = super::source_subscriptions_rule(
        EVENT_MAX_SUBSCRIPTIONS,
        EVENT_SOURCE_SUBSCRIPTIONS_DIVISOR,
    );
    /// Setting default (event.read_limit): a few seconds of a frequent topic per read.
    pub const EVENT_READ_LIMIT: u32 = 256;
    /// Setting default (event.read_limit_max): a default ring in four reads.
    pub const EVENT_READ_LIMIT_MAX: u32 = 4096;
    /// Setting default (event.read_wait_max_ms): as `job.wait_max_ms`.
    pub const EVENT_READ_WAIT_MAX_MS: u32 = 50_000;
    /// Setting default (event.sort_interval_us): the millisecond granularity of the timers of
    /// tokio (`tokio::time::sleep`).
    pub const EVENT_SORT_INTERVAL_US: u32 = 1_000;
    /// Setting default (command.local.envelope_reserve): a continuous gesture sends a call per
    /// image, answered at the boundary of the next and read by the window at most an image
    /// later; four images in flight make at most four calls in flight; twice that lets two
    /// gestures pass at once (the camera and a slider) without a miss.
    pub const LOCAL_ENVELOPE_RESERVE: u32 = 8;
    /// Setting default (command.local.sources_max): the editor holds six local sources (the
    /// link of its host, its session, the module of the window, the view in space, the debugging,
    /// the reader of the schema at the start); sixteen leave room for its next readers and for the
    /// tools in the same process; the index costs a place each, a line of cache (`CacheAligned`,
    /// 128 bytes on the machine of measure) holding its words, the queues are made at an opening
    /// only.
    pub const LOCAL_SOURCES_MAX: u32 = 16;
    /// Setting default (command.local.answers_capacity): a call holds at most four places (its
    /// answer, a confirmation, a job, an end on an event); 64 leave sixteen calls in flight at
    /// worst, more than the reserve and than a burst of a window, which reads a page of settings
    /// in a few tens of calls answered mostly at once; the queue and its overflow, 16 bytes a case
    /// each (a stamp and a box), make 2 KiB per local source open.
    pub const LOCAL_ANSWERS_CAPACITY: u32 = 64;
    /// Setting default (command.provider.read_bytes_max): the greatest output a provider makes
    /// read is a catalogue, read whole before its names are sorted (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md,
    /// §3.14.1); measured on 2026-12-13, the catalogue of the tooling makes 60 941
    /// bytes with texts and that of a host of the engine 347 801; 16 MiB leave twenty-five times
    /// the estimate of the catalogue of the tool `t3dd` (650 KiB); to measure by
    /// `bench/editeur-reglages`.
    pub const PROVIDER_READ_BYTES_MAX: u64 = 16 * MIB;
    /// Setting default (command.provider.commands_max): the table of the federated names keeps
    /// each name inscribed, about 16 bytes a place (16 KiB at the default); the tooling inscribes 19
    /// commands, the tool `t3dd` a hundred at most: 1 024 is more than eight times both.
    pub const PROVIDER_COMMANDS_MAX: u32 = 1_024;
    /// Setting default (command.value_max_bytes): a value of a component, of a resource or of
    /// an event makes a few hundred bytes; 1 MiB leaves thousands of times that, and a heavier
    /// datum is an asset.
    pub const VALUE_MAX_BYTES: u64 = MIB;
    /// Setting default (confirmation.ttl_ms): the time a person reads a plan and answers.
    pub const CONFIRMATION_TTL_MS: u32 = 300_000;
    /// Setting default (confirmation.max_pending): a person decides a few requests at a time.
    pub const CONFIRMATION_MAX_PENDING: u32 = 16;
    /// Setting default (gesture.max_duration_ms): ten minutes cover an interrupted input.
    pub const GESTURE_MAX_DURATION_MS: u32 = 600_000;
    /// Setting default (gesture.max_open): a person holds one gesture at a time, and a
    /// margin.
    pub const GESTURE_MAX_OPEN: u32 = 8;
    /// Setting default (history.max_steps): the true bound is in bytes.
    pub const HISTORY_MAX_STEPS: u32 = 1000;
    /// Setting default (history.max_slices): about half an hour of steps at sixty per second,
    /// far past what an undo that ends takes.
    pub const HISTORY_MAX_SLICES: u32 = 100_000;
    /// Setting default (history.max_bytes): 64 MiB per document.
    pub const HISTORY_MAX_BYTES: u64 = 64 * MIB;
    /// Setting default (history.total_memory_permille): the share of the memory allowed to
    /// the process that every history may take, an eighth, so that the history never takes
    /// the room of the world on a small machine.
    pub const HISTORY_TOTAL_MEMORY_PERMILLE: u32 = 125;
    /// Setting default (session.calls_capacity): the calls of a session of an agent.
    pub const SESSION_CALLS_CAPACITY: u32 = 4096;
    /// Setting default (session.args_log_bytes): 4 096 calls of 1 KiB.
    pub const SESSION_ARGS_LOG_BYTES: u64 = 4 * MIB;
    /// Setting default (session.starts_capacity): a session of an agent of a day, a job every
    /// two minutes.
    pub const SESSION_STARTS_CAPACITY: u32 = 256;
    /// Setting default (persist.backups_kept): a few successive writes of one file.
    pub const PERSIST_BACKUPS_KEPT: u32 = 5;
    /// Setting default (persist.lock_attempts): the attempts of a file made aside against a
    /// race between two writers, read at the next lock created.
    pub const PERSIST_LOCK_ATTEMPTS: u32 = 4;
    /// Setting default (script.stop_on_error): a replay stops at its first failure.
    pub const SCRIPT_STOP_ON_ERROR: bool = true;
    /// Setting default (script.hold_max_ms): five seconds, as `frame.command.hold_stall_ms`:
    /// the time a track waits for what may not come before it goes on; a replay whose job is
    /// late by more than that gives its lines late, and says how many.
    pub const SCRIPT_HOLD_MAX_MS: u32 = 5_000;
    /// Setting default (command.search.field_weights): name, summary, details, examples
    /// (BM25F): the name and the summary say what the command does.
    pub const SEARCH_FIELD_WEIGHTS: [f64; crate::search::FIELDS] = [2.0, 1.5, 1.0, 1.0];
    /// Setting default (command.search.bm25_k1): the usual value of BM25.
    pub const SEARCH_BM25_K1: f64 = 1.2;
    /// Setting default (command.search.bm25_b): the usual value of BM25.
    pub const SEARCH_BM25_B: f64 = 0.75;
    /// Setting default (command.search.short_word_letters): a shorter word is not folded
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): its plural would fold to too little to tell
    /// words apart.
    pub const SEARCH_SHORT_WORD_LETTERS: u32 = 3;
    /// Setting default (command.search.stop_words): a short English list of articles,
    /// prepositions and pronouns, present in almost every summary.
    pub const SEARCH_STOP_WORDS: &[&str] = &[
        "the", "a", "an", "of", "to", "in", "on", "for", "my", "this", "that", "with", "and", "or",
        "all", "it", "its", "is", "be", "by", "at", "from", "as", "into",
    ];
    /// Setting default (persist.backup_dir): the folder under the folder of data of the user
    /// that holds the kept copies.
    pub const BACKUP_SUBDIR: &str =
        t3dd_base::joined_text!(t3dd_user_folders::ENGINE_USER_FOLDER, "/backup");
    /// Setting default (job.checkpoint_dir): the folder under the folder of data of the user
    /// that holds the checkpoints of jobs.
    pub const CHECKPOINT_SUBDIR: &str =
        t3dd_base::joined_text!(t3dd_user_folders::ENGINE_USER_FOLDER, "/jobs");
}

/// The names of the settings this crate names, which the facade declares (`t3dd_settings`
/// depends on this crate): those its refusals of a value out of range cite
/// ([`CommandSettingsValues::out_of_range`], [`field_weights_refusal`], the limits of the play
/// of [`crate::PlayLimits::out_of_range`]), and `job.max_running`, which crates below the facade
/// read too. The facade checks at compile time that each of its declarations holds the same
/// name, so that a reader here or below takes this constant, never a copy.
pub mod names {
    /// `command.batch_max_steps`.
    pub const COMMAND_BATCH_MAX_STEPS: &str = "command.batch_max_steps";
    /// `command.inbound_capacity`.
    pub const COMMAND_INBOUND_CAPACITY: &str = "command.inbound_capacity";
    /// `command.list_limit`.
    pub const COMMAND_LIST_LIMIT: &str = "command.list_limit";
    /// `command.list_limit_max`.
    pub const COMMAND_LIST_LIMIT_MAX: &str = "command.list_limit_max";
    /// `command.local.answers_capacity`.
    pub const COMMAND_LOCAL_ANSWERS_CAPACITY: &str = "command.local.answers_capacity";
    /// `command.local.envelope_reserve`.
    pub const COMMAND_LOCAL_ENVELOPE_RESERVE: &str = "command.local.envelope_reserve";
    /// `command.local.sources_max`.
    pub const COMMAND_LOCAL_SOURCES_MAX: &str = "command.local.sources_max";
    /// `command.max_waiting_calls`.
    pub const COMMAND_MAX_WAITING_CALLS: &str = "command.max_waiting_calls";
    /// `command.outbound_capacity`.
    pub const COMMAND_OUTBOUND_CAPACITY: &str = "command.outbound_capacity";
    /// `command.play.max_per_tick`.
    pub const COMMAND_PLAY_MAX_PER_TICK: &str = "command.play.max_per_tick";
    /// `command.play.max_players`.
    pub const COMMAND_PLAY_MAX_PLAYERS: &str = "command.play.max_players";
    /// `command.play.pending_capacity`.
    pub const COMMAND_PLAY_PENDING_CAPACITY: &str = "command.play.pending_capacity";
    /// `command.play.seq_sources_per_player`.
    pub const COMMAND_PLAY_SEQ_SOURCES_PER_PLAYER: &str = "command.play.seq_sources_per_player";
    /// `command.play.held_per_player`.
    pub const COMMAND_PLAY_HELD_PER_PLAYER: &str = "command.play.held_per_player";
    /// `command.provider.commands_max`.
    pub const COMMAND_PROVIDER_COMMANDS_MAX: &str = "command.provider.commands_max";
    /// `command.provider.read_bytes_max`.
    pub const COMMAND_PROVIDER_READ_BYTES_MAX: &str = "command.provider.read_bytes_max";
    /// `command.request_keys_bytes`.
    pub const COMMAND_REQUEST_KEYS_BYTES: &str = "command.request_keys_bytes";
    /// `command.request_keys_kept`.
    pub const COMMAND_REQUEST_KEYS_KEPT: &str = "command.request_keys_kept";
    /// `command.search.bm25_b`.
    pub const COMMAND_SEARCH_BM25_B: &str = "command.search.bm25_b";
    /// `command.search.bm25_k1`.
    pub const COMMAND_SEARCH_BM25_K1: &str = "command.search.bm25_k1";
    /// `command.search.field_weights`.
    pub const COMMAND_SEARCH_FIELD_WEIGHTS: &str = "command.search.field_weights";
    /// `command.search.short_word_letters`.
    pub const COMMAND_SEARCH_SHORT_WORD_LETTERS: &str = "command.search.short_word_letters";
    /// `command.search.stop_words`.
    pub const COMMAND_SEARCH_STOP_WORDS: &str = "command.search.stop_words";
    /// `command.search.synonyms`.
    pub const COMMAND_SEARCH_SYNONYMS: &str = "command.search.synonyms";
    /// `command.stop_wait_max_ms`.
    pub const COMMAND_STOP_WAIT_MAX_MS: &str = "command.stop_wait_max_ms";
    /// `command.suggestions`.
    pub const COMMAND_SUGGESTIONS: &str = "command.suggestions";
    /// `command.value_max_bytes`.
    pub const COMMAND_VALUE_MAX_BYTES: &str = "command.value_max_bytes";
    /// `confirmation.max_pending`.
    pub const CONFIRMATION_MAX_PENDING: &str = "confirmation.max_pending";
    /// `confirmation.ttl_ms`.
    pub const CONFIRMATION_TTL_MS: &str = "confirmation.ttl_ms";
    /// `event.max_source_subscriptions`.
    pub const EVENT_MAX_SOURCE_SUBSCRIPTIONS: &str = "event.max_source_subscriptions";
    /// `event.max_subscriptions`.
    pub const EVENT_MAX_SUBSCRIPTIONS: &str = "event.max_subscriptions";
    /// `event.read_limit`.
    pub const EVENT_READ_LIMIT: &str = "event.read_limit";
    /// `event.read_limit_max`.
    pub const EVENT_READ_LIMIT_MAX: &str = "event.read_limit_max";
    /// `event.read_wait_max_ms`.
    pub const EVENT_READ_WAIT_MAX_MS: &str = "event.read_wait_max_ms";
    /// `event.ring_capacity`.
    pub const EVENT_RING_CAPACITY: &str = "event.ring_capacity";
    /// `event.sort_interval_us`.
    pub const EVENT_SORT_INTERVAL_US: &str = "event.sort_interval_us";
    /// `gesture.max_duration_ms`.
    pub const GESTURE_MAX_DURATION_MS: &str = "gesture.max_duration_ms";
    /// `gesture.max_open`.
    pub const GESTURE_MAX_OPEN: &str = "gesture.max_open";
    /// `history.max_bytes`.
    pub const HISTORY_MAX_BYTES: &str = "history.max_bytes";
    /// `history.max_steps`.
    pub const HISTORY_MAX_STEPS: &str = "history.max_steps";
    /// `history.max_slices`.
    pub const HISTORY_MAX_SLICES: &str = "history.max_slices";
    /// `history.max_total_bytes`.
    pub const HISTORY_MAX_TOTAL_BYTES: &str = "history.max_total_bytes";
    /// `job.checkpoint_dir`.
    pub const JOB_CHECKPOINT_DIR: &str = "job.checkpoint_dir";
    /// `job.checkpoint_kept`.
    pub const JOB_CHECKPOINT_KEPT: &str = "job.checkpoint_kept";
    /// `job.finished_kept`.
    pub const JOB_FINISHED_KEPT: &str = "job.finished_kept";
    /// `job.max_running`: the jobs running or paused at once.
    pub const JOB_MAX_RUNNING: &str = "job.max_running";
    /// `job.wait_max_ms`.
    pub const JOB_WAIT_MAX_MS: &str = "job.wait_max_ms";
    /// `persist.backup_dir`.
    pub const PERSIST_BACKUP_DIR: &str = "persist.backup_dir";
    /// `persist.backups_kept`.
    pub const PERSIST_BACKUPS_KEPT: &str = "persist.backups_kept";
    /// `persist.lock_attempts`.
    pub const PERSIST_LOCK_ATTEMPTS: &str = "persist.lock_attempts";
    /// `script.hold_max_ms`.
    pub const SCRIPT_HOLD_MAX_MS: &str = "script.hold_max_ms";
    /// `session.args_log_bytes`.
    pub const SESSION_ARGS_LOG_BYTES: &str = "session.args_log_bytes";
    /// `session.calls_capacity`.
    pub const SESSION_CALLS_CAPACITY: &str = "session.calls_capacity";
    /// `session.starts_capacity`.
    pub const SESSION_STARTS_CAPACITY: &str = "session.starts_capacity";
    /// `session.calls_file`.
    pub const SESSION_CALLS_FILE: &str = "session.calls_file";
}

/// The bounds of the settings, inclusive, each written once: the declaration of the facade
/// names these constants in its ranges and lengths, never a copy.
pub mod bounds {
    use t3dd_base::{GIB, MIB};

    /// The bounds of the settings of the game actions, written beside the rules of node 1
    /// that read them.
    pub use crate::play::{
        PLAY_HELD_PER_PLAYER_LEAST, PLAY_HELD_PER_PLAYER_MOST, PLAY_LOG_CAPACITY_LEAST,
        PLAY_LOG_CAPACITY_MOST, PLAY_MAX_LEAD_MS_LEAST, PLAY_MAX_LEAD_MS_MOST,
        PLAY_MAX_PER_SECOND_LEAST, PLAY_MAX_PER_SECOND_MOST, PLAY_MAX_PER_TICK_LEAST,
        PLAY_MAX_PER_TICK_MOST, PLAY_MAX_PLAYERS_LEAST, PLAY_MAX_PLAYERS_MOST,
        PLAY_PAIR_QUEUE_CAPACITY_LEAST, PLAY_PAIR_QUEUE_CAPACITY_MOST, PLAY_PENDING_CAPACITY_LEAST,
        PLAY_PENDING_CAPACITY_MOST, PLAY_SEQ_SOURCES_PER_PLAYER_LEAST,
        PLAY_SEQ_SOURCES_PER_PLAYER_MOST,
    };

    /// Setting bound (command.max_waiting_calls): the fewest waits of a source.
    pub const MAX_WAITING_CALLS_LEAST: u32 = 1;
    /// Setting bound (command.max_waiting_calls): the most waits of a source.
    pub const MAX_WAITING_CALLS_MOST: u32 = 65_536;
    /// Setting bound (command.boundary_budget_permille): 0, without limit.
    pub const BOUNDARY_BUDGET_PERMILLE_LEAST: u32 = 0;
    /// Setting bound (command.boundary_budget_permille): the whole step.
    pub const BOUNDARY_BUDGET_PERMILLE_MOST: u32 = super::PERMILLE_WHOLE;
    /// Setting bound (command.inbound_capacity): the smallest queue of a track.
    pub const INBOUND_CAPACITY_LEAST: u32 = 16;
    /// Setting bound (command.inbound_capacity): the largest queue of a track.
    pub const INBOUND_CAPACITY_MOST: u32 = 65_536;
    /// Setting bound (command.outbound_capacity): the smallest outbound queue.
    pub const OUTBOUND_CAPACITY_LEAST: u32 = 16;
    /// Setting bound (command.outbound_capacity): the largest outbound queue.
    pub const OUTBOUND_CAPACITY_MOST: u32 = 65_536;
    /// Setting bound (command.busy_retry_permille): the shortest delay advised.
    pub const BUSY_RETRY_PERMILLE_LEAST: u32 = 1;
    /// Setting bound (command.busy_retry_permille): the longest delay advised, a hundred
    /// steps.
    pub const BUSY_RETRY_PERMILLE_MOST: u32 = 100_000;
    /// Setting bound (command.undo_wait_permille): a call or so in the largest queue.
    pub const UNDO_WAIT_PERMILLE_LEAST: u32 = 1;
    /// Setting bound (command.undo_wait_permille): nine tenths, so that a document being undone
    /// never holds the whole queue, whatever the project asks.
    pub const UNDO_WAIT_PERMILLE_MOST: u32 = 900;
    /// Setting bound (command.suggestions): none.
    pub const SUGGESTIONS_LEAST: u32 = 0;
    /// Setting bound (command.suggestions): the most near names.
    pub const SUGGESTIONS_MOST: u32 = 16;
    /// Setting bound (command.batch_max_steps): one step.
    pub const BATCH_MAX_STEPS_LEAST: u32 = 1;
    /// Setting bound (command.batch_max_steps): the longest batch.
    pub const BATCH_MAX_STEPS_MOST: u32 = 100_000;
    /// Setting bound (command.list_limit): one entry.
    pub const LIST_LIMIT_LEAST: u32 = 1;
    /// Setting bound (command.list_limit): the most `command.list_limit_max` takes; the
    /// value of `command.list_limit_max` bounds it, checked by the declaration.
    pub const LIST_LIMIT_MOST: u32 = LIST_LIMIT_MAX_MOST;
    /// Setting bound (command.list_limit_max): one entry.
    pub const LIST_LIMIT_MAX_LEAST: u32 = 1;
    /// Setting bound (command.list_limit_max): the longest page.
    pub const LIST_LIMIT_MAX_MOST: u32 = 100_000;
    /// Setting bound (event.max_subscriptions): one subscription.
    pub const EVENT_MAX_SUBSCRIPTIONS_LEAST: u32 = 1;
    /// Setting bound (event.max_subscriptions): the most subscriptions.
    pub const EVENT_MAX_SUBSCRIPTIONS_MOST: u32 = 4096;
    /// Setting bound (event.max_source_subscriptions): one subscription.
    pub const EVENT_MAX_SOURCE_SUBSCRIPTIONS_LEAST: u32 = 1;
    /// Setting bound (event.max_source_subscriptions): as many as a topic holds.
    pub const EVENT_MAX_SOURCE_SUBSCRIPTIONS_MOST: u32 = EVENT_MAX_SUBSCRIPTIONS_MOST;
    /// Setting bound (event.source_subscriptions_divisor): one connection may take every place
    /// of a topic.
    pub const EVENT_SOURCE_SUBSCRIPTIONS_DIVISOR_LEAST: u32 = 1;
    /// Setting bound (event.source_subscriptions_divisor): one place each, at the most places
    /// of a topic.
    pub const EVENT_SOURCE_SUBSCRIPTIONS_DIVISOR_MOST: u32 = EVENT_MAX_SUBSCRIPTIONS_MOST;
    /// Setting bound (event.read_limit): one event.
    pub const EVENT_READ_LIMIT_LEAST: u32 = 1;
    /// Setting bound (event.read_limit): the most `event.read_limit_max` takes; the value of
    /// `event.read_limit_max` bounds it, checked by the declaration.
    pub const EVENT_READ_LIMIT_MOST: u32 = EVENT_READ_LIMIT_MAX_MOST;
    /// Setting bound (event.read_limit_max): one event.
    pub const EVENT_READ_LIMIT_MAX_LEAST: u32 = 1;
    /// Setting bound (event.read_limit_max): the longest read.
    pub const EVENT_READ_LIMIT_MAX_MOST: u32 = 1_048_576;
    /// Setting bound (confirmation.ttl_ms): one second.
    pub const CONFIRMATION_TTL_MS_LEAST: u32 = 1000;
    /// Setting bound (confirmation.ttl_ms): one day.
    pub const CONFIRMATION_TTL_MS_MOST: u32 = 86_400_000;
    /// Setting bound (confirmation.max_pending): one confirmation.
    pub const CONFIRMATION_MAX_PENDING_LEAST: u32 = 1;
    /// Setting bound (confirmation.max_pending): the most confirmations waiting.
    pub const CONFIRMATION_MAX_PENDING_MOST: u32 = 1024;
    /// Setting bound (gesture.max_duration_ms): one second.
    pub const GESTURE_MAX_DURATION_MS_LEAST: u32 = 1000;
    /// Setting bound (gesture.max_duration_ms): one day.
    pub const GESTURE_MAX_DURATION_MS_MOST: u32 = 86_400_000;
    /// Setting bound (script.hold_max_ms): a track never waits for the line of a replay.
    pub const SCRIPT_HOLD_MAX_MS_LEAST: u32 = 0;
    /// Setting bound (script.hold_max_ms): one hour, as `frame.command.hold_stall_ms`.
    pub const SCRIPT_HOLD_MAX_MS_MOST: u32 = 3_600_000;
    /// Setting bound (gesture.max_open): one gesture per track.
    pub const GESTURE_MAX_OPEN_LEAST: u32 = 1;
    /// Setting bound (gesture.max_open): the most gestures per track, the places the table of
    /// gestures of a track reserves.
    pub const GESTURE_MAX_OPEN_MOST: u32 = 256;
    /// Setting bound (history.max_steps): one step per document.
    pub const HISTORY_MAX_STEPS_LEAST: u32 = 1;
    /// Setting bound (history.max_steps): the most steps per document.
    pub const HISTORY_MAX_STEPS_MOST: u32 = 1_000_000;
    /// Setting bound (history.max_slices): an undo cut in a thousand slices still ends.
    pub const HISTORY_MAX_SLICES_LEAST: u32 = 1_000;
    /// Setting bound (history.max_slices): months of steps.
    pub const HISTORY_MAX_SLICES_MOST: u32 = 1_000_000_000;
    /// Setting bound (history.max_bytes): 1 MiB per document.
    pub const HISTORY_MAX_BYTES_LEAST: u64 = MIB;
    /// Setting bound (history.max_bytes): 16 GiB per document.
    pub const HISTORY_MAX_BYTES_MOST: u64 = 16 * GIB;
    /// Setting bound (history.max_total_bytes): 4 MiB, the floor of its rule too; its upper
    /// bound is `memory.allowed_bytes`, which the registry of settings holds: the value comes here
    /// within it.
    pub const HISTORY_MAX_TOTAL_BYTES_LEAST: u64 = 4 * MIB;
    /// Setting bound (history.total_memory_permille): the least share, a thousandth.
    pub const HISTORY_TOTAL_MEMORY_PERMILLE_LEAST: u32 = 1;
    /// Setting bound (history.total_memory_permille): the whole memory allowed.
    pub const HISTORY_TOTAL_MEMORY_PERMILLE_MOST: u32 = super::PERMILLE_WHOLE;
    /// Setting bound (session.calls_capacity): no record.
    pub const SESSION_CALLS_CAPACITY_LEAST: u32 = 0;
    /// Setting bound (session.calls_capacity): the most calls per track.
    pub const SESSION_CALLS_CAPACITY_MOST: u32 = 1_048_576;
    /// Setting bound (session.args_log_bytes): no journal.
    pub const SESSION_ARGS_LOG_BYTES_LEAST: u64 = 0;
    /// Setting bound (session.args_log_bytes): 1 GiB per source.
    pub const SESSION_ARGS_LOG_BYTES_MOST: u64 = GIB;
    /// Setting bound (session.starts_capacity): no start kept.
    pub const SESSION_STARTS_CAPACITY_LEAST: u32 = 0;
    /// Setting bound (session.starts_capacity): 5 MiB of starts per source; past it, no
    /// journal of arguments of a reasonable size still holds the arguments of a start.
    pub const SESSION_STARTS_CAPACITY_MOST: u32 = 65_536;
    /// Setting bound (job.checkpoint_kept): one checkpoint per job.
    pub const JOB_CHECKPOINT_KEPT_LEAST: u32 = 1;
    /// Setting bound (job.checkpoint_kept): the most checkpoints per job.
    pub const JOB_CHECKPOINT_KEPT_MOST: u32 = 1024;
    /// Setting bound (command.request_keys_kept): no key kept.
    pub const REQUEST_KEYS_KEPT_LEAST: u32 = 0;
    /// Setting bound (command.request_keys_kept): the most keys a source holds.
    pub const REQUEST_KEYS_KEPT_MOST: u32 = 65_536;
    /// Setting bound (command.request_keys_bytes): a page of the catalogue.
    pub const REQUEST_KEYS_BYTES_LEAST: u64 = 64 * super::KIB;
    /// Setting bound (command.request_keys_bytes): a GiB per source.
    pub const REQUEST_KEYS_BYTES_MOST: u64 = GIB;
    /// Setting bound (job.wait_max_ms): no wait.
    pub const JOB_WAIT_MAX_MS_LEAST: u32 = 0;
    /// Setting bound (job.wait_max_ms): under an hour; the timeout of the terminal bounds it
    /// too, checked by the declaration.
    pub const JOB_WAIT_MAX_MS_MOST: u32 = 3_599_000;
    /// Setting bound (command.stop_wait_max_ms): no wait: the stop passes the calls stuck
    /// before it at the first look.
    pub const STOP_WAIT_MAX_MS_LEAST: u32 = 0;
    /// Setting bound (command.stop_wait_max_ms): under an hour, as `job.wait_max_ms`.
    pub const STOP_WAIT_MAX_MS_MOST: u32 = 3_599_000;
    /// Setting bound (event.read_wait_max_ms): no wait.
    pub const EVENT_READ_WAIT_MAX_MS_LEAST: u32 = 0;
    /// Setting bound (event.read_wait_max_ms): under an hour, as `job.wait_max_ms`.
    pub const EVENT_READ_WAIT_MAX_MS_MOST: u32 = 3_599_000;
    /// Setting bound (event.sort_interval_us): a tenth of the default, so that the interval
    /// never falls to nothing.
    pub const EVENT_SORT_INTERVAL_US_LEAST: u32 = 100;
    /// Setting bound (event.sort_interval_us): a tenth of a second, the delay a person starts
    /// to notice.
    pub const EVENT_SORT_INTERVAL_US_MOST: u32 = 100_000;
    /// Setting bound (command.local.envelope_reserve): no reserve, every call makes its
    /// envelope.
    pub const LOCAL_ENVELOPE_RESERVE_LEAST: u32 = 0;
    /// Setting bound (command.local.envelope_reserve): a take looks for its command among the
    /// envelopes kept, one comparison each, and shifts at most as many words: at 64, within the
    /// routing budget of a call; and a source holds about 64 x 0.65 KiB of envelopes and kept
    /// boxes, small beside the journal of its arguments (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).
    pub const LOCAL_ENVELOPE_RESERVE_MOST: u32 = 64;
    /// Setting bound (command.local.sources_max): no local source, `open_local_source` refused.
    pub const LOCAL_SOURCES_MAX_LEAST: u32 = 0;
    /// Setting bound (command.local.sources_max): the numbers of the local sources are a range of
    /// their own, just under the reserved sources, fixed at compilation
    /// (`crate::ids::LOCAL_SOURCE_FIRST`): it holds this many.
    pub const LOCAL_SOURCES_MAX_MOST: u32 = 64;
    /// Setting bound (command.local.answers_capacity): the four places one call may hold.
    pub const LOCAL_ANSWERS_CAPACITY_LEAST: u32 = 4;
    /// Setting bound (command.local.answers_capacity): the queue and its overflow, 16 bytes a case
    /// each, make 128 KiB per source, 8 MiB for 64 sources, twice one ring of the journal at its
    /// default; past it, a source would hold more answers in flight than its track reads at one
    /// boundary (`command.inbound_capacity`).
    pub const LOCAL_ANSWERS_CAPACITY_MOST: u32 = 4096;
    /// Setting bound (command.provider.read_bytes_max): six times the greatest catalogue measured
    /// (347 801 bytes, a host of the engine with texts) and three times the estimate of the tool
    /// `t3dd`: no catalogue of the tool or of the tooling is refused within the range.
    pub const PROVIDER_READ_BYTES_MAX_LEAST: u64 = 2 * MIB;
    /// Setting bound (command.provider.read_bytes_max): an output of 1 GiB takes more than a second
    /// to read and as much memory as a modest machine leaves to a tool.
    pub const PROVIDER_READ_BYTES_MAX_MOST: u64 = GIB;
    /// Setting bound (command.provider.commands_max): the tooling and the tool `t3dd` together,
    /// 120 names, with the margin of four the default keeps on the commands of the engine: 480,
    /// rounded to 512.
    pub const PROVIDER_COMMANDS_MAX_LEAST: u32 = 512;
    /// Setting bound (command.provider.commands_max): about 1 MiB of table (16 bytes a place),
    /// more than two hundred times every command of the engine; past it, the table would cost
    /// without serving.
    pub const PROVIDER_COMMANDS_MAX_MOST: u32 = 65_536;
    /// Setting bound (command.value_max_bytes): a value of a few fields, written by hand.
    pub const VALUE_MAX_BYTES_LEAST: u64 = super::KIB;
    /// Setting bound (command.value_max_bytes): past it, the text of one value would weigh as
    /// much as an asset read whole, on the thread of the entry point.
    pub const VALUE_MAX_BYTES_MOST: u64 = 64 * MIB;
    /// Setting bound (job.finished_kept): no end kept.
    pub const JOB_FINISHED_KEPT_LEAST: u32 = 0;
    /// Setting bound (job.finished_kept): the most ends kept.
    pub const JOB_FINISHED_KEPT_MOST: u32 = 4096;
    /// Setting bound (job.max_running): one job.
    pub const JOB_MAX_RUNNING_LEAST: u32 = 1;
    /// Setting bound (job.max_running): the most jobs, whose places are taken at the freeze.
    pub const JOB_MAX_RUNNING_MOST: u32 = 65_536;
    /// Setting bound (event.ring_capacity): the smallest ring of a topic.
    pub const EVENT_RING_CAPACITY_LEAST: u32 = 64;
    /// Setting bound (event.ring_capacity): the largest ring of a topic.
    pub const EVENT_RING_CAPACITY_MOST: u32 = 1_048_576;
    /// Setting bound (persist.backups_kept): never zero kept copy.
    pub const PERSIST_BACKUPS_KEPT_LEAST: u32 = 1;
    /// Setting bound (persist.backups_kept): the most copies per path.
    pub const PERSIST_BACKUPS_KEPT_MOST: u32 = 100;
    /// Setting bound (persist.lock_attempts): one attempt.
    pub const PERSIST_LOCK_ATTEMPTS_LEAST: u32 = 1;
    /// Setting bound (persist.lock_attempts): the most attempts.
    pub const PERSIST_LOCK_ATTEMPTS_MOST: u32 = 64;
    /// Setting bound (command.search.synonyms): the most pairs, read by the reading of the
    /// table.
    pub const SEARCH_SYNONYMS_MOST: u32 = 4096;
    /// Setting bound (command.search.synonyms): the longest table, in bytes:
    /// `SEARCH_SYNONYMS_MOST` lines, each of two words as long as a name of the catalogue
    /// (`grammar::NAME_MAX_BYTES`), their tab and the end of their line. A product past 32 bits
    /// stops the compilation.
    pub const SEARCH_SYNONYMS_BYTES_MOST: u32 = {
        let line = 2 * t3dd_base::exact_u32_of_usize(crate::grammar::NAME_MAX_BYTES) + 2;
        SEARCH_SYNONYMS_MOST * line
    };
    /// Setting bound (command.search.stop_words): the most words.
    pub const SEARCH_STOP_WORDS_MOST: u32 = 256;
    /// Setting bound (command.search.field_weights): the least weight of a field.
    pub const SEARCH_FIELD_WEIGHT_LEAST: f64 = 0.0;
    /// Setting bound (command.search.field_weights): the most weight of a field.
    pub const SEARCH_FIELD_WEIGHT_MOST: f64 = 10.0;
    /// Setting bound (command.search.bm25_k1): no saturation of the counts.
    pub const SEARCH_BM25_K1_LEAST: f64 = 0.0;
    /// Setting bound (command.search.bm25_k1): the most saturation.
    pub const SEARCH_BM25_K1_MOST: f64 = 3.0;
    /// Setting bound (command.search.bm25_b): no normalisation by length.
    pub const SEARCH_BM25_B_LEAST: f64 = 0.0;
    /// Setting bound (command.search.bm25_b): the whole normalisation by length.
    pub const SEARCH_BM25_B_MOST: f64 = 1.0;
    /// Setting bound (command.search.short_word_letters): every word folded.
    pub const SEARCH_SHORT_WORD_LETTERS_LEAST: u32 = 0;
    /// Setting bound (command.search.short_word_letters): the most letters of a word left
    /// unfolded.
    pub const SEARCH_SHORT_WORD_LETTERS_MOST: u32 = 8;
}

/// How the files of a `persist` write are made durable (`persist.sync`): the type the setting
/// holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "persist.sync_choice")]
pub enum PersistSync {
    /// Every temporary, copy and record synced, then the folders: the default, measured.
    #[default]
    Full,
    /// Nothing synced: trials and benches only.
    None,
}

t3dd_base::define_choice_table!(PersistSync { Full, None } read);

/// How the search folds a word (`command.search.stemming`): the type the setting holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "command.stemming_choice")]
pub enum Stemming {
    /// The English plural brought back to the singular: the domains are singular.
    #[default]
    Plural,
    /// Words as written.
    None,
}

t3dd_base::define_choice_table!(Stemming { Plural, None } read);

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
    pub field_weights: [f64; crate::search::FIELDS],
    /// `command.search.bm25_k1`.
    pub bm25_k1: f64,
    /// `command.search.bm25_b`.
    pub bm25_b: f64,
    /// `command.search.short_word_letters`: a word of this many letters or fewer is its only
    /// form, its plural never folded.
    pub short_word_letters: u32,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            // The table shipped with the engine. It always reads: the test
            // `shipped_synonyms_read_and_bounded` proves it, so the empty table is never taken.
            synonyms: crate::search::parse_synonyms(crate::search::SHIPPED_SYNONYMS)
                .unwrap_or_default(),
            stemming: Stemming::default(),
            stop_words: defaults::SEARCH_STOP_WORDS
                .iter()
                .map(|word| (*word).to_owned())
                .collect(),
            field_weights: defaults::SEARCH_FIELD_WEIGHTS,
            bm25_k1: defaults::SEARCH_BM25_K1,
            bm25_b: defaults::SEARCH_BM25_B,
            short_word_letters: defaults::SEARCH_SHORT_WORD_LETTERS,
        }
    }
}

/// The plain values of the global settings this crate reads, as the facade hands them.
#[derive(Clone, PartialEq, Debug)]
pub struct CommandSettingsValues {
    /// `command.max_waiting_calls`: the calls of one source that wait for an answer at
    /// once (a source per connection); the next request reads it.
    pub max_waiting_calls: u32,
    /// `command.inbound_capacity`: calls per track, taken by a track at the first opening of
    /// its place; a track opened again keeps its queue, a new value applies to every track at
    /// the next start of the host.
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
    /// `command.request_keys_kept`: the keys of request a source holds, in flight or kept with
    /// their answers; 0 keeps none. Followed only by the sources of a host that gives their
    /// answers to `remember` (the link, the host that serves MCP itself): read by the gate at the
    /// next call with a key of such a source, and by the loop of the link at each turn, which
    /// applies it to its sources living and gone.
    pub request_keys_kept: u32,
    /// `command.request_keys_bytes`: the bytes the answers kept under the keys of one source
    /// may take; followed as `request_keys_kept`, and read by the host that measures an answer.
    pub request_keys_bytes: u64,
    /// `command.stop_wait_max_ms`: how long the calls asked before the stop of the host may
    /// stay stuck for want of room, none of them moving on, before the stop passes ahead of
    /// them; read at the next look at such a blocking.
    pub stop_wait_max_ms: u32,
    /// `job.wait_max_ms`.
    pub job_wait_max_ms: u32,
    /// `job.finished_kept`.
    pub job_finished_kept: u32,
    /// `job.max_running`: the jobs running or paused at once, in jobs (`u32`); bounds
    /// `bounds::JOB_MAX_RUNNING_LEAST` to `bounds::JOB_MAX_RUNNING_MOST`; for the registry of
    /// a host (all its tracks);
    /// the table of jobs takes its places at the freeze (a higher value waits for the next
    /// freeze), a lower value applies at once; default `defaults::JOB_MAX_RUNNING`, the
    /// value of `command.inbound_capacity`, so that a burst of jobs finds its places.
    pub job_max_running: u32,
    /// `job.checkpoint_kept`.
    pub job_checkpoint_kept: u32,
    /// `event.ring_capacity`.
    pub event_ring_capacity: u32,
    /// `event.max_subscriptions`.
    pub event_max_subscriptions: u32,
    /// `event.max_source_subscriptions`.
    pub event_max_source_subscriptions: u32,
    /// `event.read_limit`.
    pub event_read_limit: u32,
    /// `event.read_limit_max`.
    pub event_read_limit_max: u32,
    /// `event.read_wait_max_ms`.
    pub event_read_wait_max_ms: u32,
    /// `event.sort_interval_us`: the shortest time between two passes at rest of the sorter of a
    /// host, read by the host at each such pass.
    pub event_sort_interval_us: u32,
    /// `command.local.envelope_reserve`: the envelopes a source that gives them back keeps for
    /// its next calls; 0 keeps none. Read by the gate at each call, taken at the next give back
    /// for a smaller reserve, at the next `CallSource::reserve_envelopes` for a greater.
    pub local_envelope_reserve: u32,
    /// `command.local.sources_max`: the places of local sources, the index made at the freeze.
    pub local_sources_max: u32,
    /// `command.local.answers_capacity`: the answers a local source holds in flight, read at each
    /// opening of a place.
    pub local_answers_capacity: u32,
    /// `command.provider.read_bytes_max`: the most bytes the transport of a provider reads of an
    /// output (a catalogue, an envelope), read at each hand over to the transport. Declared by the
    /// facade under its option `federation`; its default without it.
    pub provider_read_bytes_max: u64,
    /// `command.provider.commands_max`: the places of the table of the federated names, made at
    /// the first declaration of a provider.
    pub provider_commands_max: u32,
    /// `command.value_max_bytes`: the most bytes of the JSON text of one place of a value
    /// (`ValueText`, `ArgsText`), read by the gate for a command that has places only.
    pub value_max_bytes: u64,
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
    /// `history.max_slices`.
    pub history_max_slices: u32,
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
    /// `session.starts_capacity`.
    pub session_starts_capacity: u32,
    /// `persist.backups_kept`.
    pub persist_backups_kept: u32,
    /// `persist.sync`.
    pub persist_sync: PersistSync,
    /// `persist.lock_attempts`: the files made aside before one is held, against a race
    /// between two writers; the registry reads it at the next lock created (today the one
    /// lock it creates: that of its folder of checkpoints, at its freeze).
    pub persist_lock_attempts: u32,
    /// `persist.backup_dir`: derived from the fact `os.user_data_dir`; absent when the
    /// system gives no folder of data (`persist.no_data_dir`).
    pub persist_backup_dir: Option<PathBuf>,
    /// `job.checkpoint_dir`: derived from the same fact.
    pub job_checkpoint_dir: Option<PathBuf>,
    /// `script.stop_on_error`.
    pub script_stop_on_error: bool,
    /// `script.hold_max_ms`.
    pub script_hold_max_ms: u32,
    /// The settings of the search.
    pub search: SearchSettings,
}

impl CommandSettingsValues {
    /// Every default, the folders derived from the folder of data of the user (the fact
    /// `os.user_data_dir`, absent when the system gives none) and the bound of the history
    /// from the memory allowed to the process (`memory.allowed_bytes`), at the default of
    /// `history.total_memory_permille`.
    pub fn with_rules(user_data_dir: Option<PathBuf>, memory_allowed_bytes: u64) -> Self {
        Self {
            max_waiting_calls: defaults::MAX_WAITING_CALLS,
            inbound_capacity: defaults::INBOUND_CAPACITY,
            outbound_capacity: defaults::OUTBOUND_CAPACITY,
            suggestions: defaults::SUGGESTIONS,
            batch_max_steps: defaults::BATCH_MAX_STEPS,
            list_limit: defaults::LIST_LIMIT,
            list_limit_max: defaults::LIST_LIMIT_MAX,
            request_keys_kept: defaults::REQUEST_KEYS_KEPT,
            request_keys_bytes: defaults::REQUEST_KEYS_BYTES,
            stop_wait_max_ms: defaults::STOP_WAIT_MAX_MS,
            job_wait_max_ms: defaults::JOB_WAIT_MAX_MS,
            job_finished_kept: defaults::JOB_FINISHED_KEPT,
            job_max_running: defaults::JOB_MAX_RUNNING,
            job_checkpoint_kept: defaults::JOB_CHECKPOINT_KEPT,
            event_ring_capacity: defaults::EVENT_RING_CAPACITY,
            event_max_subscriptions: defaults::EVENT_MAX_SUBSCRIPTIONS,
            event_max_source_subscriptions: defaults::EVENT_MAX_SOURCE_SUBSCRIPTIONS,
            event_read_limit: defaults::EVENT_READ_LIMIT,
            event_read_limit_max: defaults::EVENT_READ_LIMIT_MAX,
            event_read_wait_max_ms: defaults::EVENT_READ_WAIT_MAX_MS,
            event_sort_interval_us: defaults::EVENT_SORT_INTERVAL_US,
            local_envelope_reserve: defaults::LOCAL_ENVELOPE_RESERVE,
            local_sources_max: defaults::LOCAL_SOURCES_MAX,
            local_answers_capacity: defaults::LOCAL_ANSWERS_CAPACITY,
            provider_read_bytes_max: defaults::PROVIDER_READ_BYTES_MAX,
            provider_commands_max: defaults::PROVIDER_COMMANDS_MAX,
            value_max_bytes: defaults::VALUE_MAX_BYTES,
            confirmation_ttl_ms: defaults::CONFIRMATION_TTL_MS,
            confirmation_max_pending: defaults::CONFIRMATION_MAX_PENDING,
            gesture_max_duration_ms: defaults::GESTURE_MAX_DURATION_MS,
            gesture_max_open: defaults::GESTURE_MAX_OPEN,
            history_max_steps: defaults::HISTORY_MAX_STEPS,
            history_max_slices: defaults::HISTORY_MAX_SLICES,
            history_max_bytes: defaults::HISTORY_MAX_BYTES,
            history_max_total_bytes: history_total_bytes_rule(
                memory_allowed_bytes,
                defaults::HISTORY_TOTAL_MEMORY_PERMILLE,
            ),
            session_calls_capacity: defaults::SESSION_CALLS_CAPACITY,
            session_calls_file: None,
            session_args_log_bytes: defaults::SESSION_ARGS_LOG_BYTES,
            session_starts_capacity: defaults::SESSION_STARTS_CAPACITY,
            persist_backups_kept: defaults::PERSIST_BACKUPS_KEPT,
            persist_sync: PersistSync::default(),
            persist_lock_attempts: defaults::PERSIST_LOCK_ATTEMPTS,
            persist_backup_dir: user_data_dir
                .as_ref()
                .map(|dir| dir.join(defaults::BACKUP_SUBDIR)),
            job_checkpoint_dir: user_data_dir.map(|dir| dir.join(defaults::CHECKPOINT_SUBDIR)),
            script_stop_on_error: defaults::SCRIPT_STOP_ON_ERROR,
            script_hold_max_ms: defaults::SCRIPT_HOLD_MAX_MS,
            search: SearchSettings::default(),
        }
    }

    /// The first value out of its range, said with its setting and its range: the facade
    /// hands values its registry checked, code without a registry may hand any. The bounds
    /// a declaration checks between two settings (`command.list_limit` under
    /// `command.list_limit_max`) are its own; the upper bound of `history.max_total_bytes`,
    /// the memory allowed, is not known here.
    pub fn out_of_range(&self) -> Option<String> {
        use bounds as b;
        use names as n;
        let wide = |value: u32| u64::from(value);
        let whole = [
            (
                n::COMMAND_MAX_WAITING_CALLS,
                wide(self.max_waiting_calls),
                wide(b::MAX_WAITING_CALLS_LEAST),
                wide(b::MAX_WAITING_CALLS_MOST),
            ),
            (
                n::COMMAND_INBOUND_CAPACITY,
                wide(self.inbound_capacity),
                wide(b::INBOUND_CAPACITY_LEAST),
                wide(b::INBOUND_CAPACITY_MOST),
            ),
            (
                n::COMMAND_OUTBOUND_CAPACITY,
                wide(self.outbound_capacity),
                wide(b::OUTBOUND_CAPACITY_LEAST),
                wide(b::OUTBOUND_CAPACITY_MOST),
            ),
            (
                n::COMMAND_SUGGESTIONS,
                wide(self.suggestions),
                wide(b::SUGGESTIONS_LEAST),
                wide(b::SUGGESTIONS_MOST),
            ),
            (
                n::COMMAND_BATCH_MAX_STEPS,
                wide(self.batch_max_steps),
                wide(b::BATCH_MAX_STEPS_LEAST),
                wide(b::BATCH_MAX_STEPS_MOST),
            ),
            (
                n::COMMAND_LIST_LIMIT,
                wide(self.list_limit),
                wide(b::LIST_LIMIT_LEAST),
                wide(b::LIST_LIMIT_MOST),
            ),
            (
                n::COMMAND_LIST_LIMIT_MAX,
                wide(self.list_limit_max),
                wide(b::LIST_LIMIT_MAX_LEAST),
                wide(b::LIST_LIMIT_MAX_MOST),
            ),
            (
                n::COMMAND_REQUEST_KEYS_KEPT,
                wide(self.request_keys_kept),
                wide(b::REQUEST_KEYS_KEPT_LEAST),
                wide(b::REQUEST_KEYS_KEPT_MOST),
            ),
            (
                n::COMMAND_REQUEST_KEYS_BYTES,
                self.request_keys_bytes,
                b::REQUEST_KEYS_BYTES_LEAST,
                b::REQUEST_KEYS_BYTES_MOST,
            ),
            (
                n::COMMAND_STOP_WAIT_MAX_MS,
                wide(self.stop_wait_max_ms),
                wide(b::STOP_WAIT_MAX_MS_LEAST),
                wide(b::STOP_WAIT_MAX_MS_MOST),
            ),
            (
                n::JOB_WAIT_MAX_MS,
                wide(self.job_wait_max_ms),
                wide(b::JOB_WAIT_MAX_MS_LEAST),
                wide(b::JOB_WAIT_MAX_MS_MOST),
            ),
            (
                n::JOB_FINISHED_KEPT,
                wide(self.job_finished_kept),
                wide(b::JOB_FINISHED_KEPT_LEAST),
                wide(b::JOB_FINISHED_KEPT_MOST),
            ),
            (
                n::JOB_MAX_RUNNING,
                wide(self.job_max_running),
                wide(b::JOB_MAX_RUNNING_LEAST),
                wide(b::JOB_MAX_RUNNING_MOST),
            ),
            (
                n::JOB_CHECKPOINT_KEPT,
                wide(self.job_checkpoint_kept),
                wide(b::JOB_CHECKPOINT_KEPT_LEAST),
                wide(b::JOB_CHECKPOINT_KEPT_MOST),
            ),
            (
                n::EVENT_RING_CAPACITY,
                wide(self.event_ring_capacity),
                wide(b::EVENT_RING_CAPACITY_LEAST),
                wide(b::EVENT_RING_CAPACITY_MOST),
            ),
            (
                n::EVENT_MAX_SUBSCRIPTIONS,
                wide(self.event_max_subscriptions),
                wide(b::EVENT_MAX_SUBSCRIPTIONS_LEAST),
                wide(b::EVENT_MAX_SUBSCRIPTIONS_MOST),
            ),
            (
                n::EVENT_MAX_SOURCE_SUBSCRIPTIONS,
                wide(self.event_max_source_subscriptions),
                wide(b::EVENT_MAX_SOURCE_SUBSCRIPTIONS_LEAST),
                wide(b::EVENT_MAX_SOURCE_SUBSCRIPTIONS_MOST),
            ),
            (
                n::EVENT_READ_LIMIT,
                wide(self.event_read_limit),
                wide(b::EVENT_READ_LIMIT_LEAST),
                wide(b::EVENT_READ_LIMIT_MOST),
            ),
            (
                n::EVENT_READ_LIMIT_MAX,
                wide(self.event_read_limit_max),
                wide(b::EVENT_READ_LIMIT_MAX_LEAST),
                wide(b::EVENT_READ_LIMIT_MAX_MOST),
            ),
            (
                n::EVENT_READ_WAIT_MAX_MS,
                wide(self.event_read_wait_max_ms),
                wide(b::EVENT_READ_WAIT_MAX_MS_LEAST),
                wide(b::EVENT_READ_WAIT_MAX_MS_MOST),
            ),
            (
                n::EVENT_SORT_INTERVAL_US,
                wide(self.event_sort_interval_us),
                wide(b::EVENT_SORT_INTERVAL_US_LEAST),
                wide(b::EVENT_SORT_INTERVAL_US_MOST),
            ),
            (
                n::COMMAND_LOCAL_ENVELOPE_RESERVE,
                wide(self.local_envelope_reserve),
                wide(b::LOCAL_ENVELOPE_RESERVE_LEAST),
                wide(b::LOCAL_ENVELOPE_RESERVE_MOST),
            ),
            (
                n::COMMAND_LOCAL_SOURCES_MAX,
                wide(self.local_sources_max),
                wide(b::LOCAL_SOURCES_MAX_LEAST),
                wide(b::LOCAL_SOURCES_MAX_MOST),
            ),
            (
                n::COMMAND_LOCAL_ANSWERS_CAPACITY,
                wide(self.local_answers_capacity),
                wide(b::LOCAL_ANSWERS_CAPACITY_LEAST),
                wide(b::LOCAL_ANSWERS_CAPACITY_MOST),
            ),
            (
                n::COMMAND_PROVIDER_READ_BYTES_MAX,
                self.provider_read_bytes_max,
                b::PROVIDER_READ_BYTES_MAX_LEAST,
                b::PROVIDER_READ_BYTES_MAX_MOST,
            ),
            (
                n::COMMAND_PROVIDER_COMMANDS_MAX,
                wide(self.provider_commands_max),
                wide(b::PROVIDER_COMMANDS_MAX_LEAST),
                wide(b::PROVIDER_COMMANDS_MAX_MOST),
            ),
            (
                n::COMMAND_VALUE_MAX_BYTES,
                self.value_max_bytes,
                b::VALUE_MAX_BYTES_LEAST,
                b::VALUE_MAX_BYTES_MOST,
            ),
            (
                n::CONFIRMATION_TTL_MS,
                wide(self.confirmation_ttl_ms),
                wide(b::CONFIRMATION_TTL_MS_LEAST),
                wide(b::CONFIRMATION_TTL_MS_MOST),
            ),
            (
                n::CONFIRMATION_MAX_PENDING,
                wide(self.confirmation_max_pending),
                wide(b::CONFIRMATION_MAX_PENDING_LEAST),
                wide(b::CONFIRMATION_MAX_PENDING_MOST),
            ),
            (
                n::GESTURE_MAX_DURATION_MS,
                wide(self.gesture_max_duration_ms),
                wide(b::GESTURE_MAX_DURATION_MS_LEAST),
                wide(b::GESTURE_MAX_DURATION_MS_MOST),
            ),
            (
                n::GESTURE_MAX_OPEN,
                wide(self.gesture_max_open),
                wide(b::GESTURE_MAX_OPEN_LEAST),
                wide(b::GESTURE_MAX_OPEN_MOST),
            ),
            (
                n::HISTORY_MAX_STEPS,
                wide(self.history_max_steps),
                wide(b::HISTORY_MAX_STEPS_LEAST),
                wide(b::HISTORY_MAX_STEPS_MOST),
            ),
            (
                n::HISTORY_MAX_SLICES,
                wide(self.history_max_slices),
                wide(b::HISTORY_MAX_SLICES_LEAST),
                wide(b::HISTORY_MAX_SLICES_MOST),
            ),
            (
                n::HISTORY_MAX_BYTES,
                self.history_max_bytes,
                b::HISTORY_MAX_BYTES_LEAST,
                b::HISTORY_MAX_BYTES_MOST,
            ),
            (
                n::HISTORY_MAX_TOTAL_BYTES,
                self.history_max_total_bytes,
                b::HISTORY_MAX_TOTAL_BYTES_LEAST,
                u64::MAX,
            ),
            (
                n::SESSION_CALLS_CAPACITY,
                wide(self.session_calls_capacity),
                wide(b::SESSION_CALLS_CAPACITY_LEAST),
                wide(b::SESSION_CALLS_CAPACITY_MOST),
            ),
            (
                n::SESSION_ARGS_LOG_BYTES,
                self.session_args_log_bytes,
                b::SESSION_ARGS_LOG_BYTES_LEAST,
                b::SESSION_ARGS_LOG_BYTES_MOST,
            ),
            (
                n::SESSION_STARTS_CAPACITY,
                wide(self.session_starts_capacity),
                wide(b::SESSION_STARTS_CAPACITY_LEAST),
                wide(b::SESSION_STARTS_CAPACITY_MOST),
            ),
            (
                n::PERSIST_BACKUPS_KEPT,
                wide(self.persist_backups_kept),
                wide(b::PERSIST_BACKUPS_KEPT_LEAST),
                wide(b::PERSIST_BACKUPS_KEPT_MOST),
            ),
            (
                n::PERSIST_LOCK_ATTEMPTS,
                wide(self.persist_lock_attempts),
                wide(b::PERSIST_LOCK_ATTEMPTS_LEAST),
                wide(b::PERSIST_LOCK_ATTEMPTS_MOST),
            ),
            (
                n::SCRIPT_HOLD_MAX_MS,
                wide(self.script_hold_max_ms),
                wide(b::SCRIPT_HOLD_MAX_MS_LEAST),
                wide(b::SCRIPT_HOLD_MAX_MS_MOST),
            ),
            (
                n::COMMAND_SEARCH_SHORT_WORD_LETTERS,
                wide(self.search.short_word_letters),
                wide(b::SEARCH_SHORT_WORD_LETTERS_LEAST),
                wide(b::SEARCH_SHORT_WORD_LETTERS_MOST),
            ),
            (
                n::COMMAND_SEARCH_SYNONYMS,
                u64::try_from(self.search.synonyms.len()).unwrap_or(u64::MAX),
                0,
                wide(b::SEARCH_SYNONYMS_MOST),
            ),
            (
                n::COMMAND_SEARCH_STOP_WORDS,
                u64::try_from(self.search.stop_words.len()).unwrap_or(u64::MAX),
                0,
                wide(b::SEARCH_STOP_WORDS_MOST),
            ),
        ];
        let outside = whole
            .into_iter()
            .find(|(_, value, least, most)| value < least || value > most)
            .map(|(key, value, least, most)| out_of_range_text(key, value, least, most));
        if outside.is_some() {
            return outside;
        }
        let float = [
            (
                n::COMMAND_SEARCH_BM25_K1,
                self.search.bm25_k1,
                b::SEARCH_BM25_K1_LEAST,
                b::SEARCH_BM25_K1_MOST,
            ),
            (
                n::COMMAND_SEARCH_BM25_B,
                self.search.bm25_b,
                b::SEARCH_BM25_B_LEAST,
                b::SEARCH_BM25_B_MOST,
            ),
        ];
        let outside = float
            .into_iter()
            .find(|(_, value, least, most)| !(least..=most).contains(&value))
            .map(|(key, value, least, most)| out_of_range_text(key, value, least, most))
            .or_else(|| field_weights_refusal(&self.search.field_weights));
        if outside.is_some() {
            return outside;
        }
        // The paths: a path too long, or not text, is refused here, never left empty in its
        // cell.
        [
            (n::PERSIST_BACKUP_DIR, &self.persist_backup_dir),
            (n::JOB_CHECKPOINT_DIR, &self.job_checkpoint_dir),
            (n::SESSION_CALLS_FILE, &self.session_calls_file),
        ]
        .into_iter()
        .find_map(|(key, path)| {
            let path = path.as_deref()?;
            Some(format!("`{key}`: {}", PathRefusal::of(path)?.said(path)))
        })
    }
}

/// The refusal of the weights of `command.search.field_weights`, if any: a weight out of its
/// range, said with the range; or no weight above zero, said with the rule. What the
/// declaration of the setting and the construction without a registry both run.
pub fn field_weights_refusal(weights: &[f64]) -> Option<String> {
    let (least, most) = (
        bounds::SEARCH_FIELD_WEIGHT_LEAST,
        bounds::SEARCH_FIELD_WEIGHT_MOST,
    );
    if let Some(weight) = weights
        .iter()
        .find(|weight| !(least..=most).contains(*weight))
    {
        return Some(out_of_range_text(
            names::COMMAND_SEARCH_FIELD_WEIGHTS,
            weight,
            least,
            most,
        ));
    }
    (!weights.iter().any(|weight| *weight > least)).then(|| {
        format!(
            "`{}` weighs no field: at least one weight is above {least}",
            names::COMMAND_SEARCH_FIELD_WEIGHTS
        )
    })
}

/// What a refusal of a value out of its range says: the setting, the value and the range.
pub(crate) fn out_of_range_text(
    key: &str,
    value: impl core::fmt::Display,
    least: impl core::fmt::Display,
    most: impl core::fmt::Display,
) -> String {
    format!("`{key}` is {value}, out of its range: {least} to {most}")
}

/// The derived default of `event.max_source_subscriptions`: `event.max_subscriptions` divided
/// by `event.source_subscriptions_divisor` (`divisor`, a quarter by default; 0 read as 1), at
/// least one, so that a project that lowers the places of a topic alone keeps a bound at most
/// them.
pub const fn source_subscriptions_rule(max_subscriptions: u32, divisor: u32) -> u32 {
    let divisor = if divisor == 0 { 1 } else { divisor };
    let share = max_subscriptions / divisor;
    if share < bounds::EVENT_MAX_SOURCE_SUBSCRIPTIONS_LEAST {
        bounds::EVENT_MAX_SOURCE_SUBSCRIPTIONS_LEAST
    } else {
        share
    }
}

/// The rule of `history.max_total_bytes`: the share `total_memory_permille`
/// (`history.total_memory_permille`, thousandths) of the memory allowed to the process, at
/// least the lower bound. Its derived default calls it with the memory allowed and the value
/// of the setting; at the default share, an eighth, exactly the eighth of the memory.
pub fn history_total_bytes_rule(memory_allowed_bytes: u64, total_memory_permille: u32) -> u64 {
    permille_of(memory_allowed_bytes, total_memory_permille)
        .max(bounds::HISTORY_MAX_TOTAL_BYTES_LEAST)
}

t3dd_base::define_flags! {
    /// The fields of `CommandSettingsValues` that changed, one bit each, by the rank of
    /// `SettingField`.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct CommandSettingsChanged(u64) of SettingField;
}

impl CommandSettingsChanged {
    /// The fields that differ between `before` and `after`, each by its `SettingField`.
    /// `before` is taken apart whole: a field added to `CommandSettingsValues` without its
    /// comparison here does not compile.
    pub fn between(before: &CommandSettingsValues, after: &CommandSettingsValues) -> Self {
        use SettingField as F;
        let CommandSettingsValues {
            max_waiting_calls,
            inbound_capacity,
            outbound_capacity,
            suggestions,
            batch_max_steps,
            list_limit,
            list_limit_max,
            request_keys_kept,
            request_keys_bytes,
            stop_wait_max_ms,
            job_wait_max_ms,
            job_finished_kept,
            job_max_running,
            job_checkpoint_kept,
            event_ring_capacity,
            event_max_subscriptions,
            event_max_source_subscriptions,
            event_read_limit,
            event_read_limit_max,
            event_read_wait_max_ms,
            event_sort_interval_us,
            local_envelope_reserve,
            local_sources_max,
            local_answers_capacity,
            provider_read_bytes_max,
            provider_commands_max,
            value_max_bytes,
            confirmation_ttl_ms,
            confirmation_max_pending,
            gesture_max_duration_ms,
            gesture_max_open,
            history_max_steps,
            history_max_slices,
            history_max_bytes,
            history_max_total_bytes,
            session_calls_capacity,
            session_calls_file,
            session_args_log_bytes,
            session_starts_capacity,
            persist_backups_kept,
            persist_sync,
            persist_lock_attempts,
            persist_backup_dir,
            job_checkpoint_dir,
            script_stop_on_error,
            script_hold_max_ms,
            search,
        } = before;
        [
            (
                *max_waiting_calls != after.max_waiting_calls,
                F::MaxWaitingCalls,
            ),
            (
                *inbound_capacity != after.inbound_capacity,
                F::InboundCapacity,
            ),
            (
                *outbound_capacity != after.outbound_capacity,
                F::OutboundCapacity,
            ),
            (*suggestions != after.suggestions, F::Suggestions),
            (*batch_max_steps != after.batch_max_steps, F::BatchMaxSteps),
            (*list_limit != after.list_limit, F::ListLimit),
            (*list_limit_max != after.list_limit_max, F::ListLimitMax),
            (
                *request_keys_kept != after.request_keys_kept,
                F::RequestKeysKept,
            ),
            (
                *request_keys_bytes != after.request_keys_bytes,
                F::RequestKeysBytes,
            ),
            (
                *stop_wait_max_ms != after.stop_wait_max_ms,
                F::StopWaitMaxMs,
            ),
            (*job_wait_max_ms != after.job_wait_max_ms, F::JobWaitMaxMs),
            (
                *job_finished_kept != after.job_finished_kept,
                F::JobFinishedKept,
            ),
            (*job_max_running != after.job_max_running, F::JobMaxRunning),
            (
                *job_checkpoint_kept != after.job_checkpoint_kept,
                F::JobCheckpointKept,
            ),
            (
                *event_ring_capacity != after.event_ring_capacity,
                F::EventRingCapacity,
            ),
            (
                *event_max_subscriptions != after.event_max_subscriptions,
                F::EventMaxSubscriptions,
            ),
            (
                *event_max_source_subscriptions != after.event_max_source_subscriptions,
                F::EventMaxSourceSubscriptions,
            ),
            (
                *event_read_limit != after.event_read_limit,
                F::EventReadLimit,
            ),
            (
                *event_read_limit_max != after.event_read_limit_max,
                F::EventReadLimitMax,
            ),
            (
                *event_read_wait_max_ms != after.event_read_wait_max_ms,
                F::EventReadWaitMaxMs,
            ),
            (
                *event_sort_interval_us != after.event_sort_interval_us,
                F::EventSortIntervalUs,
            ),
            (
                *local_envelope_reserve != after.local_envelope_reserve,
                F::LocalEnvelopeReserve,
            ),
            (
                *local_sources_max != after.local_sources_max,
                F::LocalSourcesMax,
            ),
            (
                *local_answers_capacity != after.local_answers_capacity,
                F::LocalAnswersCapacity,
            ),
            (
                *provider_read_bytes_max != after.provider_read_bytes_max,
                F::ProviderReadBytesMax,
            ),
            (
                *provider_commands_max != after.provider_commands_max,
                F::ProviderCommandsMax,
            ),
            (*value_max_bytes != after.value_max_bytes, F::ValueMaxBytes),
            (
                *script_hold_max_ms != after.script_hold_max_ms,
                F::ScriptHoldMaxMs,
            ),
            (
                *confirmation_ttl_ms != after.confirmation_ttl_ms,
                F::ConfirmationTtlMs,
            ),
            (
                *confirmation_max_pending != after.confirmation_max_pending,
                F::ConfirmationMaxPending,
            ),
            (
                *gesture_max_duration_ms != after.gesture_max_duration_ms,
                F::GestureMaxDurationMs,
            ),
            (
                *gesture_max_open != after.gesture_max_open,
                F::GestureMaxOpen,
            ),
            (
                *history_max_steps != after.history_max_steps,
                F::HistoryMaxSteps,
            ),
            (
                *history_max_slices != after.history_max_slices,
                F::HistoryMaxSlices,
            ),
            (
                *history_max_bytes != after.history_max_bytes,
                F::HistoryMaxBytes,
            ),
            (
                *history_max_total_bytes != after.history_max_total_bytes,
                F::HistoryMaxTotalBytes,
            ),
            (
                *session_calls_capacity != after.session_calls_capacity,
                F::SessionCallsCapacity,
            ),
            (
                *session_calls_file != after.session_calls_file,
                F::SessionCallsFile,
            ),
            (
                *session_args_log_bytes != after.session_args_log_bytes,
                F::SessionArgsLogBytes,
            ),
            (
                *session_starts_capacity != after.session_starts_capacity,
                F::SessionStartsCapacity,
            ),
            (
                *persist_backups_kept != after.persist_backups_kept,
                F::PersistBackupsKept,
            ),
            (*persist_sync != after.persist_sync, F::PersistSync),
            (
                *persist_lock_attempts != after.persist_lock_attempts,
                F::PersistLockAttempts,
            ),
            (
                *persist_backup_dir != after.persist_backup_dir,
                F::PersistBackupDir,
            ),
            (
                *job_checkpoint_dir != after.job_checkpoint_dir,
                F::JobCheckpointDir,
            ),
            (
                *script_stop_on_error != after.script_stop_on_error,
                F::ScriptStopOnError,
            ),
            (*search != after.search, F::Search),
        ]
        .into_iter()
        .filter(|(differ, _)| *differ)
        .fold(Self::NONE, |changed, (_, field)| changed.with(field))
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
    /// `history.max_slices`.
    HistoryMaxSlices,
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
    /// `session.starts_capacity`.
    SessionStartsCapacity,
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
    /// `job.max_running`: the jobs running or paused at once.
    JobMaxRunning,
    /// `command.max_waiting_calls`.
    MaxWaitingCalls,
    /// `persist.lock_attempts`.
    PersistLockAttempts,
    /// `command.request_keys_kept`.
    RequestKeysKept,
    /// `command.request_keys_bytes`.
    RequestKeysBytes,
    /// `command.stop_wait_max_ms`.
    StopWaitMaxMs,
    /// `event.max_source_subscriptions`.
    EventMaxSourceSubscriptions,
    /// `event.sort_interval_us`.
    EventSortIntervalUs,
    /// `command.local.envelope_reserve`.
    LocalEnvelopeReserve,
    /// `command.local.sources_max`.
    LocalSourcesMax,
    /// `command.local.answers_capacity`.
    LocalAnswersCapacity,
    /// `command.provider.read_bytes_max`.
    ProviderReadBytesMax,
    /// `command.provider.commands_max`.
    ProviderCommandsMax,
    /// `script.hold_max_ms`.
    ScriptHoldMaxMs,
    /// `command.value_max_bytes`.
    ValueMaxBytes,
}

impl SettingField {
    /// Fixed (structure): every field, in the order of its rank, one bit each in
    /// `CommandSettingsChanged`: the bits of `CommandSettingsChanged::ALL`.
    pub const ALL: [SettingField; 47] = [
        Self::InboundCapacity,
        Self::OutboundCapacity,
        Self::Suggestions,
        Self::BatchMaxSteps,
        Self::ListLimit,
        Self::ListLimitMax,
        Self::JobWaitMaxMs,
        Self::JobFinishedKept,
        Self::JobCheckpointKept,
        Self::EventRingCapacity,
        Self::EventMaxSubscriptions,
        Self::EventReadLimit,
        Self::EventReadLimitMax,
        Self::EventReadWaitMaxMs,
        Self::ConfirmationTtlMs,
        Self::ConfirmationMaxPending,
        Self::GestureMaxDurationMs,
        Self::GestureMaxOpen,
        Self::HistoryMaxSteps,
        Self::HistoryMaxSlices,
        Self::HistoryMaxBytes,
        Self::HistoryMaxTotalBytes,
        Self::SessionCallsCapacity,
        Self::SessionCallsFile,
        Self::SessionArgsLogBytes,
        Self::SessionStartsCapacity,
        Self::PersistBackupsKept,
        Self::PersistSync,
        Self::PersistBackupDir,
        Self::JobCheckpointDir,
        Self::ScriptStopOnError,
        Self::Search,
        Self::JobMaxRunning,
        Self::MaxWaitingCalls,
        Self::PersistLockAttempts,
        Self::RequestKeysKept,
        Self::RequestKeysBytes,
        Self::StopWaitMaxMs,
        Self::EventMaxSourceSubscriptions,
        Self::EventSortIntervalUs,
        Self::LocalEnvelopeReserve,
        Self::LocalSourcesMax,
        Self::LocalAnswersCapacity,
        Self::ProviderReadBytesMax,
        Self::ProviderCommandsMax,
        Self::ScriptHoldMaxMs,
        Self::ValueMaxBytes,
    ];
}

/// Fixed (format): the units of 16 bits of the longest paths of Windows, its end included
/// (https://learn.microsoft.com/windows/win32/fileio/maximum-file-path-limitation).
const PATH_UNITS_MOST: usize = 32 * KIB_BYTES;

/// Fixed (format): the most bytes UTF-8 takes for one unit of 16 bits: three for a character of
/// one unit, four for one of two.
const UTF8_BYTES_PER_UNIT: usize = 3;

/// Fixed (format): the bytes a path setting may hold, the cell of a path (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md, §4 and
/// §3.4.1): room for the longest paths of Windows in any script, not in Latin letters alone; a
/// longer path is refused when the setting is written.
pub const PATH_SETTING_MAX_BYTES: usize = PATH_UNITS_MOST * UTF8_BYTES_PER_UNIT;

/// Setting bound (job.checkpoint_dir): `PATH_SETTING_MAX_BYTES` in the width of a length; the
/// bound of the other path settings too (`persist.backup_dir`, `session.calls_file`,
/// `link.socket_dir`), which their crates read here.
pub const PATH_BYTES_MOST: u32 = t3dd_base::exact_u32_of_usize(PATH_SETTING_MAX_BYTES);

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
        let Some(refusal) = Self::of(path) else {
            return Ok(());
        };
        let code = match refusal {
            Self::NotText => crate::codes::PATH_NOT_TEXT,
            Self::TooLong => crate::codes::LIMIT_EXCEEDED,
        };
        Err(crate::error::built(code, refusal.said(path)))
    }

    /// What the refusal of `path` says: the declaration at its write, the freeze of the
    /// registry with the key.
    fn said(self, path: &std::path::Path) -> String {
        match self {
            Self::NotText => format!(
                "the path {} is not text: the settings, the files and the messages of the engine are UTF-8",
                path.display()
            ),
            Self::TooLong => format!(
                "a path setting holds at most {PATH_SETTING_MAX_BYTES} bytes, this one {}",
                path.as_os_str().len()
            ),
        }
    }
}

/// The bytes of a word of a cell of a path.
const PATH_WORD_BYTES: usize = size_of::<u64>();

/// The words of a cell of a path: its length, then its bytes.
const PATH_CELL_WORDS: usize = 1 + PATH_SETTING_MAX_BYTES.div_ceil(PATH_WORD_BYTES);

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
        // A path refused leaves the cell empty: the declaration, or the freeze of the
        // registry, refused it before (`CommandSettingsValues::out_of_range`).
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
        for (word, chunk) in self.words[1..].iter().zip(bytes.chunks(PATH_WORD_BYTES)) {
            let mut eight = [0_u8; PATH_WORD_BYTES];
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
            for word in self.words[1..]
                .iter()
                .take(length.div_ceil(PATH_WORD_BYTES))
            {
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
    pub(crate) request_keys_kept: AtomicU32,
    pub(crate) request_keys_bytes: AtomicU64,
    pub(crate) stop_wait_max_ms: AtomicU32,
    pub(crate) job_wait_max_ms: AtomicU32,
    pub(crate) job_finished_kept: AtomicU32,
    pub(crate) job_max_running: AtomicU32,
    pub(crate) job_checkpoint_kept: AtomicU32,
    pub(crate) event_ring_capacity: AtomicU32,
    pub(crate) event_max_subscriptions: AtomicU32,
    pub(crate) event_max_source_subscriptions: AtomicU32,
    pub(crate) event_read_limit: AtomicU32,
    pub(crate) event_read_limit_max: AtomicU32,
    pub(crate) event_read_wait_max_ms: AtomicU32,
    pub(crate) event_sort_interval_us: AtomicU32,
    pub(crate) local_envelope_reserve: AtomicU32,
    pub(crate) local_answers_capacity: AtomicU32,
    pub(crate) provider_read_bytes_max: AtomicU64,
    pub(crate) provider_commands_max: AtomicU32,
    pub(crate) script_hold_max_ms: AtomicU32,
    pub(crate) value_max_bytes: AtomicU64,
    pub(crate) confirmation_ttl_ms: AtomicU32,
    pub(crate) confirmation_max_pending: AtomicU32,
    pub(crate) gesture_max_duration_ms: AtomicU32,
    pub(crate) gesture_max_open: AtomicU32,
    pub(crate) history_max_steps: AtomicU32,
    pub(crate) history_max_slices: AtomicU32,
    pub(crate) history_max_bytes: AtomicU64,
    pub(crate) history_max_total_bytes: AtomicU64,
    pub(crate) session_calls_capacity: AtomicU32,
    pub(crate) session_args_log_bytes: AtomicU64,
    pub(crate) session_starts_capacity: AtomicU32,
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
            request_keys_kept: AtomicU32::new(0),
            request_keys_bytes: AtomicU64::new(0),
            stop_wait_max_ms: AtomicU32::new(0),
            job_wait_max_ms: AtomicU32::new(0),
            job_finished_kept: AtomicU32::new(0),
            job_max_running: AtomicU32::new(0),
            job_checkpoint_kept: AtomicU32::new(0),
            event_ring_capacity: AtomicU32::new(0),
            event_max_subscriptions: AtomicU32::new(0),
            event_max_source_subscriptions: AtomicU32::new(0),
            event_read_limit: AtomicU32::new(0),
            event_read_limit_max: AtomicU32::new(0),
            event_read_wait_max_ms: AtomicU32::new(0),
            event_sort_interval_us: AtomicU32::new(0),
            local_envelope_reserve: AtomicU32::new(0),
            local_answers_capacity: AtomicU32::new(0),
            provider_read_bytes_max: AtomicU64::new(0),
            provider_commands_max: AtomicU32::new(0),
            script_hold_max_ms: AtomicU32::new(0),
            value_max_bytes: AtomicU64::new(0),
            confirmation_ttl_ms: AtomicU32::new(0),
            confirmation_max_pending: AtomicU32::new(0),
            gesture_max_duration_ms: AtomicU32::new(0),
            gesture_max_open: AtomicU32::new(0),
            history_max_steps: AtomicU32::new(0),
            history_max_slices: AtomicU32::new(0),
            history_max_bytes: AtomicU64::new(0),
            history_max_total_bytes: AtomicU64::new(0),
            session_calls_capacity: AtomicU32::new(0),
            session_args_log_bytes: AtomicU64::new(0),
            session_starts_capacity: AtomicU32::new(0),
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
        let words = [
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
                F::RequestKeysKept,
                &self.request_keys_kept,
                values.request_keys_kept,
            ),
            (
                F::StopWaitMaxMs,
                &self.stop_wait_max_ms,
                values.stop_wait_max_ms,
            ),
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
                F::EventMaxSourceSubscriptions,
                &self.event_max_source_subscriptions,
                values.event_max_source_subscriptions,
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
                F::EventSortIntervalUs,
                &self.event_sort_interval_us,
                values.event_sort_interval_us,
            ),
            (
                F::LocalEnvelopeReserve,
                &self.local_envelope_reserve,
                values.local_envelope_reserve,
            ),
            (
                F::LocalAnswersCapacity,
                &self.local_answers_capacity,
                values.local_answers_capacity,
            ),
            (
                F::ProviderCommandsMax,
                &self.provider_commands_max,
                values.provider_commands_max,
            ),
            (
                F::ScriptHoldMaxMs,
                &self.script_hold_max_ms,
                values.script_hold_max_ms,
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
                F::HistoryMaxSlices,
                &self.history_max_slices,
                values.history_max_slices,
            ),
            (
                F::SessionCallsCapacity,
                &self.session_calls_capacity,
                values.session_calls_capacity,
            ),
            (
                F::SessionStartsCapacity,
                &self.session_starts_capacity,
                values.session_starts_capacity,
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
            if changed.contains(field) {
                word.store(value, Ordering::Relaxed);
            }
        }
        let wide = [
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
            (
                F::RequestKeysBytes,
                &self.request_keys_bytes,
                values.request_keys_bytes,
            ),
            (
                F::ProviderReadBytesMax,
                &self.provider_read_bytes_max,
                values.provider_read_bytes_max,
            ),
            (
                F::ValueMaxBytes,
                &self.value_max_bytes,
                values.value_max_bytes,
            ),
        ];
        for (field, word, value) in wide {
            if changed.contains(field) {
                word.store(value, Ordering::Relaxed);
            }
        }
        if changed.contains(F::PersistSync) {
            self.persist_sync_full
                .store(values.persist_sync == PersistSync::Full, Ordering::Relaxed);
        }
        if changed.contains(F::ScriptStopOnError) {
            self.script_stop_on_error
                .store(values.script_stop_on_error, Ordering::Relaxed);
        }
        let mut refused = CommandSettingsChanged::NONE;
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
            if changed.contains(field) && cell.write(value.as_ref()).is_err() {
                refused = refused.with(field);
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

/// The three settings of scope `track` of the boundary, read by node 1 from the version of
/// settings applied to the world of its track, with the duration of a step of the track.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BoundaryBudget {
    /// `command.boundary_budget_permille`: thousandths of a step for the commands of the
    /// surfaces; 0 is without limit.
    pub budget_permille: u32,
    /// `command.busy_retry_permille`: the delay advised with `busy`, in thousandths of a
    /// step.
    pub busy_retry_permille: u32,
    /// `command.undo_wait_permille`: the places of the queue of the track the calls that wait
    /// for an undo or a redo cut between two boundaries may take, in thousandths.
    pub undo_wait_permille: u32,
    /// The duration of one step of the track, in nanoseconds.
    pub step_ns: u64,
}

impl BoundaryBudget {
    /// The defaults, for a step of `step_ns`.
    pub const fn with_defaults(step_ns: u64) -> Self {
        Self {
            budget_permille: defaults::BOUNDARY_BUDGET_PERMILLE,
            busy_retry_permille: defaults::BUSY_RETRY_PERMILLE,
            undo_wait_permille: defaults::UNDO_WAIT_PERMILLE,
            step_ns,
        }
    }

    /// The defaults, for a track of `steps_per_second`, never 0 (a host of no step is
    /// refused when its registry is built): what a track has before its first boundary hands
    /// it the version applied to its world.
    pub(crate) fn of_new_track(steps_per_second: u32) -> Self {
        Self::with_defaults(NS_PER_SECOND / u64::from(steps_per_second))
    }

    /// The budget of the boundary in nanoseconds; `None` without limit.
    pub fn budget_ns(self) -> Option<u64> {
        (self.budget_permille != 0).then(|| permille_of(self.step_ns, self.budget_permille))
    }

    /// The delay advised with `busy`, in milliseconds, rounded up.
    pub fn retry_after_ms(self) -> u64 {
        permille_of(self.step_ns, self.busy_retry_permille).div_ceil(NS_PER_MS)
    }

    /// How many calls may wait for an undo or a redo cut between two boundaries, in a queue of
    /// `places`: one at least.
    pub(crate) fn undo_wait_places(self, places: usize) -> usize {
        let places = u64::try_from(places).unwrap_or(u64::MAX);
        let share = permille_of(places, self.undo_wait_permille);
        usize::try_from(share).unwrap_or(usize::MAX).max(1)
    }
}

/// `permille` thousandths of `value`, without overflow.
fn permille_of(value: u64, permille: u32) -> u64 {
    u64::try_from(u128::from(value) * u128::from(permille) / u128::from(PERMILLE))
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A change of one field of the values, and the field it is.
    type Change = (SettingField, fn(&mut CommandSettingsValues));

    /// A change of every field, each to a value its default is not.
    const CHANGES: &[Change] = &[
        (SettingField::MaxWaitingCalls, |v| v.max_waiting_calls += 1),
        (SettingField::InboundCapacity, |v| v.inbound_capacity += 1),
        (SettingField::OutboundCapacity, |v| v.outbound_capacity += 1),
        (SettingField::Suggestions, |v| v.suggestions += 1),
        (SettingField::BatchMaxSteps, |v| v.batch_max_steps += 1),
        (SettingField::ListLimit, |v| v.list_limit += 1),
        (SettingField::ListLimitMax, |v| v.list_limit_max += 1),
        (SettingField::RequestKeysKept, |v| v.request_keys_kept += 1),
        (SettingField::RequestKeysBytes, |v| {
            v.request_keys_bytes += 1
        }),
        (SettingField::StopWaitMaxMs, |v| v.stop_wait_max_ms += 1),
        (SettingField::JobWaitMaxMs, |v| v.job_wait_max_ms += 1),
        (SettingField::JobFinishedKept, |v| v.job_finished_kept += 1),
        (SettingField::JobMaxRunning, |v| v.job_max_running += 1),
        (SettingField::JobCheckpointKept, |v| {
            v.job_checkpoint_kept += 1
        }),
        (SettingField::EventRingCapacity, |v| {
            v.event_ring_capacity += 1
        }),
        (SettingField::EventMaxSubscriptions, |v| {
            v.event_max_subscriptions += 1
        }),
        (SettingField::EventMaxSourceSubscriptions, |v| {
            v.event_max_source_subscriptions += 1
        }),
        (SettingField::EventReadLimit, |v| v.event_read_limit += 1),
        (SettingField::EventReadLimitMax, |v| {
            v.event_read_limit_max += 1
        }),
        (SettingField::EventReadWaitMaxMs, |v| {
            v.event_read_wait_max_ms += 1
        }),
        (SettingField::EventSortIntervalUs, |v| {
            v.event_sort_interval_us += 1
        }),
        (SettingField::LocalEnvelopeReserve, |v| {
            v.local_envelope_reserve += 1
        }),
        (SettingField::LocalSourcesMax, |v| v.local_sources_max += 1),
        (SettingField::LocalAnswersCapacity, |v| {
            v.local_answers_capacity += 1
        }),
        (SettingField::ProviderReadBytesMax, |v| {
            v.provider_read_bytes_max += 1
        }),
        (SettingField::ProviderCommandsMax, |v| {
            v.provider_commands_max += 1
        }),
        (SettingField::ScriptHoldMaxMs, |v| v.script_hold_max_ms += 1),
        (SettingField::ValueMaxBytes, |v| v.value_max_bytes += 1),
        (SettingField::ConfirmationTtlMs, |v| {
            v.confirmation_ttl_ms += 1
        }),
        (SettingField::ConfirmationMaxPending, |v| {
            v.confirmation_max_pending += 1
        }),
        (SettingField::GestureMaxDurationMs, |v| {
            v.gesture_max_duration_ms += 1
        }),
        (SettingField::GestureMaxOpen, |v| v.gesture_max_open += 1),
        (SettingField::HistoryMaxSteps, |v| v.history_max_steps += 1),
        (SettingField::HistoryMaxSlices, |v| {
            v.history_max_slices += 1
        }),
        (SettingField::HistoryMaxBytes, |v| v.history_max_bytes += 1),
        (SettingField::HistoryMaxTotalBytes, |v| {
            v.history_max_total_bytes += 1
        }),
        (SettingField::SessionCallsCapacity, |v| {
            v.session_calls_capacity += 1
        }),
        (SettingField::SessionCallsFile, |v| {
            v.session_calls_file = Some(PathBuf::from("calls"));
        }),
        (SettingField::SessionArgsLogBytes, |v| {
            v.session_args_log_bytes += 1
        }),
        (SettingField::SessionStartsCapacity, |v| {
            v.session_starts_capacity += 1
        }),
        (SettingField::PersistBackupsKept, |v| {
            v.persist_backups_kept += 1
        }),
        (SettingField::PersistSync, |v| {
            v.persist_sync = PersistSync::None
        }),
        (SettingField::PersistLockAttempts, |v| {
            v.persist_lock_attempts += 1
        }),
        (SettingField::PersistBackupDir, |v| {
            v.persist_backup_dir = Some(PathBuf::from("backup"));
        }),
        (SettingField::JobCheckpointDir, |v| {
            v.job_checkpoint_dir = Some(PathBuf::from("jobs"));
        }),
        (SettingField::ScriptStopOnError, |v| {
            v.script_stop_on_error = !v.script_stop_on_error;
        }),
        (SettingField::Search, |v| v.search.short_word_letters += 1),
    ];

    /// The field that follows `field` in rank; `None` for the last. Written as a whole match:
    /// a field added stops the compilation here until its place is written.
    fn next_field(field: SettingField) -> Option<SettingField> {
        use SettingField as F;
        Some(match field {
            F::InboundCapacity => F::OutboundCapacity,
            F::OutboundCapacity => F::Suggestions,
            F::Suggestions => F::BatchMaxSteps,
            F::BatchMaxSteps => F::ListLimit,
            F::ListLimit => F::ListLimitMax,
            F::ListLimitMax => F::JobWaitMaxMs,
            F::JobWaitMaxMs => F::JobFinishedKept,
            F::JobFinishedKept => F::JobCheckpointKept,
            F::JobCheckpointKept => F::EventRingCapacity,
            F::EventRingCapacity => F::EventMaxSubscriptions,
            F::EventMaxSubscriptions => F::EventReadLimit,
            F::EventReadLimit => F::EventReadLimitMax,
            F::EventReadLimitMax => F::EventReadWaitMaxMs,
            F::EventReadWaitMaxMs => F::ConfirmationTtlMs,
            F::ConfirmationTtlMs => F::ConfirmationMaxPending,
            F::ConfirmationMaxPending => F::GestureMaxDurationMs,
            F::GestureMaxDurationMs => F::GestureMaxOpen,
            F::GestureMaxOpen => F::HistoryMaxSteps,
            F::HistoryMaxSteps => F::HistoryMaxSlices,
            F::HistoryMaxSlices => F::HistoryMaxBytes,
            F::HistoryMaxBytes => F::HistoryMaxTotalBytes,
            F::HistoryMaxTotalBytes => F::SessionCallsCapacity,
            F::SessionCallsCapacity => F::SessionCallsFile,
            F::SessionCallsFile => F::SessionArgsLogBytes,
            F::SessionArgsLogBytes => F::SessionStartsCapacity,
            F::SessionStartsCapacity => F::PersistBackupsKept,
            F::PersistBackupsKept => F::PersistSync,
            F::PersistSync => F::PersistBackupDir,
            F::PersistBackupDir => F::JobCheckpointDir,
            F::JobCheckpointDir => F::ScriptStopOnError,
            F::ScriptStopOnError => F::Search,
            F::Search => F::JobMaxRunning,
            F::JobMaxRunning => F::MaxWaitingCalls,
            F::MaxWaitingCalls => F::PersistLockAttempts,
            F::PersistLockAttempts => F::RequestKeysKept,
            F::RequestKeysKept => F::RequestKeysBytes,
            F::RequestKeysBytes => F::StopWaitMaxMs,
            F::StopWaitMaxMs => F::EventMaxSourceSubscriptions,
            F::EventMaxSourceSubscriptions => F::EventSortIntervalUs,
            F::EventSortIntervalUs => F::LocalEnvelopeReserve,
            F::LocalEnvelopeReserve => F::LocalSourcesMax,
            F::LocalSourcesMax => F::LocalAnswersCapacity,
            F::LocalAnswersCapacity => F::ProviderReadBytesMax,
            F::ProviderReadBytesMax => F::ProviderCommandsMax,
            F::ProviderCommandsMax => F::ScriptHoldMaxMs,
            F::ScriptHoldMaxMs => F::ValueMaxBytes,
            F::ValueMaxBytes => return None,
        })
    }

    /// `SettingField::ALL` holds every field once, in the order of its rank.
    #[test]
    fn every_field_is_listed_in_its_rank() {
        t3dd_base::test_support::lists_every_variant(
            SettingField::InboundCapacity,
            &SettingField::ALL,
            next_field,
        );
    }

    /// Each field changed alone marks its field alone; nothing changed marks nothing.
    #[test]
    fn a_change_of_each_field_marks_its_field_alone() {
        let before = CommandSettingsValues::with_rules(None, 8 << 30);
        assert_eq!(
            CommandSettingsChanged::between(&before, &before),
            CommandSettingsChanged::NONE
        );
        for (field, change) in CHANGES {
            let mut after = before.clone();
            change(&mut after);
            assert_eq!(
                CommandSettingsChanged::between(&before, &after),
                CommandSettingsChanged::NONE.with(*field),
                "{field:?}"
            );
        }
    }

    #[test]
    fn live_settings_say_the_paths_their_cells_refused() {
        let values = CommandSettingsValues::with_rules(None, 8 << 30);
        let live = LiveSettings::new(&values);
        let changed = CommandSettingsChanged::NONE
            .with(SettingField::PersistBackupDir)
            .with(SettingField::JobCheckpointDir);
        // Paths a cell holds: written, none said refused.
        let mut held = values.clone();
        held.persist_backup_dir = Some(PathBuf::from("/data/backup"));
        held.job_checkpoint_dir = Some(PathBuf::from("/data/checkpoints"));
        assert_eq!(live.apply(&held, changed), CommandSettingsChanged::NONE);
        assert_eq!(live.persist_backup_dir.read(), held.persist_backup_dir);
        // A path past its cell, given past the checks of the construction: said refused, its
        // cell keeps the path before; the other is written.
        let mut long = values;
        long.persist_backup_dir = Some(PathBuf::from("/data/backup-2"));
        long.job_checkpoint_dir = Some(PathBuf::from("x".repeat(PATH_SETTING_MAX_BYTES + 1)));
        assert_eq!(
            live.apply(&long, changed),
            CommandSettingsChanged::NONE.with(SettingField::JobCheckpointDir)
        );
        assert_eq!(live.job_checkpoint_dir.read(), held.job_checkpoint_dir);
        assert_eq!(live.persist_backup_dir.read(), long.persist_backup_dir);
    }

    #[test]
    fn path_cell_keeps_the_newest_path() {
        let first = PathBuf::from("/data/t3dd/backup");
        let cell = PathCell::new(Some(&first));
        assert_eq!(cell.read(), Some(first));
        let second = PathBuf::from("/elsewhere/backup");
        assert_eq!(cell.write(Some(&second)), Ok(()));
        assert_eq!(cell.read(), Some(second.clone()));
        // A long path of Windows fits; past the cell, refused. The number is a witness of
        // that system, not one of ours: the longest path Windows writes, in its long form.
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

    /// The calls that wait for a long undo have a place at least, and leave one for the undo and
    /// one for another call in the smallest queue, at the highest share.
    #[test]
    fn undo_wait_places_leave_room_in_the_smallest_queue() {
        let least = usize::try_from(bounds::INBOUND_CAPACITY_LEAST).unwrap_or(usize::MAX);
        let places = |undo_wait_permille, queue| {
            BoundaryBudget {
                undo_wait_permille,
                ..BoundaryBudget::with_defaults(1)
            }
            .undo_wait_places(queue)
        };
        assert_eq!(places(defaults::UNDO_WAIT_PERMILLE, least), least / 2);
        assert_eq!(places(bounds::UNDO_WAIT_PERMILLE_LEAST, least), 1);
        assert!(places(bounds::UNDO_WAIT_PERMILLE_MOST, least) + 2 <= least);
        assert_eq!(places(defaults::UNDO_WAIT_PERMILLE, 1), 1);
    }

    #[test]
    fn history_bound_is_an_eighth_of_the_memory() {
        let default = defaults::HISTORY_TOTAL_MEMORY_PERMILLE;
        // The rule before the share became a setting: an eighth, at least the lower bound.
        let eighth = |memory: u64| (memory / 8).max(bounds::HISTORY_MAX_TOTAL_BYTES_LEAST);
        let mut sizes = vec![0, 1, 7, 8, 9, u64::MAX - 1, u64::MAX];
        for step in [t3dd_base::MIB, t3dd_base::GIB] {
            for count in [1, 3, 4, 31, 32, 33, 100, 512, 999] {
                sizes.extend([count * step - 1, count * step, count * step + 1]);
            }
        }
        sizes.extend([
            32 * t3dd_base::MIB - 1,
            32 * t3dd_base::MIB,
            256 * t3dd_base::GIB,
        ]);
        for memory in sizes {
            assert_eq!(
                history_total_bytes_rule(memory, default),
                eighth(memory),
                "{memory}"
            );
        }
        // Another share is followed, at its bounds too.
        assert_eq!(history_total_bytes_rule(8 << 30, 500), 4 << 30);
        assert_eq!(
            history_total_bytes_rule(u64::MAX, bounds::HISTORY_TOTAL_MEMORY_PERMILLE_MOST),
            u64::MAX
        );
        assert_eq!(
            history_total_bytes_rule(8 << 30, bounds::HISTORY_TOTAL_MEMORY_PERMILLE_LEAST),
            (8 << 30) / 1000
        );
    }

    #[test]
    fn values_out_of_their_range_are_said_with_it() {
        let values = CommandSettingsValues::with_rules(None, 8 << 30);
        assert_eq!(values.out_of_range(), None);
        let mut low = values.clone();
        low.confirmation_max_pending = 0;
        assert_eq!(
            low.out_of_range(),
            Some(format!(
                "`confirmation.max_pending` is 0, out of its range: {} to {}",
                bounds::CONFIRMATION_MAX_PENDING_LEAST,
                bounds::CONFIRMATION_MAX_PENDING_MOST
            ))
        );
        let mut high = values.clone();
        high.persist_backups_kept = bounds::PERSIST_BACKUPS_KEPT_MOST + 1;
        assert!(
            high.out_of_range()
                .is_some_and(|text| text.contains(names::PERSIST_BACKUPS_KEPT))
        );
        let mut weight = values.clone();
        weight.search.field_weights[1] = -1.0;
        assert!(
            weight
                .out_of_range()
                .is_some_and(|text| text.contains(names::COMMAND_SEARCH_FIELD_WEIGHTS))
        );
        // Every weight in its range, none above the least: no field weighs, refused with the
        // rule.
        let mut none = values.clone();
        none.search.field_weights = [bounds::SEARCH_FIELD_WEIGHT_LEAST; crate::search::FIELDS];
        assert_eq!(
            none.out_of_range(),
            Some(format!(
                "`command.search.field_weights` weighs no field: at least one weight is above {}",
                bounds::SEARCH_FIELD_WEIGHT_LEAST
            ))
        );
        // A path past its cell is refused with its key and the most a cell holds, never left
        // empty.
        let mut long = values.clone();
        long.job_checkpoint_dir = Some(PathBuf::from("x".repeat(PATH_SETTING_MAX_BYTES + 1)));
        assert_eq!(
            long.out_of_range(),
            Some(format!(
                "`job.checkpoint_dir`: a path setting holds at most {PATH_SETTING_MAX_BYTES} bytes, this one {}",
                PATH_SETTING_MAX_BYTES + 1
            ))
        );
        let mut longest = values.clone();
        longest.session_calls_file = Some(PathBuf::from("x".repeat(PATH_SETTING_MAX_BYTES)));
        assert_eq!(longest.out_of_range(), None);
        // The longest path of Windows, every unit a character of three bytes: held whole.
        let widest = PathBuf::from("\u{6F22}".repeat(PATH_UNITS_MOST - 1));
        assert_eq!(PathRefusal::of(&widest), None);
        assert_eq!(PathCell::new(Some(&widest)).read(), Some(widest));
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let mut bytes = values;
            bytes.persist_backup_dir = Some(PathBuf::from(std::ffi::OsStr::from_bytes(&[0xff])));
            assert!(bytes.out_of_range().is_some_and(|text| {
                text.starts_with("`persist.backup_dir`: the path")
                    && text.ends_with(concat!(
                        "is not text: the settings, the files and the messages of the ",
                        "engine are UTF-8"
                    ))
            }));
        }
    }
}

//! The settings of `t3dd_command` (docs/design/commandes.md §9.4, amendment 32; core.md §9):
//! `t3dd_settings` depends on `t3dd_command`, so the facade declares them, in its own sets,
//! each default and each bound named by the constants `t3dd_command` publishes for them.
//! `CommandCoreSettings` gathers them; its values become `CommandSettingsValues` at the
//! construction of the registry and at each change.

use std::path::PathBuf;

use t3dd_base::MIB;
use t3dd_command::settings::bounds as b;
use t3dd_command::settings::defaults as d;
use t3dd_command::settings::{
    CommandSettingsChanged, PATH_SETTING_MAX_BYTES, PersistSync, SearchSettings, SettingField,
    Stemming, history_total_bytes_rule,
};
use t3dd_command::{
    CommandSettingsValues, FIELDS, MAX_WARNINGS_LEAST, MAX_WARNINGS_MOST, SHIPPED_SYNONYMS,
    parse_synonyms,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    CombinationError, FactView, SettingChoice, SettingList, SettingSetDecl, SettingSetValue,
    SettingValue, Settings,
};

use crate::settings::memory::MEMORY_BYTES_HIGHEST;

/// The fact of the folder of data of the user.
const DATA_DIR_FACT: &str = "os.user_data_dir";

/// Setting bound (job.checkpoint_dir): empty, which says the folder is not given; the least
/// of `session.calls_file`, `persist.backup_dir`, `command.search.synonyms` and
/// `command.search.stop_words` too.
pub const EMPTY_TEXT_BYTES: u32 = 0;

/// Setting bound (job.checkpoint_dir, persist.backup_dir, session.calls_file): the cell of a
/// path of `t3dd_command`, `PATH_SETTING_MAX_BYTES`, in the width of a length.
pub const PATH_BYTES_MOST: u32 = {
    assert!(PATH_SETTING_MAX_BYTES <= u32::MAX as usize);
    PATH_SETTING_MAX_BYTES as u32
};

/// Fixed (structure): the fields the search weighs, `t3dd_command::FIELDS`, in the width of a
/// length of a list.
pub const SEARCH_FIELDS: u32 = {
    assert!(FIELDS <= u32::MAX as usize);
    FIELDS as u32
};

/// Setting bound (command.search.synonyms): the longest table, in bytes: `SEARCH_SYNONYMS_MOST`
/// lines of two names of the catalogue and their tab.
pub const SYNONYMS_BYTES_MOST: u32 = {
    assert!(MIB <= u32::MAX as u64);
    MIB as u32
};

// ----- the closed choices -----------------------------------------------------------------

/// How the files of a `persist` write are made durable (`persist.sync`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "persist.sync_choice")]
pub enum SyncChoice {
    /// Every temporary, copy and record synced, then the folders.
    #[default]
    Full,
    /// Nothing synced: trials and benches only.
    None,
}

impl SyncChoice {
    /// As `t3dd_command` takes it.
    const fn sync(self) -> PersistSync {
        match self {
            Self::Full => PersistSync::Full,
            Self::None => PersistSync::None,
        }
    }
}

/// How the search folds a word (`command.search.stemming`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "command.stemming_choice")]
pub enum StemmingChoice {
    /// The English plural brought back to the singular.
    #[default]
    Plural,
    /// Words as written.
    None,
}

impl StemmingChoice {
    /// As `t3dd_command` takes it.
    const fn stemming(self) -> Stemming {
        match self {
            Self::Plural => Stemming::Plural,
            Self::None => Stemming::None,
        }
    }
}

/// What node 1 does with a game action that comes late (`command.play.late_policy`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "command.late_policy_choice")]
pub enum LateChoice {
    /// Applied at the current step.
    #[default]
    ApplyNow,
    /// Dropped.
    Drop,
}

impl LateChoice {
    /// The policy of `t3dd_command` the choice names.
    pub const fn policy(self) -> t3dd_command::LatePolicy {
        match self {
            Self::ApplyNow => t3dd_command::LatePolicy::ApplyNow,
            Self::Drop => t3dd_command::LatePolicy::Drop,
        }
    }
}

// ----- the rules ---------------------------------------------------------------------------

/// A folder under the folder of data of the user; empty where the system gives none.
fn under_data_dir(view: &FactView<'_>, folder: &str) -> SettingValue {
    let path = view
        .text(DATA_DIR_FACT)
        .map(|data| PathBuf::from(data).join(folder))
        .and_then(|path| path.to_str().map(str::to_owned))
        .unwrap_or_default();
    SettingValue::Text(path.into_boxed_str())
}

/// `persist.backup_dir`: `t3dd/backup` under the folder of data of the user.
fn backup_dir(view: &FactView<'_>) -> SettingValue {
    under_data_dir(view, d::BACKUP_SUBDIR)
}

/// `job.checkpoint_dir`: `t3dd/jobs` under the folder of data of the user.
fn checkpoint_dir(view: &FactView<'_>) -> SettingValue {
    under_data_dir(view, d::CHECKPOINT_SUBDIR)
}

/// `history.max_total_bytes`: its share of the memory allowed to the process.
fn history_total_bytes(view: &FactView<'_>) -> SettingValue {
    let allowed = view
        .unsigned("memory.allowed_bytes")
        .unwrap_or(b::HISTORY_MAX_TOTAL_BYTES_LEAST);
    let permille = view
        .setting("history.total_memory_permille")
        .and_then(SettingValue::as_unsigned)
        .and_then(|permille| u32::try_from(permille).ok())
        .unwrap_or(d::HISTORY_TOTAL_MEMORY_PERMILLE);
    SettingValue::Unsigned(history_total_bytes_rule(allowed, permille))
}

/// `job.max_running`: the calls a track takes at once.
fn max_running(view: &FactView<'_>) -> SettingValue {
    let capacity = view
        .setting("command.inbound_capacity")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or(u64::from(d::JOB_MAX_RUNNING));
    SettingValue::Unsigned(capacity)
}

/// The words of the search shipped with the engine.
fn stop_words() -> SettingList<String> {
    let words: Vec<String> = d::SEARCH_STOP_WORDS
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
    SettingList::of(&words)
}

/// The weights of the fields of the search.
fn field_weights() -> SettingList<f64> {
    SettingList::of(&d::SEARCH_FIELD_WEIGHTS)
}

// ----- the sets ----------------------------------------------------------------------------

/// The settings `command.*`: the queues, the budget of a boundary and the pages of the
/// registry of commands.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.settings", version = 1, default)]
#[settings(domain = "command", group = none, check = command_valid)]
pub struct CommandSettings {
    /// The calls of one source that wait for an answer at once.
    #[reflect(range(b::MAX_WAITING_CALLS_LEAST..=b::MAX_WAITING_CALLS_MOST), unit = "count(calls)")]
    #[setting(default = d::MAX_WAITING_CALLS, machine = none,
              origin = "reasoning: a few dozen agents, each with a few waits",
              sources = "project, session", writer = author)]
    pub max_waiting_calls: u32,

    /// The share of a step the commands of the surfaces take at a boundary; 0: no limit.
    #[reflect(range(b::BOUNDARY_BUDGET_PERMILLE_LEAST..=b::BOUNDARY_BUDGET_PERMILLE_MOST),
              unit = "count(permille)")]
    #[setting(default = d::BOUNDARY_BUDGET_PERMILLE, machine = none,
              origin = "to_measure: bench/commandes-latence; 3 % of a step, 97 % left to the systems",
              scope = track, sources = "project, platform, session", writer = author)]
    pub boundary_budget_permille: u32,

    /// The calls a track takes in its queue.
    #[reflect(range(b::INBOUND_CAPACITY_LEAST..=b::INBOUND_CAPACITY_MOST), unit = "count(calls)")]
    #[setting(default = d::INBOUND_CAPACITY, machine = none,
              origin = "to_measure: bench/commandes-latence; a burst of an agent of a few hundred calls fits",
              sources = "project, platform", writer = author,
              takes_effect = reload(resource("track_command_queue"), reason = "the queue of a track is made at its first opening"))]
    pub inbound_capacity: u32,

    /// The envelopes the outbound queue holds.
    #[reflect(range(b::OUTBOUND_CAPACITY_LEAST..=b::OUTBOUND_CAPACITY_MOST), unit = "count(envelopes)")]
    #[setting(default = d::OUTBOUND_CAPACITY, machine = none,
              origin = "to_measure: bench/commandes-latence; it only sets how often the answers are held",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the queue is made with the registry"))]
    pub outbound_capacity: u32,

    /// The delay advised with `busy`, in thousandths of a step.
    #[reflect(range(b::BUSY_RETRY_PERMILLE_LEAST..=b::BUSY_RETRY_PERMILLE_MOST),
              unit = "count(permille)")]
    #[setting(default = d::BUSY_RETRY_PERMILLE, machine = none,
              origin = "reasoning: a place frees at the latest at the next boundary, one step",
              scope = track, sources = "project, session", writer = author)]
    pub busy_retry_permille: u32,

    /// The near names given for an unknown command.
    #[reflect(range(b::SUGGESTIONS_LEAST..=b::SUGGESTIONS_MOST), unit = "count(names)")]
    #[setting(default = d::SUGGESTIONS, machine = none,
              origin = "reasoning: enough for a typo, little for the context of an agent",
              sources = "project, user", writer = author)]
    pub suggestions: u32,

    /// The steps of one batch.
    #[reflect(range(b::BATCH_MAX_STEPS_LEAST..=b::BATCH_MAX_STEPS_MOST), unit = "count(steps)")]
    #[setting(default = d::BATCH_MAX_STEPS, machine = none,
              origin = "reasoning: a batch applies at one boundary; longer, it is a dated script",
              sources = "project, session", writer = author)]
    pub batch_max_steps: u32,

    /// The entries of a page of a list when a call gives no limit; at most `list_limit_max`.
    #[reflect(range(b::LIST_LIMIT_LEAST..=b::LIST_LIMIT_MOST), unit = "count(entries)")]
    #[setting(default = d::LIST_LIMIT, machine = none,
              origin = "reasoning: a page of the index holds under 10 KiB",
              sources = "user, session", writer = author)]
    pub list_limit: u32,

    /// The most entries of a page of a list.
    #[reflect(range(b::LIST_LIMIT_MAX_LEAST..=b::LIST_LIMIT_MAX_MOST), unit = "count(entries)")]
    #[setting(default = d::LIST_LIMIT_MAX, machine = none,
              origin = "reasoning: an answer under 100 KiB",
              sources = "project", writer = author)]
    pub list_limit_max: u32,
}

/// The page of a list is at most its greatest page.
fn command_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let limit = set.read(CommandSettings::LIST_LIMIT.field).as_unsigned();
    let most = set
        .read(CommandSettings::LIST_LIMIT_MAX.field)
        .as_unsigned();
    match (limit, most) {
        (Some(limit), Some(most)) if limit > most => Err(CombinationError {
            settings: &["command.list_limit", "command.list_limit_max"],
            reason: "the page of a list is at most its greatest page",
        }),
        _ => Ok(()),
    }
}

/// The settings `command.search.*`: the search of the catalogue.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.search_settings", version = 1, default)]
#[settings(domain = "command.search", group = none, check = search_valid)]
pub struct CommandSearchSettings {
    /// Pairs of common words and words of the catalogue, one pair per line, a tab between:
    /// they widen the query, never the index.
    #[reflect(length(EMPTY_TEXT_BYTES..=SYNONYMS_BYTES_MOST))]
    #[setting(default = String::from(SHIPPED_SYNONYMS), machine = none,
              origin = "to_measure: prep-commandes-recherche",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub synonyms: String,

    /// How the search folds a word.
    #[setting(default = StemmingChoice::Plural, machine = none,
              origin = "to_measure: prep-commandes-recherche; the domains are singular, the queries plural",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub stemming: StemmingChoice,

    /// Words that part nothing, left out of a query.
    #[reflect(length(EMPTY_TEXT_BYTES..=b::SEARCH_STOP_WORDS_MOST))]
    #[setting(default = stop_words(), machine = none,
              origin = "to_measure: prep-commandes-recherche",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub stop_words: SettingList<String>,

    /// The weights of the name, the summary, the details and the examples.
    #[reflect(length(SEARCH_FIELDS..=SEARCH_FIELDS),
              range(b::SEARCH_FIELD_WEIGHT_LEAST..=b::SEARCH_FIELD_WEIGHT_MOST), unit = "ratio")]
    #[setting(default = field_weights(), machine = none,
              origin = "to_measure: prep-commandes-recherche; BM25F, the name and the summary say what a command does",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub field_weights: SettingList<f64>,

    /// The saturation of BM25.
    #[reflect(range(b::SEARCH_BM25_K1_LEAST..=b::SEARCH_BM25_K1_MOST), unit = "ratio")]
    #[setting(default = d::SEARCH_BM25_K1, machine = none,
              origin = "standard: the usual value of BM25 (Robertson and Zaragoza, 2009)",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub bm25_k1: f64,

    /// The normalisation of the length of BM25.
    #[reflect(range(b::SEARCH_BM25_B_LEAST..=b::SEARCH_BM25_B_MOST), unit = "ratio")]
    #[setting(default = d::SEARCH_BM25_B, machine = none,
              origin = "standard: the usual value of BM25 (Robertson and Zaragoza, 2009)",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub bm25_b: f64,

    /// A word of this many letters or fewer is its only form.
    #[reflect(range(b::SEARCH_SHORT_WORD_LETTERS_LEAST..=b::SEARCH_SHORT_WORD_LETTERS_MOST),
              unit = "count(letters)")]
    #[setting(default = d::SEARCH_SHORT_WORD_LETTERS, machine = none,
              origin = "reasoning: a shorter word is not folded",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub short_word_letters: u32,
}

/// The table of synonyms reads; at least one field weighs.
fn search_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let table = set.read(CommandSearchSettings::SYNONYMS.field);
    if table
        .as_text()
        .is_some_and(|text| parse_synonyms(text).is_err())
    {
        return Err(CombinationError {
            settings: &["command.search.synonyms"],
            reason: "the table of synonyms holds a line that is not two words and a tab between, or too many lines",
        });
    }
    let weights = set.read(CommandSearchSettings::FIELD_WEIGHTS.field);
    let weighs = match &weights {
        SettingValue::List(items) => items
            .iter()
            .filter_map(SettingValue::as_float)
            .any(|weight| weight > b::SEARCH_FIELD_WEIGHT_LEAST),
        _ => true,
    };
    if !weighs {
        return Err(CombinationError {
            settings: &["command.search.field_weights"],
            reason: "the search weighs no field: at least one weight is above zero",
        });
    }
    Ok(())
}

/// The settings `command.play.*`: the game actions of a track, read by node 1.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.play_settings", version = 1, default)]
#[settings(domain = "command.play", group = none)]
pub struct CommandPlaySettings {
    /// The actions a player gives per second.
    #[reflect(range(b::PLAY_MAX_PER_SECOND_LEAST..=b::PLAY_MAX_PER_SECOND_MOST), unit = "count(actions)")]
    #[setting(default = d::PLAY_MAX_PER_SECOND, machine = none,
              origin = "to_measure: bench/session-solo; several devices and continuous commands without cutting an honest player",
              scope = track, sources = "project, platform, scene, session", writer = author)]
    pub max_per_second: u32,

    /// The actions a player gives per step; empty: the rule, `max_per_second` over the rate.
    #[reflect(range(b::PLAY_MAX_PER_TICK_LEAST..=b::PLAY_MAX_PER_TICK_MOST), unit = "count(actions)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, the quota checked each step by a counter",
              scope = track, simulation, sources = "project, platform, scene, session", writer = author)]
    pub max_per_tick: Option<u32>,

    /// How far ahead an action may be dated.
    #[reflect(range(b::PLAY_MAX_LEAD_MS_LEAST..=b::PLAY_MAX_LEAD_MS_MOST), unit = "ms")]
    #[setting(default = d::PLAY_MAX_LEAD_MS, machine = none,
              origin = "reasoning: a round trip of 200 ms and its margin, the worst case of the study",
              scope = track, sources = "project, platform, scene, session", writer = author)]
    pub max_lead_ms: u32,

    /// What a late action becomes.
    #[setting(default = LateChoice::ApplyNow, machine = none,
              origin = "reasoning: nothing comes late in the world that decides in P1; losing nothing is the safe rule",
              scope = track, simulation, sources = "project, session", writer = author)]
    pub late_policy: LateChoice,

    /// The players of a world.
    #[reflect(range(b::PLAY_MAX_PLAYERS_LEAST..=b::PLAY_MAX_PLAYERS_MOST), unit = "count(players)")]
    #[setting(default = d::PLAY_MAX_PLAYERS, machine = none,
              origin = "reasoning: a split screen, a local test with several players and a channel of a shooter",
              scope = track, sources = "project, platform, scene, session", writer = author,
              takes_effect = reload(resource("player_table"), reason = "the table is reserved when the world is born"))]
    pub max_players: u32,

    /// The dated actions a track holds; empty: the rule.
    #[reflect(range(b::PLAY_PENDING_CAPACITY_LEAST..=b::PLAY_PENDING_CAPACITY_MOST), unit = "count(actions)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, everything the players may date ahead",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("play_pending"), reason = "the table is reserved when the track is born"))]
    pub pending_capacity: Option<u32>,

    /// The live sources that may give actions for one player.
    #[reflect(range(b::PLAY_SEQ_SOURCES_PER_PLAYER_LEAST..=b::PLAY_SEQ_SOURCES_PER_PLAYER_MOST),
              unit = "count(sources)")]
    #[setting(default = d::PLAY_SEQ_SOURCES_PER_PLAYER, machine = none,
              origin = "reasoning: its connection, a replayed script, and two in reserve",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("player_table"), reason = "the table is reserved when the world is born"))]
    pub seq_sources_per_player: u32,
}

/// The settings `command.envelope.*`, fixed by the build.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.envelope_settings", version = 1, default)]
#[settings(domain = "command.envelope", group = none)]
pub struct CommandEnvelopeSettings {
    /// The warnings a call gives in clear; those after are counted.
    #[reflect(range(MAX_WARNINGS_LEAST..=MAX_WARNINGS_MOST), unit = "count(warnings)")]
    #[setting(default = t3dd_command::MAX_WARNINGS_SETTING.value(), machine = none,
              origin = "reasoning: the warnings a call gives in clear, those after counted",
              writer = author,
              takes_effect = build(reason = "the length of the fixed array of the envelope, which spares an allocation"))]
    pub max_warnings: u64,
}

/// The settings `job.*`: the background jobs of the commands.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "job.settings", version = 1, default)]
#[settings(domain = "job", group = none)]
pub struct JobSettings {
    /// The longest wait for a job.
    #[reflect(range(b::JOB_WAIT_MAX_MS_LEAST..=b::JOB_WAIT_MAX_MS_MOST), unit = "ms")]
    #[setting(default = d::JOB_WAIT_MAX_MS, machine = none,
              origin = "trillion3d: trillion3d-actions-et-mcp.md §3.6, a wait under a delay of transport of 60 s",
              sources = "project, user, session", writer = author)]
    pub wait_max_ms: u32,

    /// The ended jobs kept.
    #[reflect(range(b::JOB_FINISHED_KEPT_LEAST..=b::JOB_FINISHED_KEPT_MOST), unit = "count(jobs)")]
    #[setting(default = d::JOB_FINISHED_KEPT, machine = none,
              origin = "trillion3d: trillion3d-actions-et-mcp.md §3.6",
              sources = "project", writer = author)]
    pub finished_kept: u32,

    /// The jobs running or paused at once.
    #[reflect(range(b::JOB_MAX_RUNNING_LEAST..=b::JOB_MAX_RUNNING_MOST), unit = "count(jobs)")]
    #[setting(default = derived(max_running, reads = ["command.inbound_capacity"]),
              origin = "reasoning: as many jobs as an entry point may ask at once",
              sources = "project, session", writer = author)]
    pub max_running: u32,

    /// The folder of the checkpoints of the jobs.
    #[reflect(length(EMPTY_TEXT_BYTES..=PATH_BYTES_MOST))]
    #[setting(default = derived(checkpoint_dir, reads = ["os.user_data_dir"]),
              origin = "fact: os.user_data_dir: a folder of data, never a cache, so that a checkpoint outlives a cleaner",
              sources = "project, user, session", writer = author)]
    pub checkpoint_dir: String,

    /// The checkpoints kept per job.
    #[reflect(range(b::JOB_CHECKPOINT_KEPT_LEAST..=b::JOB_CHECKPOINT_KEPT_MOST), unit = "count(checkpoints)")]
    #[setting(default = d::JOB_CHECKPOINT_KEPT, machine = none,
              origin = "reasoning: enough to resume the last renders cut, bounded so as not to fill the disk (DEC-131)",
              sources = "project, session", writer = author)]
    pub checkpoint_kept: u32,
}

/// The settings `event.*`: the topics and their readers.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "event.settings", version = 1, default)]
#[settings(domain = "event", group = none, check = event_valid)]
pub struct EventSettings {
    /// The records of the ring of a topic.
    #[reflect(range(b::EVENT_RING_CAPACITY_LEAST..=b::EVENT_RING_CAPACITY_MOST), unit = "count(records)")]
    #[setting(default = d::EVENT_RING_CAPACITY, machine = none,
              origin = "to_measure: a few seconds of a frequent topic",
              sources = "project, platform", writer = author)]
    pub ring_capacity: u32,

    /// The subscriptions of a source.
    #[reflect(range(b::EVENT_MAX_SUBSCRIPTIONS_LEAST..=b::EVENT_MAX_SUBSCRIPTIONS_MOST),
              unit = "count(subscriptions)")]
    #[setting(default = d::EVENT_MAX_SUBSCRIPTIONS, machine = none,
              origin = "reasoning: a reader follows a few topics",
              sources = "project", writer = author)]
    pub max_subscriptions: u32,

    /// The events of a read when a call gives no limit; at most `read_limit_max`.
    #[reflect(range(b::EVENT_READ_LIMIT_LEAST..=b::EVENT_READ_LIMIT_MOST), unit = "count(events)")]
    #[setting(default = d::EVENT_READ_LIMIT, machine = none,
              origin = "reasoning: a few seconds of a frequent topic per read",
              sources = "user, session", writer = author)]
    pub read_limit: u32,

    /// The most events of a read.
    #[reflect(range(b::EVENT_READ_LIMIT_MAX_LEAST..=b::EVENT_READ_LIMIT_MAX_MOST), unit = "count(events)")]
    #[setting(default = d::EVENT_READ_LIMIT_MAX, machine = none,
              origin = "reasoning: a default ring whole in four reads",
              sources = "project", writer = author)]
    pub read_limit_max: u32,

    /// The longest wait of a read.
    #[reflect(range(b::EVENT_READ_WAIT_MAX_MS_LEAST..=b::EVENT_READ_WAIT_MAX_MS_MOST), unit = "ms")]
    #[setting(default = d::EVENT_READ_WAIT_MAX_MS, machine = none,
              origin = "trillion3d: trillion3d-actions-et-mcp.md §3.6, the reason of job.wait_max_ms",
              sources = "project, user, session", writer = author)]
    pub read_wait_max_ms: u32,
}

/// The events of a read are at most its greatest read.
fn event_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let limit = set.read(EventSettings::READ_LIMIT.field).as_unsigned();
    let most = set.read(EventSettings::READ_LIMIT_MAX.field).as_unsigned();
    match (limit, most) {
        (Some(limit), Some(most)) if limit > most => Err(CombinationError {
            settings: &["event.read_limit", "event.read_limit_max"],
            reason: "the events of a read are at most its greatest read",
        }),
        _ => Ok(()),
    }
}

/// The settings `session.*`: the record of the calls.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "session.settings", version = 1, default)]
#[settings(domain = "session", group = none)]
pub struct SessionSettings {
    /// The calls the record keeps.
    #[reflect(range(b::SESSION_CALLS_CAPACITY_LEAST..=b::SESSION_CALLS_CAPACITY_MOST), unit = "count(calls)")]
    #[setting(default = d::SESSION_CALLS_CAPACITY, machine = none,
              origin = "reasoning: a session of an agent fits",
              sources = "project, user", writer = author,
              takes_effect = reload(resource("call_record"), reason = "the ring is made at the first call"))]
    pub calls_capacity: u32,

    /// The file the record is copied to; empty: none.
    #[reflect(length(EMPTY_TEXT_BYTES..=PATH_BYTES_MOST))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: no copy on the disk unless asked",
              sources = "user, session", writer = author)]
    pub calls_file: String,

    /// The arguments kept per source.
    #[reflect(range(b::SESSION_ARGS_LOG_BYTES_LEAST..=b::SESSION_ARGS_LOG_BYTES_MOST), unit = "bytes")]
    #[setting(default = d::SESSION_ARGS_LOG_BYTES, machine = none,
              origin = "reasoning: 4 096 calls of 1 KiB, as many as session.calls_capacity",
              sources = "project, user", writer = author,
              takes_effect = reload(resource("args_log"), reason = "the ring is made at the first call of the source"))]
    pub args_log_bytes: u64,
}

/// The settings `script.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "script.settings", version = 1, default)]
#[settings(domain = "script", group = none)]
pub struct ScriptSettings {
    /// Whether a script stops at its first error.
    #[setting(default = d::SCRIPT_STOP_ON_ERROR, machine = none,
              origin = "reasoning: a replay that goes on past an error plays another game",
              sources = "session", writer = author)]
    pub stop_on_error: bool,
}

/// The settings `gesture.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gesture.settings", version = 1, default)]
#[settings(domain = "gesture", group = none)]
pub struct GestureSettings {
    /// The longest gesture.
    #[reflect(range(b::GESTURE_MAX_DURATION_MS_LEAST..=b::GESTURE_MAX_DURATION_MS_MOST), unit = "ms")]
    #[setting(default = d::GESTURE_MAX_DURATION_MS, machine = none,
              origin = "reasoning: ten minutes cover an interrupted gesture without leaving one open for ever",
              sources = "project, user", writer = author)]
    pub max_duration_ms: u32,

    /// The gestures open at once per track.
    #[reflect(range(b::GESTURE_MAX_OPEN_LEAST..=b::GESTURE_MAX_OPEN_MOST), unit = "count(gestures)")]
    #[setting(default = d::GESTURE_MAX_OPEN, machine = none,
              origin = "reasoning: a person holds one gesture at a time; room for the interface and a few agents",
              sources = "project", writer = author)]
    pub max_open: u32,
}

/// The settings `confirmation.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "confirmation.settings", version = 1, default)]
#[settings(domain = "confirmation", group = none)]
pub struct ConfirmationSettings {
    /// How long a confirmation waits for a person.
    #[reflect(range(b::CONFIRMATION_TTL_MS_LEAST..=b::CONFIRMATION_TTL_MS_MOST), unit = "ms")]
    #[setting(default = d::CONFIRMATION_TTL_MS, machine = none,
              origin = "reasoning: the time a person reads a plan and answers",
              sources = "project, user", writer = author)]
    pub ttl_ms: u32,

    /// The confirmations that wait at once.
    #[reflect(range(b::CONFIRMATION_MAX_PENDING_LEAST..=b::CONFIRMATION_MAX_PENDING_MOST),
              unit = "count(confirmations)")]
    #[setting(default = d::CONFIRMATION_MAX_PENDING, machine = none,
              origin = "reasoning: a person settles a few asks at a time",
              sources = "project, user", writer = author)]
    pub max_pending: u32,
}

/// The settings `history.*`: the steps of the documents.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "history.settings", version = 1, default)]
#[settings(domain = "history", group = none)]
pub struct HistorySettings {
    /// The steps of a document.
    #[reflect(range(b::HISTORY_MAX_STEPS_LEAST..=b::HISTORY_MAX_STEPS_MOST), unit = "count(steps)")]
    #[setting(default = d::HISTORY_MAX_STEPS, machine = none,
              origin = "reasoning: the true bound is in bytes",
              sources = "project, user, session", writer = author)]
    pub max_steps: u32,

    /// The bytes of the history of a document.
    #[reflect(range(b::HISTORY_MAX_BYTES_LEAST..=b::HISTORY_MAX_BYTES_MOST), unit = "bytes")]
    #[setting(default = d::HISTORY_MAX_BYTES, machine = none,
              origin = "to_measure: bench/scene-document",
              sources = "project, user, session", writer = author)]
    pub max_bytes: u64,

    /// The bytes of every history together: a share of the allowed memory.
    #[reflect(range(b::HISTORY_MAX_TOTAL_BYTES_LEAST..=MEMORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(history_total_bytes,
                                reads = ["memory.allowed_bytes", "history.total_memory_permille"]),
              origin = "fact: memory.allowed_bytes: the history never takes the place of the world on a small machine",
              sources = "project, platform, user", writer = author)]
    pub max_total_bytes: u64,

    /// The share of the allowed memory of the rule of `max_total_bytes`, in thousandths.
    #[reflect(range(b::HISTORY_TOTAL_MEMORY_PERMILLE_LEAST..=b::HISTORY_TOTAL_MEMORY_PERMILLE_MOST),
              unit = "count(permille)")]
    #[setting(default = d::HISTORY_TOTAL_MEMORY_PERMILLE, machine = none,
              origin = "reasoning: an eighth of the allowed memory",
              sources = "project, platform", writer = author)]
    pub total_memory_permille: u32,
}

/// The settings `persist.*`: the writes that keep the former version.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "persist.settings", version = 1, default)]
#[settings(domain = "persist", group = none)]
pub struct PersistSettings {
    /// The copies kept per path.
    #[reflect(range(b::PERSIST_BACKUPS_KEPT_LEAST..=b::PERSIST_BACKUPS_KEPT_MOST), unit = "count(copies)")]
    #[setting(default = d::PERSIST_BACKUPS_KEPT, machine = none,
              origin = "reasoning: enough to come back over a few writes of one file",
              sources = "project, user", writer = author)]
    pub backups_kept: u32,

    /// How the files are made durable.
    #[setting(default = SyncChoice::Full, machine = none,
              origin = "measure: bench/resultats/P1/prep-scene-formats.json (Q-SC6: 16 files of 1 MiB in 77.2 ms)",
              sources = "project, platform, session", writer = author)]
    pub sync: SyncChoice,

    /// The folder of the kept copies.
    #[reflect(length(EMPTY_TEXT_BYTES..=PATH_BYTES_MOST))]
    #[setting(default = derived(backup_dir, reads = ["os.user_data_dir"]),
              origin = "fact: os.user_data_dir: a folder of data, never a cache",
              sources = "user", writer = author)]
    pub backup_dir: String,

    /// The files made aside before one is held, against a race between two writers.
    #[reflect(range(b::PERSIST_LOCK_ATTEMPTS_LEAST..=b::PERSIST_LOCK_ATTEMPTS_MOST), unit = "count(attempts)")]
    #[setting(default = d::PERSIST_LOCK_ATTEMPTS, machine = none,
              origin = "reasoning: the tries of a setting aside against a race between two writers",
              sources = "project, session", writer = author)]
    pub lock_attempts: u32,
}

/// Every set of `CommandCoreSettings`.
pub const COMMAND_SETS: &[&SettingSetDecl] = &[
    CommandSettings::DECL,
    CommandSearchSettings::DECL,
    CommandPlaySettings::DECL,
    CommandEnvelopeSettings::DECL,
    JobSettings::DECL,
    EventSettings::DECL,
    SessionSettings::DECL,
    ScriptSettings::DECL,
    GestureSettings::DECL,
    ConfirmationSettings::DECL,
    HistorySettings::DECL,
    PersistSettings::DECL,
];

/// The settings of `t3dd_command`, at the values the registry resolved.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CommandCoreSettings {
    /// `command.*`.
    pub command: CommandSettings,
    /// `command.search.*`.
    pub search: CommandSearchSettings,
    /// `command.play.*`.
    pub play: CommandPlaySettings,
    /// `command.envelope.*`.
    pub envelope: CommandEnvelopeSettings,
    /// `job.*`.
    pub job: JobSettings,
    /// `event.*`.
    pub event: EventSettings,
    /// `session.*`.
    pub session: SessionSettings,
    /// `script.*`.
    pub script: ScriptSettings,
    /// `gesture.*`.
    pub gesture: GestureSettings,
    /// `confirmation.*`.
    pub confirmation: ConfirmationSettings,
    /// `history.*`.
    pub history: HistorySettings,
    /// `persist.*`.
    pub persist: PersistSettings,
}

/// A path setting as `t3dd_command` takes it: none when empty.
fn path_of(text: &str) -> Option<PathBuf> {
    (!text.is_empty()).then(|| PathBuf::from(text))
}

impl CommandCoreSettings {
    /// The plain values `t3dd_command` takes.
    pub fn values(&self) -> CommandSettingsValues {
        let search = &self.search;
        let mut weights = d::SEARCH_FIELD_WEIGHTS;
        for (weight, given) in weights.iter_mut().zip(search.field_weights.iter()) {
            *weight = given;
        }
        CommandSettingsValues {
            max_waiting_calls: self.command.max_waiting_calls,
            inbound_capacity: self.command.inbound_capacity,
            outbound_capacity: self.command.outbound_capacity,
            suggestions: self.command.suggestions,
            batch_max_steps: self.command.batch_max_steps,
            list_limit: self.command.list_limit,
            list_limit_max: self.command.list_limit_max,
            job_wait_max_ms: self.job.wait_max_ms,
            job_finished_kept: self.job.finished_kept,
            job_max_running: self.job.max_running,
            job_checkpoint_kept: self.job.checkpoint_kept,
            event_ring_capacity: self.event.ring_capacity,
            event_max_subscriptions: self.event.max_subscriptions,
            event_read_limit: self.event.read_limit,
            event_read_limit_max: self.event.read_limit_max,
            event_read_wait_max_ms: self.event.read_wait_max_ms,
            confirmation_ttl_ms: self.confirmation.ttl_ms,
            confirmation_max_pending: self.confirmation.max_pending,
            gesture_max_duration_ms: self.gesture.max_duration_ms,
            gesture_max_open: self.gesture.max_open,
            history_max_steps: self.history.max_steps,
            history_max_bytes: self.history.max_bytes,
            history_max_total_bytes: self.history.max_total_bytes,
            session_calls_capacity: self.session.calls_capacity,
            session_calls_file: path_of(&self.session.calls_file),
            session_args_log_bytes: self.session.args_log_bytes,
            persist_backups_kept: self.persist.backups_kept,
            persist_sync: self.persist.sync.sync(),
            persist_lock_attempts: self.persist.lock_attempts,
            persist_backup_dir: path_of(&self.persist.backup_dir),
            job_checkpoint_dir: path_of(&self.job.checkpoint_dir),
            script_stop_on_error: self.script.stop_on_error,
            search: SearchSettings {
                synonyms: parse_synonyms(&search.synonyms).unwrap_or_default(),
                stemming: search.stemming.stemming(),
                stop_words: search.stop_words.iter().collect(),
                field_weights: weights,
                bm25_k1: search.bm25_k1,
                bm25_b: search.bm25_b,
                short_word_letters: search.short_word_letters,
            },
        }
    }
}

/// The fields of `CommandSettingsValues` that differ between `before` and `after`.
pub fn changed_fields(
    before: &CommandSettingsValues,
    after: &CommandSettingsValues,
) -> CommandSettingsChanged {
    use SettingField as F;
    let mut changed = CommandSettingsChanged::default();
    let mut mark = |differ: bool, field: SettingField| {
        if differ {
            changed = changed.with(field);
        }
    };
    mark(
        before.max_waiting_calls != after.max_waiting_calls,
        F::MaxWaitingCalls,
    );
    mark(
        before.inbound_capacity != after.inbound_capacity,
        F::InboundCapacity,
    );
    mark(
        before.outbound_capacity != after.outbound_capacity,
        F::OutboundCapacity,
    );
    mark(before.suggestions != after.suggestions, F::Suggestions);
    mark(
        before.batch_max_steps != after.batch_max_steps,
        F::BatchMaxSteps,
    );
    mark(before.list_limit != after.list_limit, F::ListLimit);
    mark(
        before.list_limit_max != after.list_limit_max,
        F::ListLimitMax,
    );
    mark(
        before.job_wait_max_ms != after.job_wait_max_ms,
        F::JobWaitMaxMs,
    );
    mark(
        before.job_finished_kept != after.job_finished_kept,
        F::JobFinishedKept,
    );
    mark(
        before.job_max_running != after.job_max_running,
        F::JobMaxRunning,
    );
    mark(
        before.job_checkpoint_kept != after.job_checkpoint_kept,
        F::JobCheckpointKept,
    );
    mark(
        before.event_ring_capacity != after.event_ring_capacity,
        F::EventRingCapacity,
    );
    mark(
        before.event_max_subscriptions != after.event_max_subscriptions,
        F::EventMaxSubscriptions,
    );
    mark(
        before.event_read_limit != after.event_read_limit,
        F::EventReadLimit,
    );
    mark(
        before.event_read_limit_max != after.event_read_limit_max,
        F::EventReadLimitMax,
    );
    mark(
        before.event_read_wait_max_ms != after.event_read_wait_max_ms,
        F::EventReadWaitMaxMs,
    );
    mark(
        before.confirmation_ttl_ms != after.confirmation_ttl_ms,
        F::ConfirmationTtlMs,
    );
    mark(
        before.confirmation_max_pending != after.confirmation_max_pending,
        F::ConfirmationMaxPending,
    );
    mark(
        before.gesture_max_duration_ms != after.gesture_max_duration_ms,
        F::GestureMaxDurationMs,
    );
    mark(
        before.gesture_max_open != after.gesture_max_open,
        F::GestureMaxOpen,
    );
    mark(
        before.history_max_steps != after.history_max_steps,
        F::HistoryMaxSteps,
    );
    mark(
        before.history_max_bytes != after.history_max_bytes,
        F::HistoryMaxBytes,
    );
    mark(
        before.history_max_total_bytes != after.history_max_total_bytes,
        F::HistoryMaxTotalBytes,
    );
    mark(
        before.session_calls_capacity != after.session_calls_capacity,
        F::SessionCallsCapacity,
    );
    mark(
        before.session_calls_file != after.session_calls_file,
        F::SessionCallsFile,
    );
    mark(
        before.session_args_log_bytes != after.session_args_log_bytes,
        F::SessionArgsLogBytes,
    );
    mark(
        before.persist_backups_kept != after.persist_backups_kept,
        F::PersistBackupsKept,
    );
    mark(before.persist_sync != after.persist_sync, F::PersistSync);
    mark(
        before.persist_lock_attempts != after.persist_lock_attempts,
        F::PersistLockAttempts,
    );
    mark(
        before.persist_backup_dir != after.persist_backup_dir,
        F::PersistBackupDir,
    );
    mark(
        before.job_checkpoint_dir != after.job_checkpoint_dir,
        F::JobCheckpointDir,
    );
    mark(
        before.script_stop_on_error != after.script_stop_on_error,
        F::ScriptStopOnError,
    );
    mark(before.search != after.search, F::Search);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_defaults_are_those_of_the_crate() {
        let mut sets = CommandCoreSettings::default();
        let defaults = CommandSettingsValues::with_rules(None, 0);
        // The rules on a machine that tells nothing, as the registry resolves them.
        sets.history.max_total_bytes = defaults.history_max_total_bytes;
        sets.job.max_running = defaults.job_max_running;
        assert_eq!(sets.values(), defaults);
    }

    #[test]
    fn a_change_marks_its_field_alone() {
        let before = CommandCoreSettings::default().values();
        let mut after = before.clone();
        assert_eq!(
            changed_fields(&before, &after),
            CommandSettingsChanged::default()
        );
        after.suggestions += 1;
        let changed = changed_fields(&before, &after);
        assert!(changed.has(SettingField::Suggestions));
        assert_eq!(
            changed,
            CommandSettingsChanged::default().with(SettingField::Suggestions)
        );
    }

    #[test]
    fn combinations_are_judged() {
        let mut command = CommandSettings::default();
        command.list_limit = command.list_limit_max + 1;
        assert!(command_valid(&command).is_err());
        let mut event = EventSettings::default();
        event.read_limit = event.read_limit_max + 1;
        assert!(event_valid(&event).is_err());
        let mut search = CommandSearchSettings {
            synonyms: String::from("no tab here"),
            ..CommandSearchSettings::default()
        };
        assert!(search_valid(&search).is_err());
        search = CommandSearchSettings {
            field_weights: SettingList::of(&[b::SEARCH_FIELD_WEIGHT_LEAST; FIELDS]),
            ..CommandSearchSettings::default()
        };
        assert!(search_valid(&search).is_err());
    }
}

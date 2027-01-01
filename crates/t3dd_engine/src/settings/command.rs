//! The settings of `t3dd_command` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md §9.4; docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md §9):
//! `t3dd_settings` depends on `t3dd_command`, so the facade declares them, in its own sets,
//! each default and each bound named by the constants `t3dd_command` publishes for them.
//! `CommandCoreSettings` gathers them; its values become `CommandSettingsValues` at the
//! construction of the registry and at each change.

use std::path::PathBuf;
use t3dd_settings::fact_names::{MEMORY_ALLOWED_BYTES, USER_DATA_DIR};

use t3dd_command::settings::bounds as b;
use t3dd_command::settings::defaults as d;
use t3dd_command::settings::names as n;
use t3dd_command::settings::{
    PATH_BYTES_MOST, PersistSync, SearchSettings, Stemming, field_weights_refusal,
    history_total_bytes_rule, source_subscriptions_rule,
};
use t3dd_command::{
    CommandSettingsValues, FIELDS, LatePolicy, MAX_WARNINGS_LEAST, MAX_WARNINGS_MOST,
    SHIPPED_SYNONYMS, parse_synonyms,
};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{
    CombinationError, FactView, SettingList, SettingSetDecl, SettingSetValue, SettingValue,
    Settings,
};

use crate::settings::memory::{MEMORY_BYTES_HIGHEST, allowed_of};

/// Setting bound (job.checkpoint_dir): empty, which says the folder is not given; the least
/// of `session.calls_file`, `persist.backup_dir`, `command.search.synonyms` and
/// `command.search.stop_words` too.
pub const EMPTY_TEXT_BYTES: u32 = 0;

/// Fixed (structure): the fields the search weighs, `t3dd_command::FIELDS`, in the width of a
/// length of a list.
pub const SEARCH_FIELDS: u32 = t3dd_base::exact_u32_of_usize(FIELDS);

// ----- the rules ---------------------------------------------------------------------------

/// `persist.backup_dir`: `t3dd/backup` under the folder of data of the user.
fn backup_dir(view: &FactView<'_>) -> SettingValue {
    view.folder_under(USER_DATA_DIR, d::BACKUP_SUBDIR)
}

/// `job.checkpoint_dir`: `t3dd/jobs` under the folder of data of the user.
fn checkpoint_dir(view: &FactView<'_>) -> SettingValue {
    view.folder_under(USER_DATA_DIR, d::CHECKPOINT_SUBDIR)
}

/// `history.max_total_bytes`: its share of the memory allowed to the process.
fn history_total_bytes(view: &FactView<'_>) -> SettingValue {
    let permille = view.setting_u32_or(
        HistorySettings::TOTAL_MEMORY_PERMILLE_NAME,
        d::HISTORY_TOTAL_MEMORY_PERMILLE,
    );
    SettingValue::Unsigned(history_total_bytes_rule(allowed_of(view), permille))
}

/// `job.max_running`: the calls a track takes at once.
fn max_running(view: &FactView<'_>) -> SettingValue {
    let capacity = view
        .setting_unsigned(CommandSettings::INBOUND_CAPACITY_NAME)
        .unwrap_or(u64::from(d::JOB_MAX_RUNNING));
    SettingValue::Unsigned(capacity)
}

/// `event.max_source_subscriptions`: `event.max_subscriptions` divided by
/// `event.source_subscriptions_divisor`, at least one.
fn max_source_subscriptions(view: &FactView<'_>) -> SettingValue {
    let topic = view.setting_u32_or(
        EventSettings::MAX_SUBSCRIPTIONS_NAME,
        d::EVENT_MAX_SUBSCRIPTIONS,
    );
    let divisor = view.setting_u32_or(
        EventSettings::SOURCE_SUBSCRIPTIONS_DIVISOR_NAME,
        d::EVENT_SOURCE_SUBSCRIPTIONS_DIVISOR,
    );
    SettingValue::Unsigned(u64::from(source_subscriptions_rule(topic, divisor)))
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

    /// The share of the queue of a track that the calls waiting for a long undo or redo take;
    /// past it, a call on a document held is refused `busy`.
    #[reflect(range(b::UNDO_WAIT_PERMILLE_LEAST..=b::UNDO_WAIT_PERMILLE_MOST),
              unit = "count(permille)")]
    #[setting(default = d::UNDO_WAIT_PERMILLE, machine = none,
              origin = "reasoning: half the queue, a burst of an agent of a few hundred calls; the other half stays to the other documents",
              scope = track, sources = "project, session", writer = author)]
    pub undo_wait_permille: u32,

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

    /// The keys of request a source of the link or of the host that serves MCP itself holds, in
    /// flight or kept with their answers (no other source keeps any): calling again with one
    /// joins its call still in flight, or gives its answer kept, instead of applying again; with
    /// every place in flight, a new key is refused `busy`. At 0, no key is held. Taken at the
    /// next call with a key of such a source; the link applies it to its sources, living and
    /// gone, at its next turn.
    #[reflect(range(b::REQUEST_KEYS_KEPT_LEAST..=b::REQUEST_KEYS_KEPT_MOST), unit = "count(keys)")]
    #[setting(default = d::REQUEST_KEYS_KEPT, machine = none,
              origin = "reasoning: the calls a client may have to call again after a cut or a wait that ran out, with room",
              sources = "project", writer = author)]
    pub request_keys_kept: u32,

    /// Bytes the kept answers of one source may take: past it, the oldest go; an answer longer
    /// than it is kept as its refusal, which says the call was applied. Taken as
    /// `command.request_keys_kept`.
    #[reflect(range(b::REQUEST_KEYS_BYTES_LEAST..=b::REQUEST_KEYS_BYTES_MOST), unit = "bytes")]
    #[setting(default = d::REQUEST_KEYS_BYTES, machine = none,
              origin = "reasoning: the answers of the calls that write are the effective state after their application, of the order of a KiB; 256 keys of a page of the catalogue (64 KiB) make 16 MiB",
              sources = "project", writer = author)]
    pub request_keys_bytes: u64,

    /// How long the calls asked before `engine.stop` may stay stuck for want of room, none of
    /// them moving on, before the stop passes ahead of them; 0: at the first look. A reader
    /// that only reads slowly moves them on, and the stop waits its turn; answers read that
    /// leave them stuck (those of other tracks) do not hold the stop back. It also bounds the
    /// time the HTTP server of the tool gives, at its stop, to the answers of the calls it
    /// accepted.
    #[reflect(range(b::STOP_WAIT_MAX_MS_LEAST..=b::STOP_WAIT_MAX_MS_MOST), unit = "ms")]
    #[setting(default = d::STOP_WAIT_MAX_MS, machine = none,
              origin = "reasoning: calls that do not move for a second are held by a reader that reads no more; a person who asked the stop waits no longer than that for it",
              sources = "project, session", writer = author)]
    pub stop_wait_max_ms: u32,

    /// Bytes of the JSON of one value whose type the call names (a value of a component, of a
    /// resource, of an event; the arguments a batch or `command.call` carries): past it, the
    /// call is refused at the place of that value. Read by the gate for the commands that carry
    /// such values only.
    #[reflect(range(b::VALUE_MAX_BYTES_LEAST..=b::VALUE_MAX_BYTES_MOST), unit = "bytes")]
    #[setting(default = d::VALUE_MAX_BYTES, machine = none,
              origin = "reasoning: a value of a component, of a resource or of an event makes a few hundred bytes; a heavier datum is an asset",
              sources = "project", writer = author)]
    pub value_max_bytes: u64,
}

/// The page of a list is at most its greatest page.
fn command_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CombinationError::unless_at_most(
        set,
        (
            CommandSettings::LIST_LIMIT.field,
            CommandSettings::LIST_LIMIT_MAX.field,
        ),
        CombinationError {
            settings: &[
                CommandSettings::LIST_LIMIT_NAME,
                CommandSettings::LIST_LIMIT_MAX_NAME,
            ],
            reason: "the page of a list is at most its greatest page",
        },
    )
}

/// The settings `command.search.*`: the search of the catalogue.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.search_settings", version = 1, default)]
#[settings(domain = "command.search", group = none, check = search_valid)]
pub struct CommandSearchSettings {
    /// Pairs of common words and words of the catalogue, one pair per line, a tab between:
    /// they widen the query, never the index.
    #[reflect(length(EMPTY_TEXT_BYTES..=b::SEARCH_SYNONYMS_BYTES_MOST))]
    #[setting(default = String::from(SHIPPED_SYNONYMS), machine = none,
              origin = "to_measure: prep-commandes-recherche",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub synonyms: String,

    /// How the search folds a word.
    #[setting(default = Stemming::Plural, machine = none,
              origin = "to_measure: prep-commandes-recherche; the domains are singular, the queries plural",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the index of the search is made when the registry freezes"))]
    pub stemming: Stemming,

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
            settings: &[CommandSearchSettings::SYNONYMS_NAME],
            reason: "the table of synonyms holds a line that is not two words and a tab between, or too many lines",
        });
    }
    // The rule of the weights is that of `t3dd_command`, called, never written again here.
    if let Some(search) = value_as::<CommandSearchSettings>(set)
        && field_weights_refusal(&weights_of(&search.field_weights)).is_some()
    {
        return Err(CombinationError {
            settings: &[CommandSearchSettings::FIELD_WEIGHTS_NAME],
            reason: "a weight of the search is out of its range, or none is above zero",
        });
    }
    Ok(())
}

/// The settings `command.play.*`: the game actions of a track, read by node 1.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.play_settings", version = 1, default)]
#[settings(domain = "command.play", group = none)]
pub struct CommandPlaySettings {
    /// The actions a player gives per second: read only by the rule of `max_per_tick` when it
    /// is empty, which gives this count over the rate, brought under the highest bound of
    /// `max_per_tick`. A `max_per_tick` given replaces that rule: this setting then applies to
    /// nothing.
    #[reflect(range(b::PLAY_MAX_PER_SECOND_LEAST..=b::PLAY_MAX_PER_SECOND_MOST), unit = "count(actions)")]
    #[setting(default = d::PLAY_MAX_PER_SECOND, machine = none,
              origin = "to_measure: bench/session-solo; several devices and continuous commands without cutting an honest player",
              scope = track, sources = "project, platform, scene, session", writer = author)]
    pub max_per_second: u32,

    /// The actions a player gives per step; empty: the rule, `max_per_second` over the rate,
    /// brought under the highest bound of this setting. A value given replaces the rule:
    /// `max_per_second` then does not apply.
    #[reflect(range(b::PLAY_MAX_PER_TICK_LEAST..=b::PLAY_MAX_PER_TICK_MOST), unit = "count(actions)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, the quota checked each step by a counter",
              scope = track, simulation, sources = "project, platform, scene, session", writer = author)]
    pub max_per_tick: Option<u32>,

    /// How far ahead an action may be dated.
    #[reflect(range(b::PLAY_MAX_LEAD_MS_LEAST..=b::PLAY_MAX_LEAD_MS_MOST), unit = "ms")]
    #[setting(default = d::PLAY_MAX_LEAD_MS, machine = none,
              origin = "reasoning: a round trip of 200 ms and its margin, the worst case held",
              scope = track, sources = "project, platform, scene, session", writer = author)]
    pub max_lead_ms: u32,

    /// What a late action becomes: applied at once, or refused and counted. The release of a button
    /// held plays all the same.
    #[setting(default = LatePolicy::ApplyNow, machine = none,
              origin = "reasoning: nothing comes late in the world that decides in P1; losing nothing is the safe rule",
              scope = track, simulation, sources = "project, session", writer = author)]
    pub late_policy: LatePolicy,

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

    /// The buttons a player may hold whose release always plays, whatever its quota. Each one held
    /// lets one action past `max_per_tick`. Past this count, a new press is refused.
    #[reflect(range(b::PLAY_HELD_PER_PLAYER_LEAST..=b::PLAY_HELD_PER_PLAYER_MOST),
              unit = "count(buttons)")]
    #[setting(default = d::PLAY_HELD_PER_PLAYER, machine = none,
              origin = "reasoning: ten fingers on a keyboard, with the buttons of a mouse and of a pad, several times over",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("player_table"), reason = "the table is reserved when the world is born"))]
    pub held_per_player: u32,

    /// The places of each action in the queue that gives an authority the actions of its mirror;
    /// empty: the rule, every action of the steps the mirror may lead by.
    #[reflect(range(b::PLAY_PAIR_QUEUE_CAPACITY_LEAST..=b::PLAY_PAIR_QUEUE_CAPACITY_MOST),
              unit = "count(actions)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, everything a mirror copies before the authority reads",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("play_pair_queue"), reason = "the queue is reserved when the pair forms"))]
    pub pair_queue_capacity: Option<u32>,

    /// The actions kept of a track that may go back; empty: the rule, every action its players may
    /// give in the steps it keeps. Too few, and the steps whose actions are gone are not played
    /// again. 0 keeps none.
    #[reflect(range(b::PLAY_LOG_CAPACITY_LEAST..=b::PLAY_LOG_CAPACITY_MOST),
              unit = "count(actions)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, everything the players may give in the steps kept",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("play_log"), reason = "the journal is reserved when the track begins to keep its steps"))]
    pub log_capacity: Option<u32>,
}

/// The settings `command.envelope.*`, fixed by the build.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.envelope_settings", version = 1, default)]
#[settings(domain = "command.envelope", group = none)]
pub struct CommandEnvelopeSettings {
    /// The warnings a call gives in clear; those after are counted.
    #[reflect(range(MAX_WARNINGS_LEAST..=MAX_WARNINGS_MOST), unit = "count(warnings)")]
    #[setting(default = t3dd_command::MAX_WARNINGS_DEFAULT, machine = none,
              origin = "reasoning: the warnings a call gives in clear, those after counted",
              writer = author,
              takes_effect = build(value = t3dd_command::MAX_WARNINGS_SETTING.value(),
                                   reason = "the length of the fixed array of the envelope, which spares an allocation"))]
    pub max_warnings: u64,
}

/// The settings `command.local.*`: the calls the program makes itself, from its own thread
/// (the windows of the editor).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.local_settings", version = 1, default)]
#[settings(domain = "command.local", group = none)]
pub struct CommandLocalSettings {
    /// The envelopes a source that gives them back keeps for its next calls, each with the
    /// boxes of its last command: a call of a command that has its envelope kept allocates
    /// nothing. At 0, every call makes its envelope. Read at each call; a smaller value lets
    /// what passes it go at the next give back, a greater one is made when the source makes its
    /// reserve again.
    #[reflect(range(b::LOCAL_ENVELOPE_RESERVE_LEAST..=b::LOCAL_ENVELOPE_RESERVE_MOST), unit = "count(envelopes)")]
    #[setting(default = d::LOCAL_ENVELOPE_RESERVE, machine = none,
              origin = "reasoning: a continuous gesture sends a call per image, read at most an image later; four images in flight make four calls in flight; twice that lets two gestures pass at once without a miss; to_measure: bench/editeur-interface-locale",
              sources = "project, user, session", writer = author)]
    pub envelope_reserve: u32,

    /// The local sources the host may hold open at once: the calls of a window of the program
    /// whose answers come to it apart, never through the queue the link reads. The index of
    /// their places costs a line of cache each, a place holding its words alone on it; the queue
    /// of a place is made at its opening only. At 0, no local source opens.
    #[reflect(range(b::LOCAL_SOURCES_MAX_LEAST..=b::LOCAL_SOURCES_MAX_MOST), unit = "count(sources)")]
    #[setting(default = d::LOCAL_SOURCES_MAX, machine = none,
              origin = "reasoning: the editor holds six local sources (the link of its host, its session, the module of the window, the view in space, the debugging, the reader of the schema at the start), and sixteen leave room for its next readers and for the tools in the same process",
              sources = "project", writer = author,
              takes_effect = reload(resource("command_registry"), reason = "the index of the places is made when the registry freezes"))]
    pub sources_max: u32,

    /// The answers a local source holds in flight: a call that would pass them is refused
    /// `command.busy`, nothing lost. Its queue and its overflow take 16 bytes a case each: 2 KiB
    /// per local source open at the default.
    #[reflect(range(b::LOCAL_ANSWERS_CAPACITY_LEAST..=b::LOCAL_ANSWERS_CAPACITY_MOST), unit = "count(envelopes)")]
    #[setting(default = d::LOCAL_ANSWERS_CAPACITY, machine = none,
              origin = "reasoning: a call holds at most four places; 64 leave sixteen calls in flight at worst, more than the reserve of envelopes and a burst of a window; the queue and its overflow, 16 bytes a case each, make 2 KiB per source",
              sources = "project", writer = author,
              takes_effect = reload(resource("local_source_queue"), reason = "the queue of a place is made again at its next opening when its capacity differs"))]
    pub answers_capacity: u32,
}

/// The settings `command.provider.*`: the providers outside the host whose commands the registry
/// inscribes (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1). Declared under the option
/// `federation` of the facade only: a shipped game holds neither them nor the commands of the
/// federation.
#[cfg(feature = "federation")]
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "command.provider_settings", version = 1, default)]
#[settings(domain = "command.provider", group = none)]
pub struct CommandProviderSettings {
    /// The most bytes the transport of a provider reads of an output: a catalogue, read whole
    /// before its names are sorted, or an envelope. Past it, the reading is refused
    /// `command.limit_exceeded`, nothing inscribed. Read at each hand over to the transport.
    #[reflect(range(b::PROVIDER_READ_BYTES_MAX_LEAST..=b::PROVIDER_READ_BYTES_MAX_MOST), unit = "bytes")]
    #[setting(default = d::PROVIDER_READ_BYTES_MAX, machine = none,
              origin = "reasoning: the greatest output a provider makes read is a catalogue; measured on 2026-12-13, the catalogue of the tooling makes 60 941 bytes with texts and that of a host of the engine 347 801; 16 MiB leave twenty-five times the estimate of the tool t3dd (650 KiB); to_measure: bench/editeur-reglages",
              sources = "project, user, session", writer = author)]
    pub read_bytes_max: u64,

    /// The places of the table of the federated names: each name a provider inscribes keeps its
    /// place the life of the registry, about 16 bytes each. Past them, `command.provider.enable` is
    /// refused `command.limit_exceeded`, nothing inscribed.
    #[reflect(range(b::PROVIDER_COMMANDS_MAX_LEAST..=b::PROVIDER_COMMANDS_MAX_MOST), unit = "count(names)")]
    #[setting(default = d::PROVIDER_COMMANDS_MAX, machine = none,
              origin = "reasoning: the tooling inscribes 19 commands (counted on 2026-12-13), the tool t3dd a hundred at most; 1 024 are more than eight times both and leave names to change from one version to the next",
              sources = "project, user, session", writer = author,
              takes_effect = reload(resource("command_registry"), reason = "the table of the names is made at the first declaration of a provider"))]
    pub commands_max: u32,
}

/// The settings `job.*`: the background jobs of the commands.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "job.settings", version = 1, default)]
#[settings(domain = "job", group = none)]
pub struct JobSettings {
    /// The longest wait for a job.
    #[reflect(range(b::JOB_WAIT_MAX_MS_LEAST..=b::JOB_WAIT_MAX_MS_MOST), unit = "ms")]
    #[setting(default = d::JOB_WAIT_MAX_MS, machine = none,
              origin = "trillion3d: the actions and MCP, reported in docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md, a wait under a delay of transport of 60 s",
              sources = "project, user, session", writer = author)]
    pub wait_max_ms: u32,

    /// The ended jobs kept.
    #[reflect(range(b::JOB_FINISHED_KEPT_LEAST..=b::JOB_FINISHED_KEPT_MOST), unit = "count(jobs)")]
    #[setting(default = d::JOB_FINISHED_KEPT, machine = none,
              origin = "trillion3d: the actions and MCP, reported in docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md",
              sources = "project", writer = author)]
    pub finished_kept: u32,

    /// The jobs running or paused at once.
    #[reflect(range(b::JOB_MAX_RUNNING_LEAST..=b::JOB_MAX_RUNNING_MOST), unit = "count(jobs)")]
    #[setting(default = derived(max_running, reads = [CommandSettings::INBOUND_CAPACITY_NAME]),
              origin = "reasoning: as many jobs as an entry point may ask at once",
              sources = "project, session", writer = author)]
    pub max_running: u32,

    /// The folder of the checkpoints of the jobs.
    #[reflect(length(EMPTY_TEXT_BYTES..=PATH_BYTES_MOST))]
    #[setting(default = derived(checkpoint_dir, reads = [USER_DATA_DIR]),
              origin = "fact: os.user_data_dir: a folder of data, never a cache, so that a checkpoint outlives a cleaner",
              sources = "project, user, session", writer = author, admin)]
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

    /// The subscriptions of a topic, whatever their connections.
    #[reflect(range(b::EVENT_MAX_SUBSCRIPTIONS_LEAST..=b::EVENT_MAX_SUBSCRIPTIONS_MOST),
              unit = "count(subscriptions)")]
    #[setting(default = d::EVENT_MAX_SUBSCRIPTIONS, machine = none,
              origin = "reasoning: a reader follows a few topics",
              sources = "project", writer = author)]
    pub max_subscriptions: u32,

    /// What the places of a topic are divided by to give the default bound of one connection.
    #[reflect(range(b::EVENT_SOURCE_SUBSCRIPTIONS_DIVISOR_LEAST..=b::EVENT_SOURCE_SUBSCRIPTIONS_DIVISOR_MOST),
              unit = "ratio")]
    #[setting(default = d::EVENT_SOURCE_SUBSCRIPTIONS_DIVISOR, machine = none,
              origin = "reasoning: a quarter of the places of a topic for one connection: a reader follows a few topics, and the other connections keep places; 1 lets one connection take them all",
              sources = "project", writer = author)]
    pub source_subscriptions_divisor: u32,

    /// The subscriptions one connection holds at once; one more is refused.
    #[reflect(range(b::EVENT_MAX_SOURCE_SUBSCRIPTIONS_LEAST..=b::EVENT_MAX_SOURCE_SUBSCRIPTIONS_MOST),
              unit = "count(subscriptions)")]
    #[setting(default = derived(max_source_subscriptions,
                                reads = [EventSettings::MAX_SUBSCRIPTIONS_NAME, EventSettings::SOURCE_SUBSCRIPTIONS_DIVISOR_NAME]),
              origin = "reasoning: a reader follows a few topics; event.max_subscriptions divided by event.source_subscriptions_divisor, at least one, so that the other connections keep places; at most event.max_subscriptions, checked by event.*; at equality, one connection alone may take every place of a topic",
              sources = "project", writer = author)]
    pub max_source_subscriptions: u32,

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
              origin = "trillion3d: the actions and MCP, reported in docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md, the reason of job.wait_max_ms",
              sources = "project, user, session", writer = author)]
    pub read_wait_max_ms: u32,

    /// The shortest time between two passes of the sorter of events at rest, in every host,
    /// when another thread emits (a job that tells its progress at each turn): the host waits
    /// for it, asleep, so that an emitter faster than a pass never keeps a core at work. A read
    /// of events that waits is answered at most this long after its event at rest; in play, at
    /// most when the lot out comes back, or at the nearest due of the loop.
    #[reflect(range(b::EVENT_SORT_INTERVAL_US_LEAST..=b::EVENT_SORT_INTERVAL_US_MOST), unit = "us")]
    #[setting(default = d::EVENT_SORT_INTERVAL_US, machine = none,
              origin = "reasoning: the millisecond granularity of the timers of tokio (tokio::time::sleep)",
              sources = "project, session", writer = author)]
    pub sort_interval_us: u32,
}

/// The two rules of the set `event.*`: the events of a read are at most its greatest read
/// (`event.read_limit` ≤ `event.read_limit_max`), and the subscriptions of a connection are at
/// most those of a topic (`event.max_source_subscriptions` ≤ `event.max_subscriptions`; at
/// equality, one connection alone may take every place of a topic). A default derived from
/// `event.max_subscriptions` always holds the second: only a value written above it is refused.
fn event_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CombinationError::unless_at_most(
        set,
        (
            EventSettings::READ_LIMIT.field,
            EventSettings::READ_LIMIT_MAX.field,
        ),
        CombinationError {
            settings: &[
                EventSettings::READ_LIMIT_NAME,
                EventSettings::READ_LIMIT_MAX_NAME,
            ],
            reason: "the events of a read are at most its greatest read",
        },
    )?;
    CombinationError::unless_at_most(
        set,
        (
            EventSettings::MAX_SOURCE_SUBSCRIPTIONS.field,
            EventSettings::MAX_SUBSCRIPTIONS.field,
        ),
        CombinationError {
            settings: &[
                EventSettings::MAX_SOURCE_SUBSCRIPTIONS_NAME,
                EventSettings::MAX_SUBSCRIPTIONS_NAME,
            ],
            reason: "the subscriptions of a connection are at most those of a topic; below them, \
                     the other connections keep places",
        },
    )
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
              sources = "user, session", writer = author, admin)]
    pub calls_file: String,

    /// The arguments kept per source.
    #[reflect(range(b::SESSION_ARGS_LOG_BYTES_LEAST..=b::SESSION_ARGS_LOG_BYTES_MOST), unit = "bytes")]
    #[setting(default = d::SESSION_ARGS_LOG_BYTES, machine = none,
              origin = "reasoning: 4 096 calls of 1 KiB, as many as session.calls_capacity",
              sources = "project, user", writer = author,
              takes_effect = reload(resource("args_log"), reason = "the ring is made at the first call of the source"))]
    pub args_log_bytes: u64,

    /// The jobs started at the gate the record keeps per source.
    #[reflect(range(b::SESSION_STARTS_CAPACITY_LEAST..=b::SESSION_STARTS_CAPACITY_MOST), unit = "count(starts)")]
    #[setting(default = d::SESSION_STARTS_CAPACITY, machine = none,
              origin = "reasoning: a session of an agent of a day, a job every two minutes",
              sources = "project, user", writer = author,
              takes_effect = reload(resource("start_record"), reason = "the ring is made at the first start of the source, or at the reservation of a source that gives its envelopes back, and follows the setting at the next start, what it held lost and counted"))]
    pub starts_capacity: u32,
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

    /// The longest a track waits, in a replay at its recorded steps, for the line of its next
    /// step; past it, the track goes on and the line comes late. 0: it never waits.
    #[reflect(range(b::SCRIPT_HOLD_MAX_MS_LEAST..=b::SCRIPT_HOLD_MAX_MS_MOST), unit = "ms")]
    #[setting(default = d::SCRIPT_HOLD_MAX_MS, machine = none,
              origin = "reasoning: as frame.command.hold_stall_ms, the time a track waits for what may not come before it goes on; a replay whose job is that late gives its lines late, and says how many",
              sources = "project, session", writer = author)]
    pub hold_max_ms: u32,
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

    /// The slices of one undo or redo: one that still goes on after them never ends, and fails.
    #[reflect(range(b::HISTORY_MAX_SLICES_LEAST..=b::HISTORY_MAX_SLICES_MOST), unit = "count(slices)")]
    #[setting(default = d::HISTORY_MAX_SLICES, machine = none,
              origin = "reasoning: half an hour of steps at sixty per second, far past an undo that ends",
              sources = "project, user, session", writer = author)]
    pub max_slices: u32,

    /// The bytes of the history of a document.
    #[reflect(range(b::HISTORY_MAX_BYTES_LEAST..=b::HISTORY_MAX_BYTES_MOST), unit = "bytes")]
    #[setting(default = d::HISTORY_MAX_BYTES, machine = none,
              origin = "to_measure: bench/scene-document",
              sources = "project, user, session", writer = author)]
    pub max_bytes: u64,

    /// The bytes of every history together: a share of the allowed memory. A value past the
    /// allowed memory is taken as written, neither brought back nor refused: the histories are
    /// trimmed only past it.
    #[reflect(range(b::HISTORY_MAX_TOTAL_BYTES_LEAST..=MEMORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(history_total_bytes,
                                reads = [MEMORY_ALLOWED_BYTES, HistorySettings::TOTAL_MEMORY_PERMILLE_NAME]),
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
    #[setting(default = PersistSync::Full, machine = none,
              origin = "measure: bench/resultats/P1/prep-scene-formats.json (Q-SC6: 16 files of 1 MiB in 77.2 ms)",
              sources = "project, platform, session", writer = author)]
    pub sync: PersistSync,

    /// The folder of the kept copies.
    #[reflect(length(EMPTY_TEXT_BYTES..=PATH_BYTES_MOST))]
    #[setting(default = derived(backup_dir, reads = [USER_DATA_DIR]),
              origin = "fact: os.user_data_dir: a folder of data, never a cache",
              sources = "user", writer = author, admin)]
    pub backup_dir: String,

    /// The files made aside before one is held, against a race between two writers.
    #[reflect(range(b::PERSIST_LOCK_ATTEMPTS_LEAST..=b::PERSIST_LOCK_ATTEMPTS_MOST), unit = "count(attempts)")]
    #[setting(default = d::PERSIST_LOCK_ATTEMPTS, machine = none,
              origin = "reasoning: the tries of a setting aside against a race between two writers",
              sources = "project, session", writer = author)]
    pub lock_attempts: u32,
}

/// Every set of `CommandCoreSettings`; under the option `federation`, those of the federation of
/// the providers outside the host, last.
pub const COMMAND_SETS: &[&SettingSetDecl] = &[
    CommandSettings::DECL,
    CommandSearchSettings::DECL,
    CommandPlaySettings::DECL,
    CommandEnvelopeSettings::DECL,
    CommandLocalSettings::DECL,
    JobSettings::DECL,
    EventSettings::DECL,
    SessionSettings::DECL,
    ScriptSettings::DECL,
    GestureSettings::DECL,
    ConfirmationSettings::DECL,
    HistorySettings::DECL,
    PersistSettings::DECL,
    #[cfg(feature = "federation")]
    CommandProviderSettings::DECL,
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
    /// `command.local.*`.
    pub local: CommandLocalSettings,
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
    /// `command.provider.*`.
    #[cfg(feature = "federation")]
    pub provider: CommandProviderSettings,
}

/// A path setting as `t3dd_command` takes it: none when empty.
fn path_of(text: &str) -> Option<PathBuf> {
    (!text.is_empty()).then(|| PathBuf::from(text))
}

/// The weights of the fields of the search `given` holds, as `t3dd_command` takes them: each
/// field in its place, its default where none is given.
fn weights_of(given: &SettingList<f64>) -> [f64; FIELDS] {
    let mut weights = d::SEARCH_FIELD_WEIGHTS;
    for (weight, given) in weights.iter_mut().zip(given.iter()) {
        *weight = given;
    }
    weights
}

impl CommandCoreSettings {
    /// `command.provider.read_bytes_max`: its default without the option `federation`, which
    /// declares it.
    fn provider_read_bytes_max(&self) -> u64 {
        #[cfg(feature = "federation")]
        {
            self.provider.read_bytes_max
        }
        #[cfg(not(feature = "federation"))]
        d::PROVIDER_READ_BYTES_MAX
    }

    /// `command.provider.commands_max`: its default without the option `federation`, which
    /// declares it.
    fn provider_commands_max(&self) -> u32 {
        #[cfg(feature = "federation")]
        {
            self.provider.commands_max
        }
        #[cfg(not(feature = "federation"))]
        d::PROVIDER_COMMANDS_MAX
    }

    /// The plain values `t3dd_command` takes.
    pub fn values(&self) -> CommandSettingsValues {
        let search = &self.search;
        let weights = weights_of(&search.field_weights);
        CommandSettingsValues {
            max_waiting_calls: self.command.max_waiting_calls,
            inbound_capacity: self.command.inbound_capacity,
            outbound_capacity: self.command.outbound_capacity,
            suggestions: self.command.suggestions,
            batch_max_steps: self.command.batch_max_steps,
            list_limit: self.command.list_limit,
            list_limit_max: self.command.list_limit_max,
            request_keys_kept: self.command.request_keys_kept,
            request_keys_bytes: self.command.request_keys_bytes,
            stop_wait_max_ms: self.command.stop_wait_max_ms,
            job_wait_max_ms: self.job.wait_max_ms,
            job_finished_kept: self.job.finished_kept,
            job_max_running: self.job.max_running,
            job_checkpoint_kept: self.job.checkpoint_kept,
            event_ring_capacity: self.event.ring_capacity,
            event_max_subscriptions: self.event.max_subscriptions,
            event_max_source_subscriptions: self.event.max_source_subscriptions,
            event_read_limit: self.event.read_limit,
            event_read_limit_max: self.event.read_limit_max,
            event_read_wait_max_ms: self.event.read_wait_max_ms,
            event_sort_interval_us: self.event.sort_interval_us,
            local_envelope_reserve: self.local.envelope_reserve,
            local_sources_max: self.local.sources_max,
            local_answers_capacity: self.local.answers_capacity,
            provider_read_bytes_max: self.provider_read_bytes_max(),
            provider_commands_max: self.provider_commands_max(),
            value_max_bytes: self.command.value_max_bytes,
            confirmation_ttl_ms: self.confirmation.ttl_ms,
            confirmation_max_pending: self.confirmation.max_pending,
            gesture_max_duration_ms: self.gesture.max_duration_ms,
            gesture_max_open: self.gesture.max_open,
            history_max_steps: self.history.max_steps,
            history_max_slices: self.history.max_slices,
            history_max_bytes: self.history.max_bytes,
            history_max_total_bytes: self.history.max_total_bytes,
            session_calls_capacity: self.session.calls_capacity,
            session_calls_file: path_of(&self.session.calls_file),
            session_args_log_bytes: self.session.args_log_bytes,
            session_starts_capacity: self.session.starts_capacity,
            persist_backups_kept: self.persist.backups_kept,
            persist_sync: self.persist.sync,
            persist_lock_attempts: self.persist.lock_attempts,
            persist_backup_dir: path_of(&self.persist.backup_dir),
            job_checkpoint_dir: path_of(&self.job.checkpoint_dir),
            script_stop_on_error: self.script.stop_on_error,
            script_hold_max_ms: self.script.hold_max_ms,
            search: SearchSettings {
                synonyms: parse_synonyms(&search.synonyms).unwrap_or_default(),
                stemming: search.stemming,
                stop_words: search.stop_words.iter().collect(),
                field_weights: weights,
                bm25_k1: search.bm25_k1,
                bm25_b: search.bm25_b,
                short_word_letters: search.short_word_letters,
            },
        }
    }
}

// The names `t3dd_command` gives the settings declared here that it names (its refusals of a
// value out of range) or that crates below the facade read (`job.max_running`), each beside the
// name of its declaration.
t3dd_base::named_below! {
    CommandSettings::BATCH_MAX_STEPS_NAME => n::COMMAND_BATCH_MAX_STEPS,
    CommandSettings::INBOUND_CAPACITY_NAME => n::COMMAND_INBOUND_CAPACITY,
    CommandSettings::LIST_LIMIT_NAME => n::COMMAND_LIST_LIMIT,
    CommandSettings::LIST_LIMIT_MAX_NAME => n::COMMAND_LIST_LIMIT_MAX,
    CommandLocalSettings::ANSWERS_CAPACITY_NAME => n::COMMAND_LOCAL_ANSWERS_CAPACITY,
    CommandLocalSettings::ENVELOPE_RESERVE_NAME => n::COMMAND_LOCAL_ENVELOPE_RESERVE,
    CommandLocalSettings::SOURCES_MAX_NAME => n::COMMAND_LOCAL_SOURCES_MAX,
    CommandSettings::MAX_WAITING_CALLS_NAME => n::COMMAND_MAX_WAITING_CALLS,
    CommandSettings::OUTBOUND_CAPACITY_NAME => n::COMMAND_OUTBOUND_CAPACITY,
    CommandPlaySettings::MAX_PER_TICK_NAME => n::COMMAND_PLAY_MAX_PER_TICK,
    CommandPlaySettings::MAX_PLAYERS_NAME => n::COMMAND_PLAY_MAX_PLAYERS,
    CommandPlaySettings::PENDING_CAPACITY_NAME => n::COMMAND_PLAY_PENDING_CAPACITY,
    CommandPlaySettings::SEQ_SOURCES_PER_PLAYER_NAME => n::COMMAND_PLAY_SEQ_SOURCES_PER_PLAYER,
    CommandPlaySettings::HELD_PER_PLAYER_NAME => n::COMMAND_PLAY_HELD_PER_PLAYER,
    CommandSettings::REQUEST_KEYS_BYTES_NAME => n::COMMAND_REQUEST_KEYS_BYTES,
    CommandSettings::REQUEST_KEYS_KEPT_NAME => n::COMMAND_REQUEST_KEYS_KEPT,
    CommandSearchSettings::BM25_B_NAME => n::COMMAND_SEARCH_BM25_B,
    CommandSearchSettings::BM25_K1_NAME => n::COMMAND_SEARCH_BM25_K1,
    CommandSearchSettings::FIELD_WEIGHTS_NAME => n::COMMAND_SEARCH_FIELD_WEIGHTS,
    CommandSearchSettings::SHORT_WORD_LETTERS_NAME => n::COMMAND_SEARCH_SHORT_WORD_LETTERS,
    CommandSearchSettings::STOP_WORDS_NAME => n::COMMAND_SEARCH_STOP_WORDS,
    CommandSearchSettings::SYNONYMS_NAME => n::COMMAND_SEARCH_SYNONYMS,
    CommandSettings::STOP_WAIT_MAX_MS_NAME => n::COMMAND_STOP_WAIT_MAX_MS,
    CommandSettings::SUGGESTIONS_NAME => n::COMMAND_SUGGESTIONS,
    CommandSettings::VALUE_MAX_BYTES_NAME => n::COMMAND_VALUE_MAX_BYTES,
    ConfirmationSettings::MAX_PENDING_NAME => n::CONFIRMATION_MAX_PENDING,
    ConfirmationSettings::TTL_MS_NAME => n::CONFIRMATION_TTL_MS,
    EventSettings::MAX_SOURCE_SUBSCRIPTIONS_NAME => n::EVENT_MAX_SOURCE_SUBSCRIPTIONS,
    EventSettings::MAX_SUBSCRIPTIONS_NAME => n::EVENT_MAX_SUBSCRIPTIONS,
    EventSettings::READ_LIMIT_NAME => n::EVENT_READ_LIMIT,
    EventSettings::READ_LIMIT_MAX_NAME => n::EVENT_READ_LIMIT_MAX,
    EventSettings::READ_WAIT_MAX_MS_NAME => n::EVENT_READ_WAIT_MAX_MS,
    EventSettings::RING_CAPACITY_NAME => n::EVENT_RING_CAPACITY,
    EventSettings::SORT_INTERVAL_US_NAME => n::EVENT_SORT_INTERVAL_US,
    GestureSettings::MAX_DURATION_MS_NAME => n::GESTURE_MAX_DURATION_MS,
    GestureSettings::MAX_OPEN_NAME => n::GESTURE_MAX_OPEN,
    HistorySettings::MAX_BYTES_NAME => n::HISTORY_MAX_BYTES,
    HistorySettings::MAX_STEPS_NAME => n::HISTORY_MAX_STEPS,
    HistorySettings::MAX_SLICES_NAME => n::HISTORY_MAX_SLICES,
    HistorySettings::MAX_TOTAL_BYTES_NAME => n::HISTORY_MAX_TOTAL_BYTES,
    JobSettings::CHECKPOINT_DIR_NAME => n::JOB_CHECKPOINT_DIR,
    JobSettings::CHECKPOINT_KEPT_NAME => n::JOB_CHECKPOINT_KEPT,
    JobSettings::FINISHED_KEPT_NAME => n::JOB_FINISHED_KEPT,
    JobSettings::MAX_RUNNING_NAME => n::JOB_MAX_RUNNING,
    JobSettings::WAIT_MAX_MS_NAME => n::JOB_WAIT_MAX_MS,
    PersistSettings::BACKUP_DIR_NAME => n::PERSIST_BACKUP_DIR,
    PersistSettings::BACKUPS_KEPT_NAME => n::PERSIST_BACKUPS_KEPT,
    PersistSettings::LOCK_ATTEMPTS_NAME => n::PERSIST_LOCK_ATTEMPTS,
    ScriptSettings::HOLD_MAX_MS_NAME => n::SCRIPT_HOLD_MAX_MS,
    SessionSettings::ARGS_LOG_BYTES_NAME => n::SESSION_ARGS_LOG_BYTES,
    SessionSettings::CALLS_CAPACITY_NAME => n::SESSION_CALLS_CAPACITY,
    SessionSettings::CALLS_FILE_NAME => n::SESSION_CALLS_FILE,
    SessionSettings::STARTS_CAPACITY_NAME => n::SESSION_STARTS_CAPACITY,
}

// The settings of the providers, declared under the option `federation` only.
#[cfg(feature = "federation")]
t3dd_base::named_below! {
    CommandProviderSettings::COMMANDS_MAX_NAME => n::COMMAND_PROVIDER_COMMANDS_MAX,
    CommandProviderSettings::READ_BYTES_MAX_NAME => n::COMMAND_PROVIDER_READ_BYTES_MAX,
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
        sets.event.max_source_subscriptions = defaults.event_max_source_subscriptions;
        assert_eq!(sets.values(), defaults);
    }

    #[test]
    fn combinations_are_judged() {
        let mut command = CommandSettings::default();
        command.list_limit = command.list_limit_max + 1;
        assert!(command_valid(&command).is_err());
        let mut event = EventSettings::default();
        event.read_limit = event.read_limit_max + 1;
        assert!(event_valid(&event).is_err());
        event = EventSettings::default();
        event.max_source_subscriptions = event.max_subscriptions + 1;
        assert!(event_valid(&event).is_err());
        event.max_source_subscriptions = event.max_subscriptions;
        assert!(event_valid(&event).is_ok());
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

    /// The folders whose files the engine reads back and believes (the copies `backup.restore`
    /// gives back, the lots `persist.pending.resume` ends, the points `job.resume` takes).
    #[test]
    fn the_folders_the_engine_trusts_are_marked_admin() {
        t3dd_settings::test_support::all_marked_admin(&[
            PersistSettings::BACKUP_DIR.decl(),
            JobSettings::CHECKPOINT_DIR.decl(),
        ]);
    }

    /// The files the engine writes at a path a setting gives, which the gate never sees.
    #[test]
    fn the_files_the_engine_writes_by_a_setting_are_marked_admin() {
        t3dd_settings::test_support::all_marked_admin(&[
            crate::settings::foundation::JournalSettings::FILE.decl(),
            SessionSettings::CALLS_FILE.decl(),
        ]);
    }
}

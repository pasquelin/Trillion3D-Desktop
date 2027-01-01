//! The arguments and the results of the commands `setting.*` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9):
//! reflected types, read from the surfaces and written back by the reflection, the same for the
//! terminal, MCP and UTCP.
//!
//! A value of a setting travels as text (`answer.rs`): written as on the command line, read back
//! as the player's file writes it. Every text of a result says where it comes from: `trusted`
//! for what the code of the engine wrote (a name declared, a source, a kind), `untrusted` for
//! what a person or a file wrote (a value, a path, an entry of a file, a message about a file):
//! an agent never takes the second for an instruction.

pub(crate) use crate::commands::declared::PAGE_SIZE_MAX;
use crate::decl::Source;
use crate::registry::types::Note;

// The bounds of the arguments below are limits of the protocol, written once each: what a call
// may carry, not settings of behaviour (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 15).
// `length` counts characters, as the `maxLength` of the schema counts them.

/// Fixed (format): the characters of a name of profile or of platform at most: those of a
/// `NameKey`, whose characters are ASCII, one byte each.
pub(crate) const NAME_CHARS: u32 = t3dd_base::exact_u32_of_usize(t3dd_base::NAME_KEY_MAX_BYTES);

/// Fixed (format): the characters of a name of setting at most, its address included
/// (`calls.steps@world`), or of a name of the catalogue that selects some (a prefix, a module,
/// a group, a cursor), a limit of the protocol of the commands: a name of the catalogue is a
/// few tens of characters; a longer text names nothing.
pub(crate) const SETTING_NAME_CHARS: u32 = 256;

/// What opens the name of a source of the registry that is a platform: `platform:<name>`.
pub(crate) const PLATFORM_SOURCE: &str = "platform:";

/// The characters of a source of the registry at most: a word, or `platform:<name>`.
pub(crate) const SOURCE_CHARS: u32 =
    t3dd_base::exact_u32_of_usize(PLATFORM_SOURCE.len()) + NAME_CHARS;

/// Fixed (format): the characters of a name of fact at most (`cpu.allowed_units`), a limit of
/// the protocol of the commands: a fact is named by the engine, in a few tens of characters.
pub(crate) const FACT_NAME_CHARS: u32 = 128;

/// Fixed (format): the characters of the text of a search at most, a limit of the protocol of
/// the commands: a few words, never a document.
pub(crate) const SEARCH_CHARS: u32 = 1024;

/// Fixed (standard): the bytes of a path, `root:path`, at most, on every system the engine
/// aims at: the longest limit of a path among them (4 096 bytes, that of Linux), as the
/// default of `setting.max_text_bytes` (§9). Checked in bytes when the path is read
/// (`edit::path_fits`): a character takes up to four.
pub(crate) const PATH_BYTES: usize = 4096;

/// The same bound in characters, as `length` and the schema count them: never stricter than
/// the bytes, a character being one byte at least.
pub(crate) const PATH_CHARS: u32 = t3dd_base::exact_u32_of_usize(PATH_BYTES);

/// The greatest number of a world: that of its identity (`TrackId`, on 16 bits).
pub(crate) const TRACK_MAX: u32 = u16::MAX as u32;

/// The arguments of a command that reads or changes some settings: by name, by prefix, or all.
#[t3dd_command::command_args]
#[reflect(name = "setting.names_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NamesArgs {
    /// The settings, by name, each with its address when it has one (`name@world`).
    pub names: Vec<String>,
    /// Every setting whose name starts with this text; a final full stop keeps to one domain.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub prefix: Option<String>,
    /// Every setting.
    pub all: bool,
}

/// The arguments of a command that names one setting.
#[t3dd_command::command_args]
#[reflect(name = "setting.name_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NameArgs {
    /// The setting, with its address when it has one (`name@world`).
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub name: String,
}

/// The arguments of `setting.list`.
#[t3dd_command::command_args]
#[reflect(name = "setting.list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListArgs {
    /// Only the settings whose name starts with this text; a final full stop keeps to one
    /// domain.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub prefix: Option<String>,
    /// Only the settings of this module.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub module: Option<String>,
    /// Only the settings of this group of levels.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub group: Option<String>,
    /// Only the settings whose effective value differs from their default.
    pub changed_only: bool,
    /// Only the settings whose value waits for a reload.
    pub pending_only: bool,
    /// Only the settings whose effective value comes from this source: a value of a profile
    /// counts as the source that chooses it.
    pub winning_source: Option<WinningSource>,
    /// The name to start after, from the `next` of a former page.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub cursor: Option<String>,
    /// The rows at most; `setting.list_page_size` when 0.
    #[reflect(range(0..=PAGE_SIZE_MAX))]
    pub limit: u32,
}

/// A source a setting may take its effective value from, as `setting.list {winning_source}`
/// names it: a closed choice, published in the schema.
#[t3dd_command::command_args]
#[reflect(name = "setting.winning_source", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WinningSource {
    /// The default of the declaration.
    #[default]
    Default,
    /// The file for all the projects of the person (shown « Global »).
    AllProjects,
    /// The file of the project.
    Project,
    /// A platform file.
    Platform,
    /// The scene of a world.
    Scene,
    /// The file of the player.
    User,
    /// The session.
    Session,
}

impl WinningSource {
    /// The source of the registry it names.
    pub(crate) const fn source(self) -> Source {
        match self {
            Self::Default => Source::Declared,
            Self::AllProjects => Source::AllProjects,
            Self::Project => Source::Project,
            Self::Platform => Source::Platform,
            Self::Scene => Source::Scene,
            Self::User => Source::User,
            Self::Session => Source::Session,
        }
    }
}

/// One setting of a list.
#[t3dd_command::command_result]
#[reflect(name = "setting.row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingRow {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// What it holds.
    #[reflect(trusted)]
    pub kind: String,
    /// Its effective value, as the player's file writes it.
    #[reflect(untrusted)]
    pub value: String,
    /// The source that gives it.
    #[reflect(untrusted)]
    pub source: String,
    /// Its unit.
    #[reflect(trusted)]
    pub unit: String,
    /// Whether its module is on.
    pub module_on: bool,
    /// Whether a value waits for a reload.
    pub pending: bool,
}

/// A page of settings.
#[t3dd_command::command_result]
#[reflect(name = "setting.list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListResult {
    /// The settings, in the order of their names.
    pub rows: Vec<SettingRow>,
    /// The cursor of the next page; none on the last.
    #[reflect(trusted)]
    pub next: Option<String>,
}

/// The arguments of `setting.search`.
#[t3dd_command::command_args]
#[reflect(name = "setting.search_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchArgs {
    /// What the setting does, in common words.
    #[reflect(length(1..=SEARCH_CHARS))]
    pub query: String,
    /// The hits at most; the page of `setting.search_page_size` frozen with the catalogue when
    /// 0.
    #[reflect(range(0..=PAGE_SIZE_MAX))]
    pub limit: u32,
}

/// One setting found.
#[t3dd_command::command_result]
#[reflect(name = "setting.search_hit", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchHit {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// The first line of its description.
    #[reflect(trusted)]
    pub summary: String,
    /// Its score: higher is closer.
    pub score: f64,
}

/// The settings found, best first.
#[t3dd_command::command_result]
#[reflect(name = "setting.search_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchResult {
    /// The hits.
    pub hits: Vec<SearchHit>,
}

/// The declaration of one setting, and what applies to it on this device.
#[t3dd_command::command_result]
#[reflect(name = "setting.description", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Description {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// What it holds.
    #[reflect(trusted)]
    pub kind: String,
    /// Its schema, JSON Schema 2020-12.
    #[reflect(trusted)]
    pub schema: String,
    /// Its default on this host, or `"auto"` for a rule.
    #[reflect(trusted)]
    pub default: String,
    /// Where the default comes from: why the declaration gives it, or, for a key whose module
    /// gives its default, the path of the constant that gives it.
    #[reflect(trusted)]
    pub default_origin: String,
    /// The facts and settings its rule reads, for a derived default.
    #[reflect(trusted)]
    pub default_reads: Vec<String>,
    /// The least value this device admits, from a platform file or a fact of the machine.
    #[reflect(untrusted)]
    pub limit_min: Option<String>,
    /// The greatest value this device admits, from a platform file or a fact of the machine.
    #[reflect(untrusted)]
    pub limit_max: Option<String>,
    /// Where that least value comes from: `fact <name>`, or `platform <name>, line <line>`.
    #[reflect(untrusted)]
    pub limit_min_from: Option<String>,
    /// Where that greatest value comes from.
    #[reflect(untrusted)]
    pub limit_max_from: Option<String>,
    /// The facts of the machine its declaration limits it by, `max: <fact>` or `min: <fact>`,
    /// said even when the machine does not give them.
    #[reflect(trusted)]
    pub fact_limits: Vec<String>,
    /// Those of these facts this machine does not give as a number: they bound nothing here.
    #[reflect(trusted)]
    pub fact_limits_missing: Vec<String>,
    /// Its unit.
    #[reflect(trusted)]
    pub unit: String,
    /// What it does.
    #[reflect(trusted)]
    pub description: String,
    /// The sources that may give it a value.
    #[reflect(trusted)]
    pub sources: Vec<String>,
    /// Who may change it in a shipped game.
    #[reflect(trusted)]
    pub writer: String,
    /// One value for what: the host, each world, each output, each user profile.
    #[reflect(trusted)]
    pub scope: String,
    /// Whether it is marked `admin`: a command writes it only with the scope `admin`, or once a
    /// person confirms each change at the moment it is asked.
    pub admin: bool,
    /// When a new value takes effect.
    #[reflect(trusted)]
    pub takes_effect: String,
    /// Why it waits, when it waits.
    #[reflect(trusted)]
    pub reason: String,
    /// Its group of render levels.
    #[reflect(trusted)]
    pub group: String,
    /// What a change makes its consumers redo.
    #[reflect(trusted)]
    pub rebuilds: Vec<String>,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// The module that gives this key its default; empty when the declaration gives it.
    #[reflect(trusted)]
    pub default_module: String,
    /// Whether its module is on.
    pub module_on: bool,
    /// The version that brought it.
    #[reflect(trusted)]
    pub since: Option<String>,
    /// Its former names.
    #[reflect(trusted)]
    pub renamed_from: Vec<String>,
}

/// The form of the schema.
#[t3dd_command::command_args]
#[reflect(name = "setting.schema_format", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SchemaFormat {
    /// Names, types, bounds and one line of description.
    #[default]
    Index,
    /// Every description.
    Full,
}

/// The arguments of `setting.get_schema`.
#[t3dd_command::command_args]
#[reflect(name = "setting.schema_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SchemaArgs {
    /// The form.
    pub format: SchemaFormat,
    /// Only the fingerprint: a client that holds the schema checks it is the same.
    pub fingerprint_only: bool,
}

/// The schema of the settings, and its fingerprint.
#[t3dd_command::command_result]
#[reflect(name = "setting.schema_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SchemaResult {
    /// The hash of the full form.
    #[reflect(trusted)]
    pub fingerprint: String,
    /// The schema, JSON Schema 2020-12; empty when only the fingerprint was asked.
    #[reflect(trusted)]
    pub schema: String,
}

/// The arguments of `setting.get`.
#[t3dd_command::command_args]
#[reflect(name = "setting.get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetArgs {
    /// The settings, each with its address when it has one (`name@world`).
    pub names: Vec<String>,
    /// Every setting whose name starts with this text; a final full stop keeps to one domain.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub prefix: Option<String>,
    /// A preview on another device: these facts in place of the machine's, resolved in a job
    /// from the files of the project, its platforms and its profiles, without changing
    /// anything; the common values only.
    pub facts: Vec<FactArg>,
    /// For a prefix: the name to start after, from the `next` of a former page.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub cursor: Option<String>,
    /// For a prefix: the settings at most; `setting.list_page_size` when 0.
    #[reflect(range(0..=PAGE_SIZE_MAX))]
    pub limit: u32,
}

/// The state of one setting, in one world, output or profile, or common.
#[t3dd_command::command_result]
#[reflect(name = "setting.state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingState {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// The world, output or profile (`@<world>`, `@output:<stage>`, `@user:<profile>`); empty
    /// for the common value.
    #[reflect(untrusted)]
    pub target: String,
    /// Its effective value.
    #[reflect(untrusted)]
    pub value: String,
    /// The value that runs, when the effective one waits for a reload.
    #[reflect(untrusted)]
    pub running: Option<String>,
    /// What the effective value waits for.
    #[reflect(trusted)]
    pub waits_for: Option<String>,
    /// What gives the effective value.
    #[reflect(untrusted)]
    pub position: String,
    /// The limit of the device, one text per side it bounds, the least first, each with where
    /// it comes from: `max 1024 (fact <name>)`, `min 8 (platform <name>, line <line>)`.
    #[reflect(untrusted)]
    pub limit: Vec<String>,
    /// Whether the value was brought within that limit.
    pub clamped: bool,
    /// For a derived default: what its rule reads.
    #[reflect(trusted)]
    pub derived_reads: Vec<String>,
    /// Whether its module is on.
    pub module_on: bool,
    /// The other setting of its set whose value acts in place of its own, and that value
    /// (`<name>: <value>`): a floor that lifts it, a ceiling that lowers it.
    #[reflect(untrusted)]
    pub outweighed_by: Option<String>,
    /// The other settings of its set whose value its own acts in place of, each with its value
    /// (`<name>: <value>`).
    #[reflect(untrusted)]
    pub outweighs: Vec<String>,
}

/// The states asked.
#[t3dd_command::command_result]
#[reflect(name = "setting.get_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetResult {
    /// One state per setting, and per world, output or profile for a setting of such a scope.
    pub states: Vec<SettingState>,
    /// For a prefix: the cursor of the next page; none on the last.
    #[reflect(trusted)]
    pub next: Option<String>,
}

/// One position that gives a value.
#[t3dd_command::command_result]
#[reflect(name = "setting.candidate", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CandidateRow {
    /// What gives it.
    #[reflect(untrusted)]
    pub position: String,
    /// The value.
    #[reflect(untrusted)]
    pub value: String,
    /// Where it was posed: a line of a file, a call, an argument.
    #[reflect(trusted)]
    pub origin: String,
    /// Whether a stronger position wins over it.
    pub masked: bool,
}

/// The provenance of a setting in one world, output or profile, or common.
#[t3dd_command::command_result]
#[reflect(name = "setting.provenance_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProvenanceOut {
    /// The state.
    pub state: SettingState,
    /// Every position that has a value, from the strongest.
    pub candidates: Vec<CandidateRow>,
    /// What would give the value if the winning position went.
    pub would_return: Option<CandidateRow>,
}

/// The provenance of a setting (`setting.source.list`).
#[t3dd_command::command_result]
#[reflect(name = "setting.provenance", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProvenanceResult {
    /// One row for the common value, then one per world, output or profile of its scope.
    pub rows: Vec<ProvenanceOut>,
}

/// One value that waits for its target to reload.
#[t3dd_command::command_result]
#[reflect(name = "setting.pending_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingRow {
    /// The setting.
    #[reflect(trusted)]
    pub name: String,
    /// The world, output or profile; empty for the common value.
    #[reflect(untrusted)]
    pub target: String,
    /// What it waits for.
    #[reflect(trusted)]
    pub waits_for: String,
    /// The value that runs.
    #[reflect(untrusted)]
    pub running: String,
    /// The value that waits.
    #[reflect(untrusted)]
    pub waiting: String,
}

/// The values that wait.
#[t3dd_command::command_result]
#[reflect(name = "setting.pending_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingResult {
    /// One row per value that waits.
    pub rows: Vec<PendingRow>,
}

/// The arguments of a write of a value.
#[t3dd_command::command_args]
#[reflect(name = "setting.set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetArgs {
    /// The setting, with its address when it has one (`name@world`, `name@user:<profile>`).
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub name: String,
    /// The value, as on the command line: JSON (`4`, `true`, `"fast"`, `[1, 2]`), a plain text
    /// (`fast`, `24000/1001`), or `auto` for the rule of a derived default.
    pub value: String,
}

/// The state read back after a write.
#[t3dd_command::command_result]
#[reflect(name = "setting.written", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    /// The state of the setting now.
    pub state: SettingState,
    /// The version the change goes out in; none when nothing changed or in a dry run.
    pub version: Option<u64>,
    /// What wins over the value written, when it is masked.
    #[reflect(untrusted)]
    pub masked_by: Option<String>,
    /// The lines of other sources the check of their set refused once the value was written,
    /// each with its file and its place.
    pub refused: Vec<RefusedEntry>,
}

/// What a clear did.
#[t3dd_command::command_result]
#[reflect(name = "setting.cleared", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cleared {
    /// The entries removed.
    pub removed: u32,
    /// The settings named, and the value that shows again.
    pub states: Vec<SettingState>,
    /// The lines the check of their set refused once the entries were removed, each with its
    /// file and its place.
    pub refused: Vec<RefusedEntry>,
}

/// A fact given, by name.
#[t3dd_command::command_args]
#[reflect(name = "setting.fact_value", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactArg {
    /// The fact.
    #[reflect(length(1..=FACT_NAME_CHARS))]
    pub name: String,
    /// Its value, as on the command line: `true`, `8`, `0.5`, `macos`.
    pub value: String,
}

/// The arguments of `setting.fact.simulate`.
#[t3dd_command::command_args]
#[reflect(name = "setting.fact_simulate_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactSimulateArgs {
    /// The facts to give in place of the machine's.
    pub facts: Vec<FactArg>,
    /// Simulated facts given back to the machine in the same call.
    pub clear: Vec<String>,
}

/// The arguments of `setting.fact.clear`.
#[t3dd_command::command_args]
#[reflect(name = "setting.fact_clear_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactClearArgs {
    /// The facts given back to the machine; every simulated fact when empty.
    pub names: Vec<String>,
}

/// What facts given did.
#[t3dd_command::command_result]
#[reflect(name = "setting.facts_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactsResult {
    /// The facts applied now.
    pub applied: u32,
    /// The facts that give means back, held until they settle.
    pub waiting: u32,
    /// The facts the engine does not know.
    #[reflect(untrusted)]
    pub unknown: Vec<String>,
}

/// One fact of the machine.
#[t3dd_command::command_result]
#[reflect(name = "setting.fact_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactRow {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its value, as `--fact name=` and `setting.fact.simulate` read it back: given again, it
    /// gives the same fact.
    #[reflect(untrusted)]
    pub value: String,
    /// Who gives it.
    #[reflect(trusted)]
    pub provider: String,
    /// Whether it changes while the program runs.
    pub changes: bool,
    /// Whether a call simulates it.
    pub simulated: bool,
}

/// The facts of the machine.
#[t3dd_command::command_result]
#[reflect(name = "setting.fact_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactList {
    /// The facts, by name.
    pub facts: Vec<FactRow>,
}

/// A value of a setting, by name.
#[t3dd_command::command_args]
#[reflect(name = "setting.named_value", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NamedValue {
    /// The setting.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub name: String,
    /// Its value, as on the command line.
    pub value: String,
}

/// Where `setting.import` poses the values it is given.
#[t3dd_command::command_args]
#[reflect(name = "setting.import_target", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImportTarget {
    /// The session: lost at the close.
    #[default]
    Session,
    /// The player's file, or that of the user profile a name gives (`name@user:<profile>`).
    User,
}

impl ImportTarget {
    /// The source the values are posed in.
    pub(crate) const fn source(self) -> Source {
        match self {
            Self::Session => Source::Session,
            Self::User => Source::User,
        }
    }
}

/// The arguments of `setting.import`: a file, or values and names.
#[t3dd_command::command_args]
#[reflect(name = "setting.import_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportArgs {
    /// A file of settings, `.json` or `.toml`, as `root:path` (`project:settings/a.toml`).
    #[reflect(length(1..=PATH_CHARS))]
    pub path: Option<String>,
    /// Values, when no file is named.
    pub values: Vec<NamedValue>,
    /// Settings whose own value is removed in the same call, when no file is named.
    pub clear: Vec<String>,
    /// Where the values are posed and removed; a file is always read into the session.
    pub to: ImportTarget,
}

/// One entry refused, with its place.
#[t3dd_command::command_result]
#[reflect(name = "setting.refused_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefusedEntry {
    /// The setting or the entry, as written.
    #[reflect(untrusted)]
    pub name: String,
    /// The code of the refusal.
    #[reflect(trusted)]
    pub code: String,
    /// Why, with the place in the file when there is one.
    #[reflect(untrusted)]
    pub message: String,
}

/// What an import did.
#[t3dd_command::command_result]
#[reflect(name = "setting.import_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportResult {
    /// The values posed.
    pub posed: u32,
    /// The values removed.
    pub cleared: u32,
    /// The entries refused, each with why.
    pub refused: Vec<RefusedEntry>,
}

/// The arguments of `setting.user.create`.
#[t3dd_command::command_args]
#[reflect(name = "setting.user_create_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserCreateArgs {
    /// The profile, a name `[a-z][a-z0-9_]*`.
    #[reflect(length(1..=NAME_CHARS))]
    pub profile: String,
    /// Whether its starting values come from the facts of accessibility of the platform.
    pub from_platform: Option<bool>,
}

/// The arguments of `setting.user.remove` and `setting.user.save`.
#[t3dd_command::command_args]
#[reflect(name = "setting.user_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserArgs {
    /// The profile; the file of the user itself when absent (`setting.user.save`).
    #[reflect(length(1..=NAME_CHARS))]
    pub profile: Option<String>,
}

/// What `setting.user.create` did.
#[t3dd_command::command_result]
#[reflect(name = "setting.user_created", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserCreated {
    /// The profile.
    #[reflect(untrusted)]
    pub profile: String,
    /// Its starting values, from the platform.
    pub values: Vec<SettingState>,
}

/// One user profile.
#[t3dd_command::command_result]
#[reflect(name = "setting.user_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserRow {
    /// The profile.
    #[reflect(untrusted)]
    pub profile: String,
    /// Its file.
    #[reflect(untrusted)]
    pub file: String,
    /// Whether its file waits to be written.
    pub to_write: bool,
}

/// The user profiles alive.
#[t3dd_command::command_result]
#[reflect(name = "setting.user_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserList {
    /// The profiles, by name.
    pub profiles: Vec<UserRow>,
}

/// What a write of a file of the player did.
#[t3dd_command::command_result]
#[reflect(name = "setting.user_saved", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserSaved {
    /// The file.
    #[reflect(untrusted)]
    pub path: String,
    /// Whether it was written now. False for a replayed call, a dry run, a file that already
    /// says what would be written (saved, kept as it is), and a file of a newer engine (never
    /// written over).
    pub written: bool,
}

/// Which file a save writes to.
#[t3dd_command::command_args]
#[reflect(name = "setting.save_target", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaveTarget {
    /// The file of the player.
    #[default]
    User,
    /// `settings/project.toml`.
    Project,
    /// The file of a platform.
    Platform,
    /// The file for all the projects of the person, on this computer (shown « Global »): a host
    /// of development alone (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`).
    AllProjects,
}

impl SaveTarget {
    /// The source the file of this target feeds.
    pub(crate) const fn source(self) -> Source {
        match self {
            Self::User => Source::User,
            Self::Project => Source::Project,
            Self::Platform => Source::Platform,
            Self::AllProjects => Source::AllProjects,
        }
    }
}

/// The arguments of `setting.save`.
#[t3dd_command::command_args]
#[reflect(name = "setting.save_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveArgs {
    /// The settings of the session to save.
    pub names: Vec<String>,
    /// Every setting of the session whose name starts with this text; a final full stop keeps
    /// to one domain.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub prefix: Option<String>,
    /// Every setting of the session.
    pub all: bool,
    /// The file.
    pub to: SaveTarget,
    /// The platform, for `to: platform`.
    #[reflect(length(1..=NAME_CHARS))]
    pub platform: Option<String>,
    /// Whether the values stay in the session too.
    pub keep_in_session: bool,
}

/// A value a call took out of the session.
#[t3dd_command::command_result]
#[reflect(name = "setting.session_value", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionValue {
    /// The setting.
    #[reflect(trusted)]
    pub name: String,
    /// The value it had in the session, as on the command line.
    #[reflect(untrusted)]
    pub value: String,
}

/// What a write of a file did.
#[t3dd_command::command_result]
#[reflect(name = "setting.file_written", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileWritten {
    /// The files written, as `root:path`.
    #[reflect(untrusted)]
    pub files: Vec<String>,
    /// The settings whose entry changed.
    pub changed: u32,
    /// The entries of the files refused once read, each with why.
    pub refused: Vec<RefusedEntry>,
    /// The version the change goes out in; none when nothing changed or in a dry run.
    pub version: Option<u64>,
    /// The values the call posed or removed, read back.
    pub states: Vec<SettingState>,
    /// The values `setting.save` took out of the session: `setting.import` with them puts them
    /// back there, once the file is put back.
    pub left_session: Vec<SessionValue>,
}

/// The arguments of `setting.project.set`.
#[t3dd_command::command_args]
#[reflect(name = "setting.project_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectSetArgs {
    /// The setting; a selector to choose a profile.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub name: String,
    /// The value, as on the command line.
    pub value: String,
}

/// The least and the greatest value of a limit of the device.
#[t3dd_command::command_args]
#[reflect(name = "setting.limit_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LimitArg {
    /// The least value, as on the command line.
    pub min: Option<String>,
    /// The greatest value, as on the command line.
    pub max: Option<String>,
}

/// The arguments of `setting.platform.set`.
#[t3dd_command::command_args]
#[reflect(name = "setting.platform_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformSetArgs {
    /// The platform.
    #[reflect(length(1..=NAME_CHARS))]
    pub platform: String,
    /// The setting.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub name: String,
    /// The value, as on the command line; none to set a limit only.
    pub value: Option<String>,
    /// A limit of the device on the setting.
    pub limit: Option<LimitArg>,
}

/// The arguments of `setting.platform.clear`.
#[t3dd_command::command_args]
#[reflect(name = "setting.platform_clear_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformClearArgs {
    /// The platform.
    #[reflect(length(1..=NAME_CHARS))]
    pub platform: String,
    /// The settings whose value is removed.
    pub names: Vec<String>,
    /// The settings whose limit is removed.
    pub limits: Vec<String>,
    /// Every value and every limit.
    pub all: bool,
}

/// A condition of a platform file on a fact.
#[t3dd_command::command_args]
#[reflect(name = "setting.condition_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConditionArg {
    /// The fact.
    #[reflect(length(1..=FACT_NAME_CHARS))]
    pub fact: String,
    /// The value it equals, as on the command line; or bounds.
    pub equals: Option<String>,
    /// The least value of a number.
    pub min: Option<f64>,
    /// The greatest value of a number.
    pub max: Option<f64>,
}

/// Where a platform goes in the order of the project.
#[t3dd_command::command_args]
#[reflect(name = "setting.platform_position", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformPosition {
    /// First: every later platform wins over it.
    pub first: bool,
    /// Before this platform.
    #[reflect(length(1..=NAME_CHARS))]
    pub before: Option<String>,
    /// After this platform; last when nothing is said.
    #[reflect(length(1..=NAME_CHARS))]
    pub after: Option<String>,
}

/// The arguments of `setting.platform.create`.
#[t3dd_command::command_args]
#[reflect(name = "setting.platform_create_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformCreateArgs {
    /// The platform, a name `[a-z][a-z0-9_]*`.
    #[reflect(length(1..=NAME_CHARS))]
    pub platform: String,
    /// Its conditions on the facts, written in its `[match]`.
    pub conditions: Vec<ConditionArg>,
    /// Where it goes in the order.
    pub position: PlatformPosition,
}

/// The arguments of `setting.platform.remove`.
#[t3dd_command::command_args]
#[reflect(name = "setting.platform_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformArgs {
    /// The platform.
    #[reflect(length(1..=NAME_CHARS))]
    pub platform: String,
}

/// The arguments of `setting.platform.match.set`.
#[t3dd_command::command_args]
#[reflect(name = "setting.match_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatchSetArgs {
    /// The platform.
    #[reflect(length(1..=NAME_CHARS))]
    pub platform: String,
    /// Its conditions on the facts.
    pub conditions: Vec<ConditionArg>,
}

/// The arguments of `setting.platform.match.clear`.
#[t3dd_command::command_args]
#[reflect(name = "setting.match_clear_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatchClearArgs {
    /// The platform.
    #[reflect(length(1..=NAME_CHARS))]
    pub platform: String,
    /// The facts whose condition is removed.
    pub facts: Vec<String>,
    /// Every condition.
    pub all: bool,
}

/// The arguments of `setting.platform.order.set`.
#[t3dd_command::command_args]
#[reflect(name = "setting.order_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OrderArgs {
    /// Every platform of the project, in order: the later wins.
    pub order: Vec<String>,
}

/// The arguments of `setting.profile.create` and `setting.profile.set`.
#[t3dd_command::command_args]
#[reflect(name = "setting.profile_write_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileWriteArgs {
    /// The selector that chooses it.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub selector: String,
    /// The profile.
    #[reflect(length(1..=NAME_CHARS))]
    pub profile: String,
    /// The file, as `root:path`; `settings/profiles/<selector>.toml` of the project when absent.
    #[reflect(length(1..=PATH_CHARS))]
    pub file: Option<String>,
    /// Its parent; `""` removes it.
    #[reflect(length(0..=NAME_CHARS))]
    pub extends: Option<String>,
    /// The free profiles it comes after, the whole list.
    pub after: Option<Vec<String>>,
    /// Its values.
    pub values: Vec<NamedValue>,
}

/// The arguments of `setting.profile.clear`.
#[t3dd_command::command_args]
#[reflect(name = "setting.profile_clear_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileClearArgs {
    /// The selector.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub selector: String,
    /// The profile.
    #[reflect(length(1..=NAME_CHARS))]
    pub profile: String,
    /// The settings whose value is removed.
    pub names: Vec<String>,
    /// Every value.
    pub all: bool,
}

/// The arguments of `setting.profile.remove` and `setting.profile.describe`.
#[t3dd_command::command_args]
#[reflect(name = "setting.profile_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileArgs {
    /// The selector.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub selector: String,
    /// The profile.
    #[reflect(length(1..=NAME_CHARS))]
    pub profile: String,
}

/// The arguments of `setting.profile.list`.
#[t3dd_command::command_args]
#[reflect(name = "setting.profile_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileListArgs {
    /// Only the profiles of this selector.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub selector: Option<String>,
}

/// The arguments of `setting.profile.diff`.
#[t3dd_command::command_args]
#[reflect(name = "setting.profile_diff_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileDiffArgs {
    /// The selector.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub selector: String,
    /// One profile.
    #[reflect(length(1..=NAME_CHARS))]
    pub a: String,
    /// The other.
    #[reflect(length(1..=NAME_CHARS))]
    pub b: String,
}

/// One value of a profile.
#[t3dd_command::command_result]
#[reflect(name = "setting.profile_value", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileValue {
    /// The setting.
    #[reflect(trusted)]
    pub name: String,
    /// Its value.
    #[reflect(untrusted)]
    pub value: String,
    /// Where it is written: a path of a file, which a person chose.
    #[reflect(untrusted)]
    pub origin: String,
}

/// One profile.
#[t3dd_command::command_result]
#[reflect(name = "setting.profile_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileRow {
    /// Its selector.
    #[reflect(trusted)]
    pub selector: String,
    /// Its name.
    #[reflect(untrusted)]
    pub profile: String,
    /// Its file.
    #[reflect(untrusted)]
    pub file: String,
    /// Its parent.
    #[reflect(untrusted)]
    pub extends: Option<String>,
    /// The free profiles it comes after.
    #[reflect(untrusted)]
    pub after: Vec<String>,
    /// The line of its table.
    pub line: u32,
    /// Its values, its parents resolved; empty in a list.
    pub values: Vec<ProfileValue>,
}

/// Profiles.
#[t3dd_command::command_result]
#[reflect(name = "setting.profile_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileList {
    /// The profiles, by selector and name.
    pub profiles: Vec<ProfileRow>,
}

/// One setting whose value differs between two sides.
#[t3dd_command::command_result]
#[reflect(name = "setting.difference", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Difference {
    /// The setting, or the entry as written.
    #[reflect(untrusted)]
    pub name: String,
    /// Its value on the first side; none when it has none there.
    #[reflect(untrusted)]
    pub a: Option<String>,
    /// Its value on the second side.
    #[reflect(untrusted)]
    pub b: Option<String>,
}

/// The settings whose value differs.
#[t3dd_command::command_result]
#[reflect(name = "setting.diff_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiffResult {
    /// The differences, by name.
    pub differences: Vec<Difference>,
    /// The entries of a file compared that its reading refused: they are in no side.
    pub refused: Vec<RefusedEntry>,
}

/// One finding of a check: an error or a warning, with its place.
#[t3dd_command::command_result]
#[reflect(name = "setting.finding", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finding {
    /// The code.
    #[reflect(trusted)]
    pub code: String,
    /// The file, as `root:path`; empty when it is not about one file.
    #[reflect(untrusted)]
    pub file: String,
    /// The line, from 1; 0 when it has none.
    pub line: u32,
    /// The column, from 1; 0 when it has none.
    pub column: u32,
    /// What, for a person.
    #[reflect(untrusted)]
    pub message: String,
}

impl Finding {
    /// A note of the registry, which speaks of no file nor line.
    pub(crate) fn of_note(note: &Note) -> Self {
        Self {
            code: note.code.to_string(),
            file: String::new(),
            line: 0,
            column: 0,
            message: String::from(&*note.message),
        }
    }
}

/// What a check found.
#[t3dd_command::command_result]
#[reflect(name = "setting.check_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckResult {
    /// The findings, in order.
    pub findings: Vec<Finding>,
}

/// One selector.
#[t3dd_command::command_result]
#[reflect(name = "setting.selector_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectorRow {
    /// The selector.
    #[reflect(trusted)]
    pub name: String,
    /// What it chooses: a group of levels, or a free profile.
    #[reflect(trusted)]
    pub chooses: String,
    /// Its profiles.
    #[reflect(untrusted)]
    pub profiles: Vec<String>,
    /// The profile chosen in common, or `true`/`false` for a free one.
    #[reflect(untrusted)]
    pub chosen: String,
    /// The source of the choice.
    #[reflect(untrusted)]
    pub source: String,
    /// The worlds, outputs or profiles that choose another profile.
    #[reflect(untrusted)]
    pub departing: Vec<String>,
    /// For a selector inside a group, of a group or of a free profile: the value the profile
    /// the level of that group chooses in common gives it; empty when it belongs to no group
    /// or that profile leaves it. Only a group selector departs from it
    /// (`SelectorList::departing_groups`).
    #[reflect(untrusted)]
    pub level_chooses: String,
}

/// The selectors.
#[t3dd_command::command_result]
#[reflect(name = "setting.selector_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectorList {
    /// The selectors, by name.
    pub selectors: Vec<SelectorRow>,
    /// The group selectors that depart from their level: the profile they choose in common
    /// is not the one the level of their group chooses (`level_chooses`), by name.
    #[reflect(trusted)]
    pub departing_groups: Vec<String>,
}

/// One platform file.
#[t3dd_command::command_result]
#[reflect(name = "setting.platform_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformRow {
    /// The platform.
    #[reflect(untrusted)]
    pub platform: String,
    /// Its file.
    #[reflect(untrusted)]
    pub file: String,
    /// Its rank in the order of the project; none when the project does not list it.
    pub rank: Option<u32>,
    /// Whether its conditions hold on this machine.
    pub applies: bool,
    /// Why it applies or not: each condition and the fact.
    #[reflect(untrusted)]
    pub reasons: Vec<String>,
    /// Its limits of the device.
    #[reflect(untrusted)]
    pub limits: Vec<String>,
}

/// The platform files.
#[t3dd_command::command_result]
#[reflect(name = "setting.platform_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformList {
    /// The platforms, in the order of the project, those not listed after.
    pub platforms: Vec<PlatformRow>,
}

/// One file the registry read.
#[t3dd_command::command_result]
#[reflect(name = "setting.file_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileRow {
    /// The source it feeds.
    #[reflect(trusted)]
    pub source: String,
    /// Its path, as `root:path`.
    #[reflect(untrusted)]
    pub path: String,
    /// Its format.
    #[reflect(trusted)]
    pub format: String,
    /// The hash of its content as read.
    #[reflect(trusted)]
    pub fingerprint: String,
    /// The entries it holds.
    pub entries: u32,
    /// Whether it was read, could not be read at all, or is not written yet.
    pub state: FileState,
    /// The faults of its reading the registry keeps, each with its line and its column: those of
    /// the file for all the projects, whose faults never stop a start; empty for the other files,
    /// whose faults the start and `setting.file.check {path}` say.
    #[reflect(untrusted)]
    pub errors: Vec<String>,
}

/// The state of a file of `setting.file.list`: a closed choice, published in the schema.
#[t3dd_command::command_result]
#[reflect(name = "setting.file_state", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileState {
    /// Read: its values are the registry's.
    #[default]
    Read,
    /// Could not be read as settings at all (too big, not text, of a newer engine, refused by
    /// the storage): it gives no value, its errors say why. The file for all the projects only.
    Unreadable,
    /// Not written yet: the file for all the projects of a host of development, listed at the
    /// place its first write makes it.
    Absent,
}

/// The files read.
#[t3dd_command::command_result]
#[reflect(name = "setting.file_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileList {
    /// The files.
    pub files: Vec<FileRow>,
}

/// The arguments of `setting.file.check`, `setting.file.migrate` and `setting.file.reload`.
#[t3dd_command::command_args]
#[reflect(name = "setting.path_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathArgs {
    /// The file, as `root:path` (`project:settings/project.toml`).
    #[reflect(length(1..=PATH_CHARS))]
    pub path: Option<String>,
}

/// The arguments of `setting.file.merge`.
#[t3dd_command::command_args]
#[reflect(name = "setting.merge_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeArgs {
    /// The common version, as `root:path`.
    #[reflect(length(1..=PATH_CHARS))]
    pub base: String,
    /// Our version.
    #[reflect(length(1..=PATH_CHARS))]
    pub ours: String,
    /// Their version.
    #[reflect(length(1..=PATH_CHARS))]
    pub theirs: String,
    /// Where the merge is written; nothing is written when absent.
    #[reflect(length(1..=PATH_CHARS))]
    pub out: Option<String>,
}

/// One conflict of a merge.
#[t3dd_command::command_result]
#[reflect(name = "setting.conflict", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConflictRow {
    /// The section.
    #[reflect(untrusted)]
    pub section: String,
    /// The setting.
    #[reflect(untrusted)]
    pub name: String,
    /// The common value.
    #[reflect(untrusted)]
    pub base: Option<String>,
    /// Ours.
    #[reflect(untrusted)]
    pub ours: Option<String>,
    /// Theirs.
    #[reflect(untrusted)]
    pub theirs: Option<String>,
}

/// What a merge found and wrote.
#[t3dd_command::command_result]
#[reflect(name = "setting.merge_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeResult {
    /// The conflicts kept in the file.
    pub conflicts: Vec<ConflictRow>,
    /// The file written.
    #[reflect(untrusted)]
    pub written: Option<String>,
}

/// One entry a migration renamed or dropped.
#[t3dd_command::command_result]
#[reflect(name = "setting.migrated_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MigratedEntry {
    /// The name read.
    #[reflect(untrusted)]
    pub from: String,
    /// The name written; empty for an entry dropped.
    #[reflect(untrusted)]
    pub to: String,
    /// The value of an entry dropped, as written.
    #[reflect(untrusted)]
    pub value: String,
}

/// What a migration did.
#[t3dd_command::command_result]
#[reflect(name = "setting.migrate_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MigrateResult {
    /// The file written.
    #[reflect(untrusted)]
    pub path: String,
    /// The entries renamed.
    pub renamed: Vec<MigratedEntry>,
    /// The entries dropped, each with its value.
    pub dropped: Vec<MigratedEntry>,
    /// The file written and what the registry took of it.
    pub file: FileWritten,
}

/// What `setting.export` gives.
#[t3dd_command::command_args]
#[reflect(name = "setting.export_include", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportInclude {
    /// Every effective value.
    #[default]
    Effective,
    /// Only the values written in a source, the defaults left out.
    Explicit,
}

/// The arguments of `setting.export`.
#[t3dd_command::command_args]
#[reflect(name = "setting.export_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportArgs {
    /// Where the export is written, as `root:path` ending in `.json`; answered when absent.
    #[reflect(length(1..=PATH_CHARS))]
    pub path: Option<String>,
    /// Which values.
    pub include: ExportInclude,
    /// Whether each value says what gives it.
    pub with_provenance: bool,
}

/// One value exported.
#[t3dd_command::command_result]
#[reflect(name = "setting.exported", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exported {
    /// The setting.
    #[reflect(trusted)]
    pub name: String,
    /// Its value.
    #[reflect(untrusted)]
    pub value: String,
    /// What gives it, when asked.
    #[reflect(untrusted)]
    pub position: Option<String>,
}

/// The set of values (REG-10), or where it was written.
#[t3dd_command::command_result]
#[reflect(name = "setting.export_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportResult {
    /// The values, by name; empty when written to a file.
    pub values: Vec<Exported>,
    /// The file written.
    #[reflect(untrusted)]
    pub written: Option<String>,
}

/// One side of a comparison.
#[t3dd_command::command_args]
#[reflect(name = "setting.diff_side", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiffSide {
    /// A source of the registry: `effective`, `default`, `all_projects`, `project`, `user`,
    /// `session`, or `platform:<name>`.
    #[reflect(length(1..=SOURCE_CHARS))]
    pub source: Option<String>,
    /// A file of settings, as `root:path`.
    #[reflect(length(1..=PATH_CHARS))]
    pub file: Option<String>,
    /// An export, as `setting.export` answers it: the values by name.
    pub export: Vec<NamedValue>,
}

/// The arguments of `setting.diff`.
#[t3dd_command::command_args]
#[reflect(name = "setting.diff_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiffArgs {
    /// The first side.
    pub a: DiffSide,
    /// The second side.
    pub b: DiffSide,
}

/// The arguments of `setting.machine.check`.
#[t3dd_command::command_args]
#[reflect(name = "setting.machine_check_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MachineCheckArgs {
    /// The synthetic machines, by name; every one when empty.
    pub machines: Vec<String>,
    /// Only the settings whose name starts with this text; a final full stop keeps to one
    /// domain.
    #[reflect(length(1..=SETTING_NAME_CHARS))]
    pub prefix: Option<String>,
}

/// What one machine would run.
#[t3dd_command::command_result]
#[reflect(name = "setting.machine_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MachineRow {
    /// The machine.
    #[reflect(trusted)]
    pub machine: String,
    /// The platform files that apply on it.
    #[reflect(untrusted)]
    pub platforms: Vec<String>,
    /// The effective values.
    pub values: Vec<Exported>,
    /// The values brought within a limit.
    #[reflect(trusted)]
    pub clamped: Vec<String>,
    /// The errors.
    pub errors: Vec<Finding>,
}

/// What each machine would run.
#[t3dd_command::command_result]
#[reflect(name = "setting.machine_check_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MachineCheck {
    /// One row per machine.
    pub machines: Vec<MachineRow>,
}

/// The arguments of `setting.get_fingerprint`.
#[t3dd_command::command_args]
#[reflect(name = "setting.fingerprint_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FingerprintArgs {
    /// The world, by number; the main one when absent.
    #[reflect(range(0..=TRACK_MAX))]
    pub track: Option<u32>,
}

/// The fingerprint of the `simulation` settings of a world (DEC-136).
#[t3dd_command::command_result]
#[reflect(name = "setting.fingerprint_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FingerprintResult {
    /// The hash of the values by name.
    #[reflect(trusted)]
    pub fingerprint: String,
    /// The settings it covers, by name.
    #[reflect(trusted)]
    pub names: Vec<String>,
}

/// The arguments of `setting.schema.generate`.
#[t3dd_command::command_args]
#[reflect(name = "setting.schema_generate_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SchemaGenerateArgs {
    /// Where, in the project; the path of `setting.schema_path` when absent.
    #[reflect(length(1..=PATH_CHARS))]
    pub path: Option<String>,
}

/// Where the schema was written.
#[t3dd_command::command_result]
#[reflect(name = "setting.schema_written", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SchemaWritten {
    /// The file.
    #[reflect(untrusted)]
    pub path: String,
    /// The hash of the schema.
    #[reflect(trusted)]
    pub fingerprint: String,
}

/// One setting that misses part of its declaration (C-9).
#[t3dd_command::command_result]
#[reflect(name = "setting.coverage_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverageRow {
    /// The setting.
    #[reflect(trusted)]
    pub name: String,
    /// What its declaration lacks.
    #[reflect(trusted)]
    pub lacks: Vec<String>,
}

/// The report of the coverage of the settings (C-9).
#[t3dd_command::command_result]
#[reflect(name = "setting.coverage_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverageResult {
    /// The settings declared.
    pub settings: u32,
    /// The settings incomplete.
    pub incomplete: Vec<CoverageRow>,
    /// The defaults still to measure, with the bench that measures them.
    #[reflect(trusted)]
    pub to_measure: Vec<String>,
    /// The settings whose default does not depend on the machine (`machine = none`) while its
    /// origin is a measure on the machine of measure, with that measure: to read again, the
    /// proof that the value does not depend on the machine to write (DEC-105).
    #[reflect(trusted)]
    pub measured_without_machine: Vec<String>,
    /// The constants the declarations name for a default or a bound, of any kind, `<setting>
    /// (default) <- <path>` or `(bound)`
    /// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 38 (d)): the registry, which reads no code, only lists them; the join of
    /// `dev.settings_coverage.check` to the listing of the code says which of them are not
    /// verified.
    #[reflect(trusted)]
    pub named_constants: Vec<String>,
}

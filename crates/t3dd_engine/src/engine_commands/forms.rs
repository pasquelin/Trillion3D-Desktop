//! The arguments and the results of the commands of the foundation.

/// Fixed (format): the longest name of a channel or of a domain an argument carries.
pub(crate) const DOMAIN_TEXT_MAX_BYTES: u32 = 256;

/// The arguments of `journal.read`.
#[t3dd_command::command_args]
#[reflect(name = "journal.read_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JournalReadArgs {
    /// Read after this number; from the mark of reading when absent.
    pub after: Option<u64>,
    /// The least level kept: `trace`, `debug`, `info`, `warn` or `error`; every level when
    /// absent.
    #[reflect(length(0..=DOMAIN_TEXT_MAX_BYTES))]
    pub level: Option<String>,
    /// The one channel kept.
    #[reflect(length(0..=DOMAIN_TEXT_MAX_BYTES))]
    pub channel: Option<String>,
    /// The records and gaps given at most; when absent, all the history holds after the
    /// number (`journal.history_records` at most).
    pub limit: Option<u32>,
    /// The one subject kept: the raw bits of a handle.
    pub subject: Option<u64>,
    /// The one step kept: the records written at this step.
    pub tick: Option<u64>,
}

/// One record, or one gap, of the history.
#[t3dd_command::command_result]
#[reflect(name = "journal.read_line", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JournalLine {
    /// Its number.
    pub sequence: u64,
    /// Whether it is a gap: records a ring lost.
    pub gap: bool,
    /// The line, formatted.
    pub text: String,
}

/// The result of `journal.read`.
#[t3dd_command::command_result]
#[reflect(name = "journal.read_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JournalReadResult {
    /// The records and gaps, oldest first.
    pub lines: Vec<JournalLine>,
    /// The number to read after next time.
    pub last: u64,
    /// The records overwritten before they were read.
    pub missed: u64,
}

/// One channel of the journal.
#[t3dd_command::command_result]
#[reflect(name = "journal.channel_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JournalChannelEntry {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its level in force.
    #[reflect(trusted)]
    pub level: String,
    /// The module that declares it.
    #[reflect(trusted)]
    pub module: String,
}

/// The result of `journal.channel.list`.
#[t3dd_command::command_result]
#[reflect(name = "journal.channel_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JournalChannelList {
    /// The channels, in the order of the table.
    pub channels: Vec<JournalChannelEntry>,
}

/// The result of `journal.clear`.
#[t3dd_command::command_result]
#[reflect(name = "journal.clear_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JournalClearResult {
    /// The number of the new mark of reading.
    pub mark: u64,
}

/// The arguments of `error.list`.
#[t3dd_command::command_args]
#[reflect(name = "error.list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ErrorListArgs {
    /// Only the codes of this domain.
    #[reflect(length(0..=DOMAIN_TEXT_MAX_BYTES))]
    pub domain: Option<String>,
}

/// One error code.
#[t3dd_command::command_result]
#[reflect(name = "error.code_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ErrorCodeEntry {
    /// The code.
    #[reflect(trusted)]
    pub code: String,
    /// What it says.
    #[reflect(trusted)]
    pub about: String,
    /// The crate of the foundation or the module that declares it.
    #[reflect(trusted)]
    pub owner: String,
}

/// The result of `error.list`.
#[t3dd_command::command_result]
#[reflect(name = "error.list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ErrorListResult {
    /// The codes, sorted by text.
    pub codes: Vec<ErrorCodeEntry>,
    /// The version of the list: it changes when a code is added or removed.
    #[reflect(trusted)]
    pub version: String,
}

/// The result of `name.status`.
#[t3dd_command::command_result]
#[reflect(name = "name.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NameStatusResult {
    /// The names interned.
    pub names: u64,
    /// The bytes of their texts.
    pub text_bytes: u64,
    /// The shards of the table.
    pub shards: u32,
}

/// The arguments of `name.get`: identifiers or texts, one of the two.
#[t3dd_command::command_args]
#[reflect(name = "name.get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NameGetArgs {
    /// The identifiers whose texts are asked.
    pub ids: Vec<u32>,
    /// The texts whose identifiers are asked.
    pub texts: Vec<String>,
}

/// One name `name.get` read.
#[t3dd_command::command_result]
#[reflect(name = "name.get_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NameEntry {
    /// The identifier, when the text is interned.
    pub id: Option<u32>,
    /// The text, when the identifier names one.
    pub text: Option<String>,
    /// Whether the name is interned.
    pub interned: bool,
}

/// The result of `name.get`.
#[t3dd_command::command_result]
#[reflect(name = "name.get_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NameGetResult {
    /// One entry per identifier or text asked, in their order.
    pub names: Vec<NameEntry>,
}

/// The result of `profiling.status`.
#[t3dd_command::command_result]
#[reflect(name = "profiling.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfilingStatusResult {
    /// Whether the instrumentation is compiled.
    pub instrumented: bool,
    /// `off`, `full` or `on_demand`.
    #[reflect(trusted)]
    pub mode: String,
    /// Whether a profiler is connected.
    pub connected: bool,
    /// The first port the profiler is looked for on.
    pub port: u32,
    /// The version of the protocol of the profiler.
    #[reflect(trusted)]
    pub protocol: String,
}

/// A fact of the machine, and how it was known.
#[t3dd_command::command_result]
#[reflect(name = "memory.fact_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryFactEntry {
    /// The fact.
    #[reflect(trusted)]
    pub name: String,
    /// Its value, absent when not known.
    pub value: Option<u64>,
    /// `read`, `fallback` or `given`.
    #[reflect(trusted)]
    pub origin: String,
    /// Why it fell back, for a fact taken by default.
    #[reflect(trusted)]
    pub reason: String,
}

/// The result of `memory.status`.
#[t3dd_command::command_result]
#[reflect(name = "memory.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryStatusResult {
    /// The resident memory of the process, when the system gives it.
    pub resident_bytes: Option<u64>,
    /// The bytes held under every tag.
    pub tagged_bytes: u64,
    /// The resident memory no tag explains.
    pub untagged_bytes: Option<u64>,
    /// The facts of the machine, each with how it was known.
    pub facts: Vec<MemoryFactEntry>,
    /// A cache line larger than the alignment compiled, if so.
    #[reflect(trusted)]
    pub cache_line_warning: String,
    /// The footprint is `unavailable`, for this reason.
    #[reflect(trusted)]
    pub footprint_unavailable: String,
}

/// The result of `memory.info`.
#[t3dd_command::command_result]
#[reflect(name = "memory.info_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryInfoResult {
    /// The name of the global allocator.
    #[reflect(trusted)]
    pub allocator: String,
    /// Its version, when it says it.
    pub version: Option<u32>,
    /// Its statistics, as it writes them.
    #[reflect(trusted)]
    pub stats_json: String,
    /// Why its readings are absent, when they are (`memory.allocator_readings_unavailable`).
    #[reflect(trusted)]
    pub readings_unavailable: String,
}

/// The arguments of `memory.tag.list`.
#[t3dd_command::command_args]
#[reflect(name = "memory.tag_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryTagListArgs {
    /// Only the tags of this module.
    #[reflect(length(0..=DOMAIN_TEXT_MAX_BYTES))]
    pub module: Option<String>,
}

/// One tag of the memory.
#[t3dd_command::command_result]
#[reflect(name = "memory.tag_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryTagEntry {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// The bytes its blocks hold.
    pub reserved_bytes: u64,
    /// The most they ever held at once.
    pub high_water_bytes: u64,
    /// Its blocks.
    pub blocks: u64,
}

/// The result of `memory.tag.list`.
#[t3dd_command::command_result]
#[reflect(name = "memory.tag_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryTagList {
    /// The tags, in the order of their declaration.
    pub tags: Vec<MemoryTagEntry>,
}

/// The result of `memory.pressure.get`.
#[t3dd_command::command_result]
#[reflect(name = "memory.pressure_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryPressureResult {
    /// The level in force: the simulated one, else the one read.
    #[reflect(trusted)]
    pub level: String,
    /// The level read of the system.
    #[reflect(trusted)]
    pub read: String,
    /// The level simulated, when one is.
    #[reflect(trusted)]
    pub simulated: String,
}

/// The result of `engine.info`.
#[t3dd_command::command_result]
#[reflect(name = "engine.info_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineInfoResult {
    /// The version of the engine.
    #[reflect(trusted)]
    pub version: String,
    /// The kind of host.
    #[reflect(trusted)]
    pub host: String,
    /// Its profile of launch.
    #[reflect(trusted)]
    pub profile: String,
    /// What it can do.
    pub capabilities: Vec<String>,
    /// The system and the architecture.
    #[reflect(trusted)]
    pub platform: String,
    /// Whether the build is instrumented.
    pub instrumented: bool,
    /// The global allocator; empty when the one `memory.allocator` chooses has no build on
    /// this target.
    #[reflect(trusted)]
    pub allocator: String,
    /// The modules present, in the order of the start.
    pub modules: Vec<String>,
    /// The seed of the session.
    pub session_seed: u64,
    /// Whether a caller of the host may wait (`host.caller_may_wait`).
    pub caller_may_wait: bool,
    /// The class of the device (`device.class`).
    #[reflect(trusted)]
    pub device_class: String,
    /// The resolution of the clock (`clock.resolution_ns`).
    pub clock_resolution_ns: u64,
    /// The role the program plays (`engine.role`).
    #[reflect(trusted)]
    pub role: String,
    /// What the program is made as: `solo`, `network` or `server`.
    #[reflect(trusted)]
    pub composition: String,
    /// The options of the multiplayer this program is built with, among `rollback`,
    /// `paired-tracks` and `replication`.
    pub multiplayer_options: Vec<String>,
    /// The threads past which a copy of memory saturates (`memory.copy_saturation_threads`);
    /// absent until it is measured.
    pub copy_saturation_threads: Option<u64>,
}

/// The arguments of `engine.stop`.
#[t3dd_command::command_args]
#[reflect(name = "engine.stop_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineStopArgs {
    /// Skips the copy of the changes not saved: their work is lost. Without effect as long as no
    /// module keeps such work.
    pub discard_unsaved: bool,
}

/// The result of `engine.stop`.
#[t3dd_command::command_result]
#[reflect(name = "engine.stop_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineStopResult {
    /// Whether the stop was asked by this call; false when one was asked already.
    pub asked: bool,
}

/// The longest name of a track: a name of the engine, whose length a byte holds.
const TRACK_NAME_MAX_BYTES: u32 = t3dd_base::exact_u32_of_usize(t3dd_base::NAME_KEY_MAX_BYTES);

/// The arguments of `world.track.open`.
#[t3dd_command::command_args]
#[reflect(name = "world.track_open_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackOpenArgs {
    /// The steps per second of the track, within the bounds of `frame.sim.rate_hz`: `60`, or
    /// `24000/1001`. When absent, the rate of the main track.
    pub rate_hz: Option<t3dd_base::Rate>,
    /// The name its settings are resolved under, which no living track holds; a name new to
    /// the process counts among `engine.track_names`. When absent, no name.
    #[reflect(length(1..=TRACK_NAME_MAX_BYTES))]
    pub name: Option<String>,
}

/// The result of `world.track.open`.
#[t3dd_command::command_result]
#[reflect(name = "world.track_open_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackOpenResult {
    /// The number of this birth among the births asked since the start: the event
    /// `world.track.opened` that says it born, or refused, carries it first.
    pub ticket: u64,
}

/// The arguments of `world.track.close`.
#[t3dd_command::command_args]
#[reflect(name = "world.track_close_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackCloseArgs {
    /// The track to remove, as `world.track.opened` and `frame.status` number it.
    pub track: u16,
}

/// The result of `world.track.close`.
#[t3dd_command::command_result]
#[reflect(name = "world.track_close_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackCloseResult {
    /// Whether the removal was asked by this call; false when it was asked already and not
    /// taken yet.
    pub asked: bool,
}

/// The arguments of `frame.pairing.destroy`.
#[t3dd_command::command_args]
#[reflect(name = "frame.pairing_destroy_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairDestroyArgs {
    /// One of the two tracks of the pair, as `frame.pairing.status` numbers them.
    pub pair: u16,
}

/// The result of `frame.pairing.destroy`.
#[t3dd_command::command_result]
#[reflect(name = "frame.pairing_destroy_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairDestroyResult {
    /// The track whose world is removed.
    pub authority: u16,
    /// The track that plays on alone.
    pub mirror: u16,
    /// Whether the removal was asked by this call; false when it was asked already and not taken
    /// yet.
    pub asked: bool,
}

/// The arguments of `frame.pairing.status`.
#[t3dd_command::command_args]
#[reflect(name = "frame.pairing_status_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairStatusArgs {
    /// One of the two tracks of the pair to read. When absent, every pair.
    pub pair: Option<u16>,
    /// Also give the fingerprints the two worlds share, when they are compared.
    pub equal: bool,
}

/// What the two worlds of a pair hold under one name, as `frame.pairing.status` gives it.
#[t3dd_command::command_result]
#[reflect(name = "frame.pairing_print", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairPrintEntry {
    /// The stable name of the type of component, or of the resource of the simulation.
    pub name: String,
    /// The fingerprint in the authority, in hexadecimal; absent when it has none.
    pub authority: Option<String>,
    /// The fingerprint in the mirror, in hexadecimal; absent when it has none.
    pub mirror: Option<String>,
}

/// The two worlds of a pair compared, as `frame.pairing.status` gives them.
#[t3dd_command::command_result]
#[reflect(name = "frame.pairing_compared", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairCompared {
    /// The last step both worlds began: what is compared is the state it starts from.
    pub tick: u64,
    /// The names compared: types of component and resources of the simulation.
    pub names: u32,
    /// What parts the two worlds: nothing when they are equal.
    pub parted: Vec<PairPrintEntry>,
    /// What they share, when `equal` was asked.
    pub equal: Vec<PairPrintEntry>,
}

/// A pair, as `frame.pairing.status` gives it.
#[t3dd_command::command_result]
#[reflect(name = "frame.pairing_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairEntry {
    /// The track that holds the truth.
    pub authority: u16,
    /// Its copy, the track the player plays.
    pub mirror: u16,
    /// The step the authority plays next.
    pub authority_tick: u64,
    /// The step the mirror plays next.
    pub mirror_tick: u64,
    /// The steps the mirror finished and the authority did not.
    pub advance: u64,
    /// The most steps the mirror may lead by.
    pub lead: u32,
    /// The game actions the authority applied from its mirror.
    pub copied: u64,
    /// Those applied past their step.
    pub late: u64,
    /// The actions refused or lost on one side: above 0, the two worlds may have parted.
    pub differing: u64,
    /// The two worlds compared; absent while `frame.pairing.compare` is off.
    pub compared: Option<PairCompared>,
}

/// The result of `frame.pairing.status`.
#[t3dd_command::command_result]
#[reflect(name = "frame.pairing_status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairStatusResult {
    /// The pairs, in the order they were formed.
    pub pairs: Vec<PairEntry>,
}

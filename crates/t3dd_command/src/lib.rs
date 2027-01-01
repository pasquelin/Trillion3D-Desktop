//! Command registry: one declaration feeds the terminal, MCP and UTCP surfaces.
//!
//! Work package P1, lots `commandes-L1` and `commandes-L2`. Design:
//! `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` (§3 to §6, §9).
//!
//! - **Declarations** (`CommandDecl`, `CommandSet`, `TopicDecl`): static, produced by the
//!   macros of `t3dd_command_macros`, which this crate re-exports (`command_set`, `command`,
//!   `plan`, `event_topic`, `command_args`, `command_result`; their keys are documented
//!   there); the class of effect is the variant of the entry and fixes the context the
//!   handler receives. This crate declares its own commands with them.
//! - **The registry** (`RegistryBuilder`, `Registry`): what the modules present put in it,
//!   frozen before the first frame, its catalogue (`t3dd.catalog.v1`), its schemas (JSON
//!   Schema 2020-12 from the reflection), its search (BM25F) and its OpenAPI form built once.
//! - **The gate** (`Registry::call`): never panics, always an envelope (`t3dd.result.v1`),
//!   stable codes; scopes, confirmation, keys of request, the stamp of a game action.
//! - **The boundary** (`apply_surface_writes`, `play_boundary_reads`,
//!   `apply_global_writes`): the work of the nodes of the graph of a step, without lock,
//!   allocation or wait; the commands sent by systems (`run_sent`).
//! - **Jobs, events, the record of calls and scripts, the history of undo, the writes of
//!   files** (`persist`, `StorageBackend`), **the game actions** (`play`).
//!
//! The code the macros write names this crate alone (`__macro_support`, hidden, carries
//! what it needs of the reflection and of the foundation): a crate that declares commands,
//! their arguments and their results depends on `t3dd_command` only. `#[command_args]` and
//! `#[command_result]` pose the derivation of the reflection with
//! `#[reflect(crate = "::t3dd_command::__macro_support")]`, so that its code names this
//! crate too.
//!
//! ```
//! #[t3dd_command::command_set(module = "demo")]
//! pub mod demo {
//!     use t3dd_command::{CommandError, ControlCtx, NoArgs, NoResult, ObserveCtx, Plan};
//!
//!     /// Reset the demo.
//!     #[command(name = "demo.state.clear", effect = control, example(args = "{}"))]
//!     pub fn clear(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
//!         Ok(NoResult::default())
//!     }
//!
//!     /// What `demo.state.clear` would change.
//!     #[plan]
//!     fn clear_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
//!         Ok(Plan::default())
//!     }
//! }
//!
//! assert_eq!(demo::SET.commands[0].name, "demo.state.clear");
//! assert_eq!(demo::ClearCommand::REF.name, "demo.state.clear");
//! ```
//!
//! The settings of this crate are declared by the facade (`CommandCoreSettings`); this
//! crate receives their plain values (`CommandSettingsValues`) and never names
//! `t3dd_settings`.
//!
//! The options `rollback`, `paired-tracks` and `federation` are off by default: without them,
//! their types do not exist. `federation` brings the providers outside the host
//! (`ProviderDecl`, `ProviderTransport`, `Registry::declare_provider`, `FEDERATION_SET`;
//! docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1). This crate makes no thread for them: the
//! transport of a provider waits on its own thread, outside the foundation.
#![cfg_attr(
    not(feature = "rollback"),
    doc = "```compile_fail\nuse t3dd_command::PlayLog;\n```"
)]
#![cfg_attr(
    not(feature = "paired-tracks"),
    doc = "```compile_fail\nuse t3dd_command::PairQueue;\n```"
)]
// The federation is absent without its option (`the_federation_is_absent_without_its_option`).
#![cfg_attr(
    not(feature = "federation"),
    doc = "```compile_fail\nuse t3dd_command::ProviderDecl;\n```"
)]

// The code the macros write names `::t3dd_command`, here as in any crate that declares
// commands: this crate declares its own with them.
extern crate self as t3dd_command;

mod batch;
mod boundary;
mod catalog;
pub mod codes;
mod commands;
mod consent;
mod context;
pub mod copies;
mod decl;
#[cfg(doctest)]
mod derive_refusals;
mod endpoint;
mod envelope;
mod error;
mod events;
#[cfg(feature = "federation")]
mod federation;
mod files_guard;
mod gate;
pub mod grammar;
mod history;
mod ids;
mod image;
mod jobs;
pub mod persist;
mod play;
mod play_sink;
mod put_back;
mod record;
mod registry;
mod schema;
mod scripts;
mod search;
pub mod settings;
mod value;

#[cfg(feature = "paired-tracks")]
mod pair_queue;
#[cfg(feature = "rollback")]
mod play_log;

#[cfg(test)]
mod probe;
#[cfg(test)]
mod tests;
// The aids the tests of other crates share, behind two barriers: the option `test-support`,
// which only a `[dev-dependencies]` asks, and the debug assertions, which no shipped build has.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;

pub use batch::{
    BatchArgs, BatchResult, BatchStep, BatchStepResult, CALL_BY_NAME, CALL_BY_NAME_KEY_FIELD,
    CallByNameArgs, RUN_BATCH, call_by_name_wait_ms,
};
pub use boundary::{
    BoundaryInput, BoundaryReads, BoundaryReport, GlobalCommands, GlobalInput, HeldCall, HeldEnd,
    HeldOutcome, ReadReport, SentCalls, SentCommandSink, TrackCommands, apply_global_writes,
    apply_surface_writes, boundary_read_count, not_sendable, play_boundary_reads, run_sent,
    run_sent_erased, source_ended,
};
pub use catalog::{
    API_LEVEL, CATALOG_FORMAT, COMMANDS_ROUTE, CORE_MODULE_LABEL, Catalog, CatalogBytes,
    CatalogCommand, CatalogDeprecation, CatalogRef, CatalogSchema, DRY_RUN_PARAMETER,
    JSON_MEDIA_TYPE, catalog_to_openapi, take_catalog_commands, take_catalog_hints, texts_present,
};
pub use commands::{
    AccordArgs, AccordEntry, AccordList, ApproveArgs, BACKUP_RESTORE, COMMAND_DESCRIBE,
    COMMAND_LIST, COMMAND_SEARCH, CONFIRMATION_APPROVE, CONFIRMATION_LIST, CONFIRMATION_REJECT,
    CONFIRMATION_SESSION_LIST, CONFIRMATION_SESSION_REMOVE, CORE_SET, ConfirmationEntry,
    ConfirmationList, EVENT_LIST_TOPICS, EVENT_READ, EVENT_SUBSCRIBE, EVENT_UNSUBSCRIBE,
    JOB_CANCEL, JOB_WAIT, JobReport, NoArgs, NoResult, SESSION_INFO, TokenArgs,
};
pub use consent::{
    ClientSession, FORGETS_WORK, OTHER_PLAYERS, may_forget, may_forget_steps, same_secret,
    texts_to_read,
};
pub use context::{
    CallSite, ControlCtx, DestroyCtx, EditCtx, ExternalCtx, JobCtx, LendRefusal, LentReads,
    LentWorlds, ObserveCtx, PersistCtx, PlayCtx, WorldAccess, WorldRead, published, with_resource,
    with_resource_mut,
};
pub use decl::{
    Applied, ApplyFn, AvailableFn, CANNOT_BE_UNDONE, Capabilities, CommandDecl, CommandId,
    CommandRef, CommandSet, ControlFn, Deprecation, DestroyFn, EditFn, Effect, Ending,
    EndingAnswer, EndingDecl, Entry, EventWords, Example, ExternalFn, GateCheckFn, HandlerResult,
    JobFn, JobPriority, JobStep, LENT_TRACKS_MOST, ObserveFn, PLAY_ARGS_MAX_BYTES, PersistFn,
    Phase, Plan, PlanFn, PlayArgs, PlayFn, PlayInput, PlayKind, PrepareFn, Prepared, Resumable,
    Scope, SystemSendable, TopicDecl, TypedCommand, UndoKind, WayBack, WhenModuleOff,
};
pub use endpoint::{CallSource, Grants, KeyTaking, LocalSource, ReserveCounts};
pub use envelope::{
    Envelope, InPlace, JsonMeasure, MAX_WARNINGS_DEFAULT, MAX_WARNINGS_LEAST, MAX_WARNINGS_MOST,
    MAX_WARNINGS_SETTING, RESULT_FORMAT, Status, UndoRef, WARNINGS_MAX, Warnings, WrittenEnvelope,
};
pub use error::{CommandError, RegistrationError};
pub use events::{
    EVENT_PAYLOAD_WORDS, EventPayload, EventRecord, EventSorter, EventsRead, SubscriptionId,
    TOPIC_WAIT_WORDS, TopicCondition, TopicId, TopicWait, TopicWaitWords,
};
#[cfg(feature = "federation")]
pub use federation::{
    FEDERATION_SET, ProviderCall, ProviderCallId, ProviderDecl, ProviderOutcome, ProviderRead,
    ProviderReply, ProviderTransport, WakeThroughRegistry,
};
pub use files_guard::{FilesGuard, write_waits, write_waits_at};
pub use gate::{
    CallArgs, CallRequest, CallTicket, PERSON_COMMANDS, REQUEST_KEY_MAX_BYTES, RecordedStamp,
};
pub use history::{
    BatchMoment, ChangeKey, DocumentAccess, EditExpectations, HistoryBounds, HistoryFailed,
    HistoryOutcome, HistoryStore, NoDocuments, OpenDocuments, RecordedStep, Step, StepSink,
    TileDiff, TileTarget, UndoCall, UndoCtx, UndoEntry, UndoProgress, UndoRequest,
    write_tiles_all_or_none,
};
pub use ids::{
    AppliedAt, Author, AuthorId, AuthorKind, BatchId, CallOrigin, DocumentId, GestureId,
    InvocationId, JobId, Revision, SourceId, StepGroup, StepNumber, StepScope,
};
pub use image::ImageAnswer;
pub use jobs::{
    BackgroundRunner, Checkpoint, JobControl, JobInfo, JobPoll, JobState, JobTask, NearestWait,
    SpawnRefused, Waiting,
};
#[cfg(feature = "paired-tracks")]
pub use pair_queue::{PairConsumer, PairPlace, PairQueue, PairReport, PairSlot};
#[cfg(not(target_family = "wasm"))]
pub use persist::NativeFiles;
pub use persist::{
    FileFacts, FileWrite, MemoryStorage, RemovedFile, RemovedFiles, StorageAnswer, StorageBackend,
    StorageCalls, StorageError, StorageLog, StorageOp, StoragePath, StorageReads, StorageResult,
    StorageRoot, StorageStart, StorageTicket, StorageWake, WrittenFile, WrittenFiles,
};
pub use play::{
    Admission, AudioClockId, BoundaryHook, ChangeRoute, DUPLICATE_WINDOW, DateKind, DateTarget,
    DatedPlayerChange, DepositedChange, LatePolicy, PlayBindings, PlayLimits, PlayStamp,
    PlayValues, PlayerChange, PlayerChangeOutcome, PlayerRow, PlayerTable, SourceLeft, StampTarget,
    StepInputs, TimeBase, TimeBaseIndex, TimeBaseName,
};
#[cfg(feature = "rollback")]
pub use play_log::{PlayLog, ReplayReport, replay_logged_inputs};
pub use play_sink::{
    ActionSources, InputMotion, InputPlanar, InputPress, InputScalar, PlayActionSink, PlayRefusal,
    StepActions,
};
pub use put_back::{PutBackRead, PutBackReader, PutBackRefused};
pub use record::{
    CallRecordEntry, CallsPage, ExportScope, ExportedScript, LineResult, SCRIPT_FORMAT, Script,
    ScriptCall, ScriptCheckpoint, ScriptHeader, ScriptJobEnd, ScriptLine, ScriptRun,
};
pub use registry::{
    HostFacts, ModuleWait, OutboundWaker, Registry, RegistryBuilder, ServiceWaker, ShippedOutput,
    WakerHold, prime_this_thread,
};
pub use schema::{
    SCHEMA_DIALECT, SchemaStyle, UNTRUSTED_MARK, VALUE_KIND_MARK, envelope_schema, nested_schema,
    schema_of, unclassified_text_fields,
};
pub use scripts::{ExportArgs, ExportResult, ScriptReport, ScriptRunArgs, ScriptTiming};
pub use search::{FIELDS, Hit, SHIPPED_SYNONYMS, SearchIndex, SynonymError, parse_synonyms};
pub use settings::{BoundaryBudget, CommandSettingsChanged, CommandSettingsValues, PersistSync};
pub use value::{ArgsText, VALUE_PATH_DETAIL, ValueText, read_value_json, write_value_json};

/// The macros that declare commands, topics and their types: a crate that declares commands
/// names this crate for them (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md, §4 and §3.3).
pub use t3dd_command_macros::{
    command, command_args, command_result, command_set, event_topic, plan,
};

/// What the code the macros write names of the reflection and of the foundation, so that it
/// names this crate alone: not an interface to call by hand.
#[doc(hidden)]
pub mod __macro_support {
    pub use crate::grammar::{
        GESTURE_PHASE_FIELD, NAME_MAX_BYTES, NAME_MAX_SEGMENTS, NAME_MIN_SEGMENTS,
        SUMMARY_MAX_CHARS, has_field, is_gesture_phase, is_verb_segment, takes_path_at_first_level,
    };
    pub use t3dd_base::{ModuleName, is_name_segment, message};
    // Whatever the derivation of the reflection names, through `#[reflect(crate = "…")]`.
    pub use t3dd_reflect::*;
}

//! Command registry: one declaration feeds the terminal, MCP and UTCP surfaces.
//!
//! Work package P1, lot `commandes-L1`. Design: `docs/design/commandes.md` (§3 to §6, §9;
//! amendments 1 to 3, §15).
//!
//! - **Declarations** (`CommandDecl`, `CommandSet`, `TopicDecl`): static, produced by the
//!   macros of `t3dd_command_macros`; the class of effect is the variant of the entry and
//!   fixes the context the handler receives.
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
//! The settings of this crate are declared by the facade (`CommandCoreSettings`); this
//! crate receives their plain values (`CommandSettingsValues`) and never names
//! `t3dd_settings`.
//!
//! The options `rollback` and `paired-tracks` are off by default: without them, their types
//! do not exist.
#![cfg_attr(
    not(feature = "rollback"),
    doc = "```compile_fail\nuse t3dd_command::PlayLog;\n```"
)]
#![cfg_attr(
    not(feature = "paired-tracks"),
    doc = "```compile_fail\nuse t3dd_command::PairQueue;\n```"
)]

mod batch;
mod boundary;
mod catalog;
pub mod codes;
mod commands;
mod context;
mod decl;
mod endpoint;
mod envelope;
mod error;
mod events;
mod gate;
pub mod grammar;
mod history;
mod ids;
mod jobs;
pub mod persist;
mod play;
mod record;
mod reflected;
mod registry;
mod schema;
mod scripts;
mod search;
pub mod settings;

#[cfg(feature = "paired-tracks")]
mod pair_queue;
#[cfg(feature = "rollback")]
mod play_log;

#[cfg(test)]
mod tests;

pub use batch::{
    BatchArgs, BatchResult, BatchStep, BatchStepResult, CALL_BY_NAME, CallByNameArgs, RUN_BATCH,
};
pub use boundary::{
    BoundaryInput, BoundaryReads, BoundaryReport, GlobalInput, ReadReport, SentCommandSink,
    TrackCommands, apply_global_writes, apply_surface_writes, boundary_read_count, not_sendable,
    play_boundary_reads, run_sent, run_sent_erased, source_ended,
};
pub use catalog::{API_LEVEL, CATALOG_FORMAT, Catalog, catalog_to_openapi, texts_present};
pub use commands::{CORE_SET, JobReport, NoArgs, NoResult};
pub use context::{
    CallSite, ControlCtx, DestroyCtx, EditCtx, ExternalCtx, JobCtx, ObserveCtx, PersistCtx,
    PlayCtx, WorldAccess, WorldRead, with_resource, with_resource_mut,
};
pub use decl::{
    Applied, ApplyFn, AvailableFn, Capabilities, CommandDecl, CommandId, CommandRef, CommandSet,
    ControlFn, Deprecation, DestroyFn, EditFn, Effect, Entry, Example, ExternalFn, GateCheckFn,
    HandlerResult, JobFn, JobPriority, JobStep, ObserveFn, PLAY_ARGS_MAX_BYTES, PersistFn, Phase,
    Plan, PlanFn, PlayArgs, PlayFn, PlayInput, PlayKind, Resumable, Scope, SystemSendable,
    TopicDecl, TypedCommand, UndoKind, WhenModuleOff,
};
pub use endpoint::{CallSource, Grants};
pub use envelope::{Envelope, RESULT_FORMAT, Status, UndoRef, WARNINGS_MAX, Warnings};
pub use error::{CommandError, RegistrationError};
pub use events::{
    EVENT_PAYLOAD_WORDS, EventRecord, EventSorter, EventsRead, SubscriptionId, TopicId,
};
pub use gate::{CallArgs, CallRequest, CallTicket, MAIN_TRACK, RecordedStamp};
pub use history::{
    ChangeKey, DocumentAccess, EditExpectations, HistoryBounds, HistoryOutcome, HistoryStore,
    NoDocuments, OpenDocuments, RecordedStep, Step, StepSink, TileDiff, TileTarget, UndoCtx,
    UndoEntry, UndoProgress, UndoRequest, write_tiles_all_or_none,
};
pub use ids::{
    AppliedAt, Author, AuthorId, AuthorKind, BatchId, CallOrigin, DocumentId, GestureId,
    InvocationId, JobId, Revision, SourceId, StepGroup, StepNumber, StepScope,
};
pub use jobs::{
    BackgroundRunner, Checkpoint, JobControl, JobInfo, JobPoll, JobState, JobTask, Waiting,
};
#[cfg(feature = "paired-tracks")]
pub use pair_queue::{PairConsumer, PairQueue, PairSlot};
#[cfg(not(target_family = "wasm"))]
pub use persist::NativeFiles;
pub use persist::{
    FileWrite, MemoryStorage, StorageAnswer, StorageBackend, StorageCalls, StorageError,
    StorageLog, StorageOp, StoragePath, StorageResult, StorageRoot, StorageStart, StorageTicket,
    StorageWake, WrittenFile, WrittenFiles,
};
pub use play::{
    Admission, AudioClockId, DUPLICATE_WINDOW, DateKind, DateTarget, LatePolicy, PlayBindings,
    PlayLimits, PlayStamp, PlayerChange, PlayerRow, PlayerTable, StampTarget, TimeBase,
    TimeBaseIndex, TimeBaseName,
};
#[cfg(feature = "rollback")]
pub use play_log::{PlayLog, ReplayReport, replay_logged_inputs};
pub use record::{
    CallRecordEntry, CallsPage, LineResult, SCRIPT_FORMAT, Script, ScriptCall, ScriptCheckpoint,
    ScriptHeader, ScriptLine, ScriptRun,
};
pub use registry::{HostFacts, OutboundWaker, Registry, RegistryBuilder, ShippedOutput};
pub use schema::{
    SCHEMA_DIALECT, SchemaStyle, envelope_schema, schema_of, unclassified_text_fields,
};
pub use scripts::{ExportArgs, ExportResult, ScriptReport, ScriptRunArgs, ScriptTiming};
pub use search::{SHIPPED_SYNONYMS, SynonymError, parse_synonyms};
pub use settings::{BoundaryBudget, CommandSettingsChanged, CommandSettingsValues, PersistSync};

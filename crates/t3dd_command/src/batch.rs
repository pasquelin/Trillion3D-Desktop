//! The call by name and the batch (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.2, §9.1). `command.call`
//! is the meta-tool of the mode `search`: the gate unwraps it and runs the command it
//! names, every step of the gate included, and answers that command's envelope.
//! `command.run_batch` applies up to `command.batch_max_steps` calls at one boundary, the
//! one of the track of its envelope, in order; a step cites the result of an earlier one by
//! `{"$step": n, "pointer": "/p"}`; an object of the caller that holds the key `$step` itself is
//! written with `$$step`, read back as `$step`. Atomic, it is all or nothing: one undo step per
//! document touched, tied by the identity of the batch, and a failure undoes the steps
//! already applied. Not a language: no loop, no condition, no variable.

use core::sync::atomic::Ordering;
use std::borrow::Cow;

use serde_json::Value;
use t3dd_base::TrackId;
use t3dd_reflect::{Reflect, ValueToSerde, value_as};

use crate::codes;
use crate::context::{CallSite, ControlCtx, DestroyCtx, EditCtx, ObserveCtx, with_resource_mut};
use crate::decl::{Applied, Entry, HandlerResult, Phase, PlayKind, Scope, UndoKind};
use crate::endpoint::{CallSource, Grants};
use crate::envelope::{Envelope, Warnings};
use crate::error::{CommandError, built};
use crate::gate::{CallRequest, CallTicket};
use crate::history::{BatchMoment, HistoryStore, OpenDocuments, StepPlace};
use crate::ids::{BatchId, DocumentId, StepGroup, StepScope};
use crate::registry::Registry;
use crate::settings::{LiveSettings, names};
use crate::value::ArgsText;

/// The name of the call by name, unwrapped by the gate.
pub const CALL_BY_NAME: &str = "command.call";

/// The name of the batch.
pub const RUN_BATCH: &str = "command.run_batch";

/// The key of a reference to the result of an earlier step.
pub(crate) const STEP_KEY: &str = "$step";

/// What a key written before `STEP_KEY` escapes it, once for each: `$$step` is the key `$step`
/// of the arguments, `$$$step` the key `$$step`; the doubled dollar of the formats that read a
/// `$` (https://docs.docker.com/reference/compose-file/interpolation/).
const STEP_ESCAPE: char = '$';

/// The key of the JSON pointer of a reference.
const POINTER_KEY: &str = "pointer";

/// The field of the arguments of `command.call` that carries the key of request
/// ([`CallByNameArgs::request_key`]): what a host that reads it before the gate names.
pub const CALL_BY_NAME_KEY_FIELD: &str = "request_key";

/// The field of the arguments of `command.call` that carries the wait for a job
/// ([`CallByNameArgs::wait_ms`]): what [`call_by_name_wait_ms`] reads before the gate.
pub(crate) const CALL_BY_NAME_WAIT_FIELD: &str = "wait_ms";

/// The wait a call of `name` with the arguments `args` asks through the arguments of
/// `command.call` (its field `wait_ms`): 0 for any other command, or arguments without it. What a
/// host reads before the gate, off every lock, to bound a call again joined under its key of
/// request (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md, §3.9.3): that field alone
/// is read, no tree of values is made and no name is copied. Written once, for every host.
pub fn call_by_name_wait_ms(name: &str, args: &str) -> u32 {
    if name != CALL_BY_NAME {
        return 0;
    }
    serde_json::from_str::<AskedWait>(args)
        .ok()
        .and_then(|asked| asked.0)
        .map_or(0, t3dd_base::saturated_u32_of)
}

/// The field `wait_ms` of the arguments of `command.call`, read alone: every other field is
/// skipped, no tree of values is made, and no name is copied.
struct AskedWait(Option<u64>);

impl<'de> serde::Deserialize<'de> for AskedWait {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(AskedWaitVisitor)
    }
}

/// Reads [`AskedWait`] from the object of the arguments.
struct AskedWaitVisitor;

impl<'de> serde::de::Visitor<'de> for AskedWaitVisitor {
    type Value = AskedWait;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("the arguments of command.call, an object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<AskedWait, A::Error> {
        let mut wait = None;
        while let Some(WaitField(found)) = map.next_key()? {
            if found {
                wait = map.next_value::<Option<u64>>()?;
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
        }
        Ok(AskedWait(wait))
    }
}

/// A name of a field of the arguments of `command.call`: whether it is
/// `CALL_BY_NAME_WAIT_FIELD`, compared where it is read, never copied.
struct WaitField(bool);

impl<'de> serde::Deserialize<'de> for WaitField {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_identifier(WaitFieldVisitor)
    }
}

/// Reads [`WaitField`].
struct WaitFieldVisitor;

impl serde::de::Visitor<'_> for WaitFieldVisitor {
    type Value = WaitField;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("the name of a field")
    }

    fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<WaitField, E> {
        Ok(WaitField(name == CALL_BY_NAME_WAIT_FIELD))
    }
}

/// The arguments of `command.call`.
#[crate::command_args]
#[reflect(name = "command.call_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CallByNameArgs {
    /// The command to call.
    #[reflect(length(1..=crate::commands::NAME_ARG_MAX_BYTES))]
    pub name: String,
    /// Its arguments, a JSON object.
    pub args: ArgsText,
    /// A dry run: the plan, nothing applied.
    pub dry_run: bool,
    /// How long to wait for a job, in milliseconds.
    pub wait_ms: u32,
    /// The key of request: a call sent again with the same key answers the first result. Its
    /// length is counted in bytes, never in characters, up to the bound of its length.
    #[reflect(length(1..=crate::gate::REQUEST_KEY_MAX_BYTES))]
    pub request_key: Option<String>,
}

/// One step of a batch.
#[crate::command_args]
#[reflect(name = "command.batch_step", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatchStep {
    /// The command.
    #[reflect(length(1..=crate::commands::NAME_ARG_MAX_BYTES))]
    pub name: String,
    /// Its arguments, a JSON object; a value `{"$step": n, "pointer": "/p"}` cites
    /// the result of the step `n`, before this one; a key `$step` of the arguments
    /// themselves is written `$$step`.
    pub args: ArgsText,
}

/// The arguments of `command.run_batch`.
#[crate::command_args]
#[reflect(name = "command.batch_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatchArgs {
    /// The steps, in order; at most `command.batch_max_steps`.
    pub steps: Vec<BatchStep>,
    /// All or nothing: a failure undoes the steps already applied.
    pub atomic: bool,
    /// Stop at the first failure (always so when atomic).
    pub stop_on_error: bool,
    /// The steps whose results are given back, by number; every step when empty.
    #[reflect(rename = "return")]
    pub returned: Vec<u32>,
}

/// What one step of a batch did.
#[crate::command_result]
#[reflect(name = "command.batch_step_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatchStepResult {
    /// The number of the step.
    pub step: u32,
    /// Its command.
    #[reflect(trusted)]
    pub name: String,
    /// `done`, `unchanged`, `failed`, or `rolled_back`.
    #[reflect(trusted)]
    pub status: String,
    /// The code of its error, when failed.
    #[reflect(trusted)]
    pub error: String,
    /// What its error says, when failed.
    #[reflect(untrusted)]
    pub message: String,
    /// Its result, JSON.
    #[reflect(untrusted)]
    pub result: String,
    /// How what it took away comes back, JSON, as the envelope of its call alone says it; empty when
    /// it took nothing away.
    #[reflect(untrusted)]
    pub way_back: String,
}

/// What a batch did.
#[crate::command_result]
#[reflect(name = "command.batch_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatchResult {
    /// `done`, `partial` (a step failed, the others kept), or `rolled_back`.
    #[reflect(trusted)]
    pub status: String,
    /// The group of its steps: `history.undo {group}` undoes them together.
    #[reflect(range(0..=crate::commands::COUNTER_MAX))]
    pub group: u64,
    /// The steps applied.
    pub applied: u32,
    /// The steps asked by `return`.
    pub steps: Vec<BatchStepResult>,
}

/// The call that the arguments `args` of `command.call` name, as the gate unwraps it: refused
/// when they are not those of `command.call`, or when it names itself. The one place of these
/// two refusals, for the gate and for the check of a script.
pub(crate) fn named_call(args: &dyn Reflect) -> Result<&CallByNameArgs, CommandError> {
    let inner = value_as::<CallByNameArgs>(args).ok_or_else(|| {
        built(
            codes::INVALID_ARGUMENTS,
            "command.call takes {\"name\", \"args\"}".to_owned(),
        )
    })?;
    if inner.name == CALL_BY_NAME {
        return Err(built(
            codes::INVALID_ARGUMENTS,
            "command.call does not call itself".to_owned(),
        ));
    }
    Ok(inner)
}

impl Registry {
    /// `command.call`: the command it names, through every step of the gate.
    pub(crate) fn call_by_name(
        &self,
        source: &mut CallSource,
        request: &CallRequest<'_>,
    ) -> CallTicket {
        let mut refused = |error: CommandError| {
            let mut envelope = Box::new(Envelope::new(
                source.next_invocation(),
                request.track.unwrap_or(TrackId::MAIN),
                source.origin,
                source.author,
            ));
            // Its command named, a field of its arguments is written by its name.
            envelope.command = self.find(CALL_BY_NAME);
            envelope.fail(error);
            CallTicket::Ready(envelope)
        };
        let read;
        let args = match &request.args {
            crate::gate::CallArgs::Json(text) => {
                let outcome = self
                    .find(CALL_BY_NAME)
                    .and_then(|id| self.decl(id).map(|decl| (id, decl)))
                    .ok_or_else(crate::gate::internal)
                    .and_then(|(id, decl)| self.read_call_args(id, decl, text));
                read = match outcome {
                    Ok(read) => read,
                    Err(error) => return refused(error),
                };
                read.as_ref()
            }
            crate::gate::CallArgs::Value(value) => value.as_ref(),
            crate::gate::CallArgs::Lent(value) => *value,
        };
        let inner = match named_call(args) {
            Ok(inner) => inner,
            Err(error) => return refused(error),
        };
        let mut call = CallRequest::json(&inner.name, inner.args.json())
            .wait(inner.wait_ms.max(request.wait_ms));
        call.at = request.at;
        call.group = request.group;
        if inner.dry_run || request.dry_run {
            call = call.dry_run();
        }
        if let Some(track) = request.track {
            call = call.on(track);
        }
        // One key holds the call, the one its answer carries: a call again by the other alone
        // would find nothing, and apply again.
        if let (Some(inside), Some(outside)) = (inner.request_key.as_deref(), request.request_key)
            && inside != outside
        {
            return refused(two_keys());
        }
        // Counted in bytes, as the gate counts it: refused here, at its field.
        if inner
            .request_key
            .as_deref()
            .is_some_and(|key| !crate::gate::key_in_bounds(key))
        {
            return refused(at_request_key(crate::gate::key_out_of_bounds()));
        }
        let key = inner.request_key.as_deref().or(request.request_key);
        if let Some(key) = key {
            call = call.key(key);
        }
        self.call(source, call)
    }
}

/// `command.call` given a key of request in the call and another in its arguments: refused at
/// the field `request_key` of its arguments.
fn two_keys() -> CommandError {
    at_request_key(CommandError::new(
        codes::INVALID_ARGUMENTS,
        t3dd_base::message!("command.call is given two different keys of request"; hint = "give the key of request once: in the call or in command.call"),
    ))
}

/// `error`, at the field `request_key` of the arguments of `command.call`.
fn at_request_key(error: CommandError) -> CommandError {
    let mut field = t3dd_base::FieldPath::EMPTY;
    let rank = <CallByNameArgs as t3dd_reflect::Reflected>::TYPE_DESC
        .field_rank(CALL_BY_NAME_KEY_FIELD)
        .and_then(|rank| u32::try_from(rank).ok());
    if let Some(rank) = rank {
        // One step from the value as a whole always fits.
        let _pushed = field.push(rank);
    }
    error.at_field(field)
}

/// The check of the scopes of a batch: every step, against the grants of the caller.
pub(crate) fn check_batch(
    registry: &Registry,
    args: &BatchArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let max = LiveSettings::get(&registry.live.batch_max_steps);
    if args.steps.len() > usize::try_from(max).unwrap_or(usize::MAX) {
        return Err(CommandError::new(
            codes::LIMIT_EXCEEDED,
            t3dd_base::message!("a batch holds at most {setting} steps", setting = names::COMMAND_BATCH_MAX_STEPS; hint_command = crate::grammar::cited_below::SETTING_GET),
        ));
    }
    let mut confirm = false;
    for (number, step) in args.steps.iter().enumerate() {
        confirm |= check_step(registry, (number, step), grants, args.atomic)
            .map_err(|error| at_step(number, &error))?;
    }
    let held = t3dd_base::saturated_u32(args.steps.len());
    if let Some(past) = args.returned.iter().find(|number| **number >= held) {
        return Err(built(
            codes::INVALID_ARGUMENTS,
            format!("`return` asks the result of step {past}; the batch holds {held}, from 0"),
        ));
    }
    Ok(confirm)
}

/// Whether a step of a batch is a command of the program, which its track alone plays.
pub(crate) fn holds_a_program_step(
    registry: &Registry,
    args: &dyn Reflect,
) -> Result<bool, CommandError> {
    let args = value_as::<BatchArgs>(args).ok_or_else(crate::gate::internal)?;
    Ok(args
        .steps
        .iter()
        .any(|step| registry.is_of_program(registry.find(&step.name))))
}

/// Whether a step of a batch forgets work not saved, or may ([`crate::consent::may_forget`]).
pub(crate) fn forgets_work(registry: &Registry, args: &dyn Reflect) -> Result<bool, CommandError> {
    let args = value_as::<BatchArgs>(args).ok_or_else(crate::gate::internal)?;
    let forgets = |step: &BatchStep| {
        let decl = registry.find(&step.name).and_then(|id| registry.decl(id))?;
        decl.args.field_rank(crate::consent::FORGETS_WORK)?;
        let held = serde_json::from_str::<Value>(step.args.json()).ok()?;
        held.get(crate::consent::FORGETS_WORK)
            .map(crate::consent::may_forget)
    };
    Ok(args.steps.iter().any(|step| forgets(step) == Some(true)))
}

/// Whether a step of a batch always loses the work of a person, as its declaration says.
pub(crate) fn loses_work(registry: &Registry, args: &dyn Reflect) -> Result<bool, CommandError> {
    let args = value_as::<BatchArgs>(args).ok_or_else(crate::gate::internal)?;
    Ok(args.steps.iter().any(|step| {
        registry
            .find(&step.name)
            .and_then(|id| registry.decl(id))
            .is_some_and(crate::decl::CommandDecl::loses_work)
    }))
}

/// The check that each step of a batch is available now on `track`, the one it applies on.
pub(crate) fn check_steps_available(
    registry: &Registry,
    args: &dyn Reflect,
    track: TrackId,
) -> Result<(), CommandError> {
    let args = value_as::<BatchArgs>(args).ok_or_else(crate::gate::internal)?;
    for (number, step) in args.steps.iter().enumerate() {
        if let Some(decl) = registry.find(&step.name).and_then(|id| registry.decl(id)) {
            registry
                .check_available(decl, track, crate::ids::InvocationId::NONE)
                .map_err(|error| at_step(number, &error))?;
        }
    }
    Ok(())
}

/// The check of the step `number`: a command a batch may hold, granted to the caller, its
/// references to steps before it, its arguments read when it has none.
fn check_step(
    registry: &Registry,
    (number, step): (usize, &BatchStep),
    grants: Grants,
    atomic: bool,
) -> Result<bool, CommandError> {
    let Some(id) = registry.find(&step.name) else {
        // A command a provider outside the host inscribed is a job, whatever its class: never a
        // step (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
        #[cfg(feature = "federation")]
        if registry.find_federated_call(&step.name).is_some() {
            return Err(not_a_step(&step.name));
        }
        return Err(registry.unknown(&step.name));
    };
    let decl = registry
        .decl(id)
        .ok_or_else(|| registry.unknown(&step.name))?;
    // A change of players passes alone, at the boundary, where its hook routes it: in a
    // batch it would escape the hook, and a group of worlds would part. Said first,
    // atomic or not.
    if Some(id) == registry.player_add || Some(id) == registry.player_remove {
        return Err(built(
            codes::INVALID_ARGUMENTS,
            format!(
                "{} cannot be a step of a batch: a change of players passes alone, at the boundary",
                decl.name
            ),
        ));
    }
    // Atomic, a batch holds only what it undoes: reads, and edits that record their step (an undo
    // or a redo does not). A command leaving the machine is never a step: `run_step` does not play
    // it.
    let allowed = match decl.entry {
        Entry::Observe(_) => true,
        Entry::Edit(_) => !atomic || decl.undo == UndoKind::Step,
        Entry::Control(_) | Entry::Destroy(_) => !atomic,
        Entry::External(_) | Entry::Persist(_) | Entry::Background { .. } | Entry::Play(_) => false,
    };
    // Atomic, a batch with a long edit fails whatever: refused here, before any step applies.
    if atomic && decl.is_long_edit() {
        return Err(too_long_in_batch(decl.name, decl.name));
    }
    // A confirmation and `command.call` are refused by their phase, `immediate`, which
    // `commands.rs` checks at compile time.
    if !allowed
        || decl.scope != Scope::Track
        || decl.phase != Phase::FrameBoundary
        || decl.play == PlayKind::Input
        || decl.name == RUN_BATCH
    {
        return Err(not_a_step(decl.name));
    }
    let mut confirm = registry.admit(id, decl, grants, true)?;
    let mut cites = false;
    let text = cited_args(step, &mut |cited, _pointer| {
        cites = true;
        if cited >= number {
            return Err(dangling(CITED_TOO_LATE));
        }
        Ok(Value::Null)
    })?;
    // The check the command declares holds in a batch as in a call of its own: a step never plays
    // without a person what its command asks her. Its arguments known only as the batch runs, a
    // person agrees whatever they are, and `run_step` checks them once read.
    if cites {
        confirm |= decl.gate_check.is_some() && !grants.approve();
    } else {
        let args = registry.read_registered_args(decl, &text)?;
        if let Some(check) = decl.gate_check {
            confirm |= check(registry, args.as_ref(), grants)?;
        }
    }
    Ok(confirm)
}

/// The refusal of the command `name` as a step of a batch.
fn not_a_step(name: &str) -> CommandError {
    built(
        codes::INVALID_ARGUMENTS,
        format!(
            "{name} cannot be a step of a batch: a batch applies at one boundary, undoes what it applied when atomic, and holds no job, write of files, external call, game action, confirmation, global command or command played at once on the caller's thread"
        ),
    )
}

/// The refusal, before any effect, of a step of a batch that takes several boundaries, while a
/// batch ends at one: `what` is the step, `alone` the command to call alone, out of the batch.
pub(crate) fn too_long_in_batch(what: &str, alone: &str) -> CommandError {
    // Built, not a template: a name of a command runs past the room of the values of a template.
    built(
        codes::INVALID_ARGUMENTS,
        format!(
            "{what} takes several steps of the engine and a batch ends at one: nothing was changed; call {alone} alone, out of the batch"
        ),
    )
}

/// An error of a step, said with its number.
fn at_step(number: usize, error: &CommandError) -> CommandError {
    // The field at fault and the advice to retry stay.
    let mut said = built(error.code(), format!("step {number}: {}", error.0));
    said.0.field = error.0.field;
    said.0.retryable = error.0.retryable;
    said
}

/// `command.run_batch`, at the boundary of its track.
pub(crate) fn run_batch(
    args: &BatchArgs,
    out: &mut BatchResult,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    let registry = ctx.site.registry;
    let batch = BatchId(registry.counters.groups.fetch_add(1, Ordering::Relaxed) + 1);
    let scope = StepScope {
        group: StepGroup::Batch(batch),
        ..ctx.scope
    };
    let mut results: Vec<Option<Value>> = Vec::with_capacity(args.steps.len());
    let mut report = BatchResult {
        status: "done".to_owned(),
        group: batch.0,
        ..BatchResult::default()
    };
    let place = if args.atomic {
        StepPlace::AtomicBatch
    } else {
        StepPlace::Batch
    };
    if let Some(store) = ctx.steps.store() {
        store.open_batch(args.atomic.then_some(scope.group));
    }
    if args.atomic {
        tell_documents(ctx, BatchMoment::Opens);
    }
    for (rank, step) in args.steps.iter().enumerate() {
        let number = t3dd_base::saturated_u32(rank);
        let wanted = args.returned.is_empty() || args.returned.contains(&number);
        let ran = run_step(ctx, &scope, step, &results, place).and_then(|done| {
            // Past the bound of bytes, the batch fails at this step, which its rollback undoes too.
            ctx.steps
                .store()
                .map_or(Ok(()), |store| store.batch_fits())?;
            Ok(done)
        });
        match ran {
            Ok((applied, value, way_back)) => {
                report.applied += 1;
                if wanted {
                    report.steps.push(BatchStepResult {
                        step: number,
                        name: step.name.clone(),
                        status: match applied {
                            Applied::Done => "done",
                            Applied::Unchanged => "unchanged",
                            Applied::Pending | Applied::ReadLater(_) => "pending",
                        }
                        .to_owned(),
                        result: value.to_string(),
                        way_back,
                        ..BatchStepResult::default()
                    });
                }
                results.push(Some(value));
            }
            Err(error) => {
                if args.atomic {
                    let error = at_step(rank, &error);
                    let EditCtx { world, steps, .. } = ctx;
                    let put_back =
                        with_resource_mut::<OpenDocuments, _>(&mut **world, |documents| {
                            steps.rollback_scope(&scope, documents)
                        })
                        .flatten();
                    return Err(match put_back {
                        Ok(()) => error,
                        Err(stopped) => crate::history::not_put_back(&error, stopped),
                    });
                }
                report.status = "partial".to_owned();
                report.steps.push(BatchStepResult {
                    step: number,
                    name: step.name.clone(),
                    status: "failed".to_owned(),
                    error: error.code().as_str().to_owned(),
                    message: crate::envelope::message_text(&error),
                    ..BatchStepResult::default()
                });
                results.push(None);
                if args.stop_on_error {
                    break;
                }
            }
        }
    }
    if let Some(store) = ctx.steps.store() {
        for trimmed in store.close_batch() {
            registry.history_trimmed(ctx.site.track, ctx.site.tick, scope.invocation, &trimmed);
        }
    }
    if args.atomic {
        tell_documents(ctx, BatchMoment::Ends);
    }
    *out = report;
    Ok(Applied::Done)
}

/// Tells the documents open on the track of `ctx` where its batch all or nothing is.
fn tell_documents(ctx: &mut EditCtx<'_>, moment: BatchMoment) {
    // A track without documents has none to tell.
    let _told = with_resource_mut::<OpenDocuments, _>(&mut *ctx.world, |documents| {
        documents.follow_batch(moment);
    });
}

/// Runs one step of a batch on the world of the batch, under the scope of the batch; `place` says
/// whether the batch is all or nothing.
fn run_step(
    ctx: &mut EditCtx<'_>,
    scope: &StepScope,
    step: &BatchStep,
    results: &[Option<Value>],
    place: StepPlace,
) -> Result<(Applied, Value, String), CommandError> {
    let registry = ctx.site.registry;
    let id = registry
        .find(&step.name)
        .ok_or_else(|| registry.unknown(&step.name))?;
    let decl = registry
        .decl(id)
        .ok_or_else(|| registry.unknown(&step.name))?;
    if decl.is_long_edit() {
        return Err(too_long_in_batch(decl.name, decl.name));
    }
    let text = cited_args(step, &mut |cited, pointer| {
        results
            .get(cited)
            .and_then(Option::as_ref)
            .ok_or_else(|| dangling(CITED_TOO_LATE))?
            .pointer(pointer)
            .cloned()
            .ok_or_else(|| dangling("the pointer names nothing in the result cited"))
    })?;
    if let Cow::Owned(text) = &text
        && let Some(store) = ctx.steps.store().filter(|store| store.has_cuts())
    {
        // A document named by the result of a step before, when the batch can wait no more.
        let mut named = Vec::new();
        documents_named(text, store, &mut named);
        if named.iter().any(|document| store.is_held(*document)) {
            return Err(crate::history::sliced());
        }
    }
    let args = registry.read_registered_args(decl, &text)?;
    // Refused with the arguments a step before gave it, as in a call of its own; whether a person
    // agrees was asked at the gate.
    if let (Cow::Owned(_), Some(check)) = (&text, decl.gate_check) {
        check(registry, args.as_ref(), ctx.site.grants)?;
    }
    let mut result = (decl
        .result
        .default_value
        .ok_or_else(crate::gate::internal)?)();
    let mut warnings = Warnings::default();
    // No deadline: a step of a batch ends at the boundary of the batch. An edit that says it may
    // take several boundaries is refused above, before any effect; one that says no runs to its
    // end, never stopped halfway then refused: it reads no deadline, and its `again` runs it again
    // here, in at most `history.max_slices` runs.
    let site = CallSite::plain(
        registry,
        ctx.site.track,
        ctx.site.tick,
        &mut warnings,
        ctx.site.invocation,
        ctx.site.grants,
    );
    let applied = match decl.entry {
        Entry::Observe(handler) => handler(
            args.as_ref(),
            result.as_mut(),
            &mut ObserveCtx {
                // A read answers in a batch what it answers alone, the histories included.
                site: CallSite {
                    steps: Some(&mut *ctx.steps),
                    ..site
                },
                world: Some(&*ctx.world),
            },
        ),
        Entry::Control(handler) => handler(
            args.as_ref(),
            result.as_mut(),
            &mut ControlCtx {
                site,
                world: Some(&mut *ctx.world),
            },
        ),
        Entry::Destroy(handler) => handler(
            args.as_ref(),
            result.as_mut(),
            &mut DestroyCtx {
                site,
                world: Some(&mut *ctx.world),
            },
        ),
        Entry::Edit(handler) => {
            let mut edit = EditCtx {
                site,
                world: &mut *ctx.world,
                steps: &mut *ctx.steps,
                ids: &mut *ctx.ids,
                // The step is the batch's: its label is the outer command's.
                scope: *scope,
                gesture: None,
                undo: None,
                again: false,
            };
            run_to_its_end(
                handler,
                args.as_ref(),
                result.as_mut(),
                &mut edit,
                decl.name,
                place,
            )
        }
        _ => Err(crate::gate::internal()),
    }?;
    for code in warnings.codes() {
        ctx.site.warn(*code);
    }
    let mut value = serde_json::to_value(ValueToSerde(result.as_ref())).unwrap_or(Value::Null);
    // A place of the result is the JSON it holds, as a client reads it and `$step` cites it.
    if let Some(places) = registry.result_places(id) {
        places.as_objects(&mut value);
    }
    // A step of undo it recorded is the one of the batch, which `history.undo` takes back whole.
    let at = crate::catalog::WayBackAt::Applied {
        stepped: matches!(decl.entry, Entry::Edit(_)),
    };
    let way_back =
        match crate::catalog::way_back_answered(Some(decl), warnings.way_back.as_deref(), at) {
            Value::Null => String::new(),
            said => said.to_string(),
        };
    Ok((applied, value, way_back))
}

/// Runs the edit `handler` of the command `name` as a step of a batch, to its end: an edit said
/// to end at one boundary that asks to run again all the same (`EditCtx::again`) is run again
/// here, as its boundary would, on the same arguments and result. Its declaration is false: a
/// debug build says it once the edit is over. An edit still asking after `history.max_slices` runs
/// fails its step, its text said at `place`.
fn run_to_its_end(
    handler: crate::decl::EditFn,
    args: &dyn Reflect,
    result: &mut dyn Reflect,
    edit: &mut EditCtx<'_>,
    name: &str,
    place: StepPlace,
) -> HandlerResult {
    let registry = edit.site.registry;
    let (outcome, runs) = run_while_asked(
        || {
            let run = handler(args, result, edit);
            (run, core::mem::take(&mut edit.again))
        },
        || registry.history_bounds().max_slices,
        place,
    );
    debug_assert!(
        runs == 0,
        "{name} says takes_several_boundaries = false, yet asked to run again {runs} times in a step of a batch"
    );
    outcome
}

/// Runs `run` again as long as it succeeds and asks it (its second answer), counted as the slices
/// of an undo: once it asked `most()` times, it fails (`history::never_ends`, said at `place`).
/// Gives its last outcome and how many times it asked. `most` is read only when it asks.
pub(crate) fn run_while_asked(
    mut run: impl FnMut() -> (HandlerResult, bool),
    most: impl Fn() -> u32,
    place: StepPlace,
) -> (HandlerResult, u32) {
    let mut runs: u32 = 0;
    loop {
        let (outcome, again) = run();
        if outcome.is_err() || !again {
            return (outcome, runs);
        }
        runs = runs.saturating_add(1);
        let most = most();
        if runs >= most {
            return (Err(crate::history::never_ends(most, place)), runs);
        }
    }
}

/// Adds to `out` the documents the steps of a batch name, and those of the groups they name; a
/// document cited from the result of a step before is known only when its step runs.
pub(crate) fn documents_of_steps(
    args: &BatchArgs,
    store: &HistoryStore,
    out: &mut Vec<DocumentId>,
) {
    for step in &args.steps {
        documents_named(step.args.json(), store, out);
    }
}

/// Adds to `out` the document the text of arguments `args` names, and those of the group it names.
fn documents_named(args: &str, store: &HistoryStore, out: &mut Vec<DocumentId>) {
    let Ok(args) = serde_json::from_str::<Value>(args) else {
        return;
    };
    let document = args
        .get("document")
        .and_then(Value::as_str)
        .and_then(|text| DocumentId::parse(text).ok());
    out.extend(document);
    if let Some(group) = args.get("group").and_then(Value::as_u64) {
        store.documents_of_group(group, out);
    }
}

/// The refusal of a reference to a step that gave no result before this one.
const CITED_TOO_LATE: &str = "the step cited did not run before, or failed";

/// What a reference gives, from the number of the step it cites and its JSON pointer.
type Cited<'a> = &'a mut dyn FnMut(usize, &str) -> Result<Value, CommandError>;

/// The text of the arguments of `step`, each reference replaced by what `cited` gives for it and
/// each key that escapes `$step` read back: the text itself when it holds neither.
fn cited_args<'s>(step: &'s BatchStep, cited: Cited<'_>) -> Result<Cow<'s, str>, CommandError> {
    if !step.args.json().contains(STEP_KEY) {
        return Ok(Cow::Borrowed(step.args.json()));
    }
    let mut value: Value = serde_json::from_str(step.args.json())
        .map_err(|error| built(codes::INVALID_ARGUMENTS, error.to_string()))?;
    cite(&mut value, cited)?;
    Ok(Cow::Owned(value.to_string()))
}

/// Replaces every reference `{"$step": n, "pointer": "/p"}` of `value` by what `cited` gives,
/// never read again for a reference, and reads back every key that escapes `$step`. An object
/// that holds `$step` and is no such reference is refused: a value of the caller escapes that key.
fn cite(value: &mut Value, cited: Cited<'_>) -> Result<(), CommandError> {
    match value {
        Value::Object(map) if map.contains_key(STEP_KEY) => {
            let step = map
                .get(STEP_KEY)
                .and_then(Value::as_u64)
                .and_then(|step| usize::try_from(step).ok());
            let pointer = map.get(POINTER_KEY).map_or(Some(""), Value::as_str);
            let others = map.len() - 1 - usize::from(map.contains_key(POINTER_KEY));
            let (Some(step), Some(pointer), 0) = (step, pointer, others) else {
                return Err(dangling(
                    "a reference is `{\"$step\": number, \"pointer\": text}` alone; a key `$step` of the arguments themselves is written `$$step`",
                ));
            };
            *value = cited(step, pointer)?;
            Ok(())
        }
        Value::Object(map) => {
            if map.keys().any(|key| escaped_step(key).is_some()) {
                *map = core::mem::take(map)
                    .into_iter()
                    .map(|(key, inner)| {
                        let read = escaped_step(&key).map(str::to_owned);
                        (read.unwrap_or(key), inner)
                    })
                    .collect();
            }
            map.values_mut().try_for_each(|inner| cite(inner, cited))
        }
        Value::Array(items) => items.iter_mut().try_for_each(|inner| cite(inner, cited)),
        _ => Ok(()),
    }
}

/// The key `key` stands for when it escapes `$step`: itself less one `$`; `None` for any other.
fn escaped_step(key: &str) -> Option<&str> {
    let read = key.strip_prefix(STEP_ESCAPE)?;
    (read.trim_start_matches(STEP_ESCAPE) == STEP_KEY.trim_start_matches(STEP_ESCAPE)
        && read.starts_with(STEP_ESCAPE))
    .then_some(read)
}

/// A reference that names nothing.
fn dangling(what: &str) -> CommandError {
    built(codes::REF_DANGLING, what.to_owned())
}

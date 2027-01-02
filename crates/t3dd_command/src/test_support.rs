//! What the tests of this crate and of the crates that lend a world to commands share, and nothing
//! the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4): the two forms of a world of the
//! tests, each written once; the host of the tests, one service lot and the gate of the commands
//! of a module (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §4), the source of a person at a
//! terminal and of one at the interface, a call answered at once and one that waits (`call_now`,
//! `queued`), an answer read as JSON, the form of a type and its comparison with the form kept
//! of it (`form_of`, `written_as_kept`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §4), a value written as JSON and read back
//! (`read_back`), a registry of the tests, the topics a test hears with their sorter and what it
//! hears of them (`Heard`), the result an answer carries and the runner
//! that holds the background jobs for the test to step (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §4), each written
//! once;
//! and the three modules the tests of the surfaces declare with the macros (`surface_modules`,
//! docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §4), written once.

use core::any::{Any, TypeId};
use core::num::NonZeroU32;
use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{
    EngineError, HostKind, HostProfile, IdSource, KnownModule, SessionSeed, TickIndex, TrackId,
};
use t3dd_reflect::Reflect;

use crate::context::{WorldAccess, WorldRead};
use crate::settings::bounds;
use crate::{
    BackgroundRunner, BoundaryBudget, BoundaryHook, BoundaryInput, BoundaryReads, CallRequest,
    CallSource, CallTicket, Capabilities, CommandError, CommandId, CommandSet,
    CommandSettingsValues, Envelope, EventPayload, EventSorter, GlobalCommands, Grants, HeldCall,
    HeldEnd, HistoryBounds, HistoryStore, HostFacts, JobId, JobPoll, JobPriority, JobTask,
    NoDocuments, PlayLimits, PlayerTable, Registry, RegistryBuilder, SentCommandSink,
    ShippedOutput, SourceId, SpawnRefused, Status, StepSink, TopicId, TrackCommands,
    apply_global_writes, apply_surface_writes,
};

pub mod surface_modules;
pub mod unsaved_work;

/// Fixed (test): the number of the person at a terminal whose calls the tests make
/// ([`local_person`]). The sources of the aids take the numbers just under `AIDS_END`, the middle
/// of the numbers: a registry gives them from 1 up to its live sources and from the last down to
/// its replays, so it reaches them, but only after about two billion of either, which no test
/// takes (the one test of its last numbers brings a registry of its own near its end, and calls
/// no aid): short of that, a source of an aid is not one the registry gave (a host takes 1 for its saves and 2 for the
/// agent of its server), nor is it read as a local source. Each aid has its own number.
const TERMINAL_PERSON: u32 = AIDS_END - 1;

/// Fixed (test): the sources of the aids take the numbers under this one.
const AIDS_END: u32 = 1 << (u32::BITS - 1);

/// Fixed (test): the number of the person at the interface whose calls the tests make
/// ([`interface_person`]), below [`TERMINAL_PERSON`] for the same reason.
const INTERFACE_PERSON: u32 = AIDS_END - 2;

/// Fixed (test): the source of the call [`wait_for_world`] poses, below the others.
const WAITING_CALL: u32 = AIDS_END - 4;

/// Fixed (test): the source a test subscribes to the topics it hears ([`Heard::of`], and the
/// [`listen`] of a test on the registry of a host), below `INTERFACE_PERSON` for the same
/// reason.
pub const TEST_LISTENER: SourceId = SourceId::live(AIDS_END - 3);

/// The phrases of the refusals the keys of request make that a copy, even reworded, keeps: one
/// per refusal, in the order of [`refusals_written_again`], each checked against its text.
const STABLE_PHRASES: [&str; 4] = [
    "its answer goes to it",
    "did not answer within the wait",
    "too long to keep under its key",
    "read its result another way",
];

/// Whether the host whose code is `code` takes from this crate every refusal its keys of request
/// make, where each is written once: `Err` names each file that writes one again, with what was
/// found (`refusals_written_again`). `code` holds each file of its `src` with its code, read
/// without its comments by the one reader of the sources, `t3dd_base::test_support::code_files`:
/// the test that calls gives it, as this option turns on none of `t3dd_base`. The one check of the
/// hosts that keep calls under a key (`t3dd_mcp`, `t3dd_link`; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §4).
pub fn refusals_written_once(code: &[(std::path::PathBuf, String)]) -> Result<(), String> {
    if code.is_empty() {
        return Err("no code of the host is given".to_owned());
    }
    let again = refusals_written_again(code);
    if again.is_empty() {
        Ok(())
    } else {
        Err(format!("refusals written again: {again:?}"))
    }
}

/// The files of `code`, the code of a host, that write again a refusal its keys of request make
/// (the refusal `busy` of a call again, the `timeout` of a call again joined, the short refusals
/// kept in the place of an answer: `Envelope::call_again_waits`, `Envelope::first_runs_still`,
/// `Envelope::in_place`), with what was found: the words of a text before its first colon, a
/// stable phrase of it (a copy reworded around it), or a message made (`MessageTemplate::checked`,
/// `message!`) in a file that names one of their four codes (a copy reworded whole). Empty when
/// the host takes every one from this crate, where each is written once.
///
/// # Panics
///
/// A stable phrase no longer in the text of its refusal: the list is to be written again.
fn refusals_written_again(code: &[(std::path::PathBuf, String)]) -> Vec<String> {
    let ended = Envelope::link_interrupted(crate::InvocationId::NONE);
    let refusals = [
        Envelope::call_again_waits(0),
        Envelope::first_runs_still(crate::InvocationId::NONE, 0),
        ended.in_place(crate::InPlace::TooLong, 0),
        ended.in_place(crate::InPlace::Unwritable, 0),
    ];
    let mut words: Vec<&'static str> = Vec::new();
    let mut codes: Vec<String> = Vec::new();
    for (refused, phrase) in refusals.iter().zip(STABLE_PHRASES) {
        let Some(error) = refused.error.as_ref() else {
            continue;
        };
        let text = error.0.message.template().text;
        assert!(text.contains(phrase), "{phrase:?} is not in {text:?}");
        words.extend(text.split(':').next());
        words.push(phrase);
        // The name of its constant, as a host names it: `codes::BUSY`.
        let name = error.code().as_str().rsplit('.').next().unwrap_or_default();
        codes.push(format!("::{}", name.to_uppercase()));
    }
    code.iter()
        .flat_map(|(path, code)| {
            refusals_in(code, &words, &codes)
                .into_iter()
                .map(move |what| format!("{}: {what}", path.display()))
        })
        .collect()
}

/// What of a refusal of the keys of request `code`, the code of a file without its comments, writes
/// again: the words of a refusal (`words`), or a message made (`MessageTemplate::checked`,
/// `message!`) in a code that names one of `codes` (`::BUSY`) as a whole name, never as the start
/// of a longer one.
fn refusals_in(code: &str, words: &[&str], codes: &[String]) -> Vec<String> {
    let mut found: Vec<String> = words
        .iter()
        .filter(|words| code.contains(**words))
        .map(|words| (*words).to_owned())
        .collect();
    if code.contains("MessageTemplate::checked") || code.contains("message!(") {
        found.extend(
            codes
                .iter()
                .filter(|name| names_whole(code, name))
                .map(|name| format!("a message made beside {name}")),
        );
    }
    found
}

/// Whether `code` names `name` whole: not followed by a letter, a digit or `_`.
fn names_whole(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(at, _)| {
        code[at + name.len()..]
            .chars()
            .next()
            .is_none_or(|next| !(next.is_alphanumeric() || next == '_'))
    })
}

/// The source of the calls of a person at a terminal of the machine (`TERMINAL_PERSON`): every
/// class granted, and `admin` when `admin`. The one source of the tests that call as a person.
pub fn local_person(admin: bool) -> CallSource {
    let grants = Grants::NONE.grant_all();
    CallSource::new(
        TERMINAL_PERSON,
        crate::CallOrigin::Local,
        if admin { grants.grant_admin() } else { grants },
        (crate::AuthorKind::Person, 0),
        true,
    )
}

/// The source of the calls of a person at the interface, the one source of the tests that call as
/// such a person: every class, past those the interface grants.
pub fn interface_person() -> CallSource {
    interface_person_numbered(INTERFACE_PERSON)
}

/// A person at the interface with the classes the interface grants, and no more: the source of a
/// test that proves what such a person may do (approve a confirmation, list them).
pub fn ordinary_interface_person() -> CallSource {
    CallSource::interface(INTERFACE_PERSON)
}

/// [`interface_person`] under the number `number`, for a test that needs a second person at the
/// interface beside it.
pub fn interface_person_numbered(number: u32) -> CallSource {
    let mut source = CallSource::interface(number);
    source.set_grants(Grants::interface().grant_all());
    source
}

/// Makes `request` from `source` in `registry`; the envelope, at once: a call that waits is
/// refused, named.
pub fn answered_now(
    registry: &Registry,
    source: &mut CallSource,
    request: CallRequest<'_>,
) -> Result<Box<Envelope>, String> {
    let name = request.name;
    ready_now(registry.call(source, request), name)
}

/// The envelope of `ticket`, the ticket of a call of `name`: a call that waits is refused, named.
pub(crate) fn ready_now(ticket: CallTicket, name: &str) -> Result<Box<Envelope>, String> {
    ticket
        .ready()
        .ok_or_else(|| format!("{name} waits for a boundary: it should answer at once"))
}

/// Makes `request` from `source` in `registry`; the envelope, at once: a call that waits fails
/// the test, named.
pub fn call_now(
    registry: &Registry,
    source: &mut CallSource,
    request: CallRequest<'_>,
) -> Box<Envelope> {
    answered_now(registry, source, request).unwrap_or_else(|said| panic!("{said}"))
}

/// The result of `name` called with `args` by a person at a terminal of the machine granted
/// every class, without the scope `admin` ([`local_person`]), answered at once, read as `T`.
pub fn result_now<T: Reflect + Clone>(
    registry: &Registry,
    name: &str,
    args: &str,
) -> Result<T, String> {
    let envelope = answered_now(
        registry,
        &mut local_person(false),
        CallRequest::json(name, args),
    )?;
    result_of(name, &envelope)
}

/// The result of `name` called with `args` as [`result_now`] reads it; a call refused, one that
/// waits or a result of another form fails the test, named (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §4).
pub fn result_at_once<T: Reflect + Clone>(registry: &Registry, name: &str, args: &str) -> T {
    result_now(registry, name, args).unwrap_or_else(|said| panic!("{said}"))
}

/// The JSON of `result`, written by the writer the envelope writes its result with
/// (`ValueToSerde`); a writer that refuses it fails the test (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §4).
pub fn result_json(result: &dyn Reflect) -> String {
    serde_json::to_string(&t3dd_reflect::ValueToSerde(result))
        .unwrap_or_else(|error| panic!("the result is written: {error}"))
}

/// The JSON of the result `envelope` carries, as [`result_json`] writes it; an answer without a
/// result fails the test.
pub fn answered_json(envelope: &Envelope) -> String {
    match envelope.result.as_deref() {
        Some(result) => result_json(result),
        None => panic!("an answer with a result: {envelope:?}"),
    }
}

/// The envelope `envelope` of `registry`, as JSON: a writer that refuses it fails the test.
pub fn envelope_json(registry: &Registry, envelope: &Envelope) -> serde_json::Value {
    let mut bytes = Vec::new();
    if let Err(error) = envelope.write_json(registry, &mut bytes) {
        panic!("the envelope is written: {error}");
    }
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("the envelope is JSON: {error}"))
}

/// What `registry` answers at once to `request` from `source`, as JSON ([`envelope_json`]);
/// `None` when the call waits for a boundary.
pub fn answer_json(
    registry: &Registry,
    source: &mut CallSource,
    request: CallRequest<'_>,
) -> Option<serde_json::Value> {
    match registry.call(source, request) {
        CallTicket::Ready(envelope) => Some(envelope_json(registry, &envelope)),
        CallTicket::Queued(_) => None,
    }
}

/// The form `values`, all of one type (refused otherwise), are written in: the stable name of
/// their type, the fingerprint of its shape, its schema without the texts and, when the build
/// holds them (the level "texts" of the reflection, `descriptions`), with them, and the JSON each
/// value is written as in an answer (`ValueToSerde`, as the envelope). What [`written_as_kept`]
/// compares, and what a test keeps of a type to prove later that its form did not change.
fn form_of(values: &[&dyn Reflect]) -> Result<serde_json::Value, String> {
    let desc = values.first().ok_or("no value to write")?.type_desc();
    if let Some(other) = values
        .iter()
        .find(|value| !value.type_desc().same_type(desc))
    {
        return Err(format!(
            "the values are of one type: `{}` beside `{}`",
            other.type_desc().stable_name,
            desc.stable_name
        ));
    }
    let mut form = serde_json::Map::new();
    form.insert("name".to_owned(), desc.stable_name.into());
    form.insert("fingerprint".to_owned(), desc.shape_hash.into());
    form.insert(
        "schema".to_owned(),
        crate::schema_of(desc, crate::SchemaStyle { texts: false }),
    );
    if t3dd_reflect::DESCRIPTIONS_BUILT {
        form.insert(
            "schema_with_texts".to_owned(),
            crate::schema_of(desc, crate::SchemaStyle { texts: true }),
        );
    }
    let written = values
        .iter()
        .map(|value| {
            serde_json::to_value(t3dd_reflect::ValueToSerde(*value))
                .map_err(|error| error.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    form.insert("values".to_owned(), written.into());
    Ok(form.into())
}

/// Whether `values` are written in `kept`, the form (`form_of`) a test took of their type and of
/// the same values before a change that should leave it as it was: the name, the fingerprint,
/// the schema and each value, compared as written, the order of their fields included; and, when
/// the build holds the texts, the schema with them, but for the fields of `texts_changed`, whose
/// documentation must differ from the one kept, said each time, and still be written (each of
/// them a field of the type, checked with or without the texts). What a type that flattens part
/// of its fields (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md, precision 66) proves against the form it had when it wrote
/// each field itself; the failure says what differs, both forms written out.
pub fn written_as_kept(
    values: &[&dyn Reflect],
    kept: &str,
    texts_changed: &[&str],
) -> Result<(), String> {
    let mut kept: serde_json::Value =
        serde_json::from_str(kept).map_err(|error| error.to_string())?;
    let now = form_of(values)?;
    // The name as text, not as the JSON it is written in.
    let name = now["name"].as_str().ok_or("the form names no type")?;
    // Each field said changed is a field of the type, whether the build holds the texts or not.
    if let Some(field) = texts_changed.iter().find(|field| {
        now.pointer(&format!("/schema/properties/{field}"))
            .is_none()
    }) {
        return Err(format!("`{field}` is not a field of `{name}`"));
    }
    let mut parts = vec!["name", "fingerprint", "schema", "values"];
    if t3dd_reflect::DESCRIPTIONS_BUILT {
        parts.push("schema_with_texts");
        for field in texts_changed {
            let path = format!("/schema_with_texts/properties/{field}");
            let text = now
                .pointer(&format!("{path}/description"))
                .cloned()
                .ok_or_else(|| format!("the field `{field}` is no longer documented"))?;
            let slot = kept
                .pointer_mut(&format!("{path}/description"))
                .ok_or_else(|| format!("the kept form documents no field `{field}`"))?;
            if text == *slot {
                return Err(format!("the documentation of `{field}` did not change"));
            }
            *slot = text;
        }
    }
    for part in parts {
        let (written, written_before) = (&now[part], &kept[part]);
        // Written out, so that the order of the fields counts.
        let (written, written_before) = (written.to_string(), written_before.to_string());
        if written != written_before {
            return Err(format!(
                "`{name}`: the {part} changed:\n{written}\nagainst\n{written_before}"
            ));
        }
    }
    Ok(())
}

/// Checks that the commands of `set` are named `names`, in their sorted order: the one comparison
/// of the test that pins, in clear, the public names of each set beside its declaration
/// (`declared_names`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4).
#[track_caller]
pub fn assert_names_pinned(set: &CommandSet, names: &[&str]) {
    let mut declared: Vec<&str> = set.commands.iter().map(|decl| decl.name).collect();
    declared.sort_unstable();
    assert_eq!(
        declared,
        names,
        "the public names of the commands of the set of {}",
        set.module
            .map_or("the foundation or the tool", |module| module.0)
    );
}

/// `value` written as JSON as an answer writes it (`ValueToSerde`), then read back as the
/// arguments of a command are read (`ReflectSeed`, an unknown field refused, the names looked up
/// only), into the starting value of its type: the way a value of arguments goes to a caller and
/// comes back. A test compares what comes back with `value`.
pub fn read_back<T: t3dd_reflect::Reflected>(value: &T) -> Result<T, String> {
    use serde::de::DeserializeSeed;
    let text = serde_json::to_string(&t3dd_reflect::ValueToSerde(value))
        .map_err(|error| error.to_string())?;
    let mut target = T::starting().ok_or("the type has no starting value to read into")?;
    let mut deserializer = serde_json::Deserializer::from_str(&text);
    let mut seed = t3dd_reflect::ReflectSeed::new(
        &mut target,
        t3dd_reflect::UnknownFields::Refuse,
        t3dd_reflect::NameRule::LookupOnly,
    );
    (&mut seed)
        .deserialize(&mut deserializer)
        .and_then(|()| deserializer.end())
        .map_err(|error| format!("{text} is not read back: {error}"))?;
    Ok(target)
}

/// The bytes of a spare envelope a gate makes for a track whose boundary took one
/// (`TrackInbound::top_up_spares`), from a source that gives no envelope back: the envelope,
/// its kept boxes, empty, and the room of any key of request. What a guard of allocations adds
/// to the cost of the first call a gate admits after a call held.
pub fn spare_envelope_bytes() -> usize {
    size_of::<Envelope>()
        .saturating_add(size_of::<crate::envelope::KeptBoxes>())
        .saturating_add(crate::envelope::key_room_bytes())
}

/// Holds `track` at the step `hold` as a replay of `script.run` does, or no more (`None`),
/// without a replay: what a test of the loop poses to see its lots stop there
/// (`Registry::plan_steps`). The loop is woken when the hold rose or went. Nothing for a track
/// whose place was never opened.
pub fn hold_for_replay(
    registry: &Registry,
    track: t3dd_base::TrackId,
    hold: Option<t3dd_base::TickIndex>,
) {
    let hold = hold.map_or(crate::registry::NO_REPLAY_HOLD, |hold| hold.0);
    if registry.swap_replay_hold(track, hold) {
        registry.wake_service_now();
    }
}

/// The line of a version a replay forces on other tracks is given (`given`), or answered, without a
/// replay (`Registry::version_hold`): with [`hold_for_replay`], what a test of the loop poses to see
/// where node S2 dates a version.
pub fn give_version(registry: &Registry, given: bool) {
    crate::record::say_version_given(registry, &mut !given, given);
}

/// A call waits for the world of `track`, as a pass of node S2 leaves one that needs it
/// (`Registry::world_awaited`), until [`world_wait_over`]: what a test of a host poses to see what
/// it does of the track meanwhile, without a lot that lends. The track was opened.
#[track_caller]
pub fn wait_for_world(registry: &Registry, track: t3dd_base::TrackId) {
    let Some(inbound) = registry.tracks.get(usize::from(track.to_raw())) else {
        panic!("the track {track} was never opened");
    };
    let pass = registry.service_passes.fetch_add(1, Ordering::Relaxed) + 1;
    inbound.lend_awaited_at.store(pass, Ordering::Relaxed);
    let waits = Box::new(Envelope::new(
        crate::InvocationId {
            source: SourceId::live(WAITING_CALL),
            seq: 0,
        },
        track,
        crate::CallOrigin::Local,
        crate::ids::Author::FIRST_PERSON,
    ));
    assert!(registry.lend_waits.push(waits).is_ok(), "a place to wait");
}

/// The call [`wait_for_world`] posed ended.
#[track_caller]
pub fn world_wait_over(registry: &Registry) {
    assert!(registry.lend_waits.pop().is_some(), "a call waited");
}

/// The invocation of a call that waits: an answer at once fails the test, with its envelope.
#[track_caller]
pub fn queued(ticket: CallTicket) -> crate::InvocationId {
    match ticket {
        CallTicket::Queued(invocation) => invocation,
        CallTicket::Ready(envelope) => panic!("answered at once: {envelope:?}"),
    }
}

/// The answers a test took from the outbound queue of a registry, each kept until its caller asks
/// for it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4): the reads of a boundary are played in parallel,
/// so their answers come out in any order, and the answer to one call met while looking for
/// another is kept, as long as the same `KeptAnswers` is asked again: an aid that makes one for a
/// single look lets go of the others when it ends.
#[derive(Default)]
pub struct KeptAnswers {
    /// The answers taken out and not asked for yet, in the order they came out.
    #[expect(
        clippy::vec_box,
        reason = "the boxes come from the outbound queue and go to the test as they are"
    )]
    kept: Vec<Box<Envelope>>,
}

impl KeptAnswers {
    /// The first answer to `invocation`, kept or still in the outbound queue of `registry`, if it
    /// came out; the answers to other calls taken on the way are kept.
    pub fn take(
        &mut self,
        registry: &Registry,
        invocation: crate::InvocationId,
    ) -> Option<Box<Envelope>> {
        self.take_first(registry, invocation, false)
    }

    /// The final answer to `invocation`, its `pending` answers passed and let go, if it came out;
    /// the answers to other calls taken on the way are kept.
    pub fn take_final(
        &mut self,
        registry: &Registry,
        invocation: crate::InvocationId,
    ) -> Option<Box<Envelope>> {
        self.take_first(registry, invocation, true)
    }

    /// The first answer kept, else the next one in the outbound queue of `registry`, whichever
    /// call it answers: one answer taken, so at most one place of the queue freed.
    pub fn take_next(&mut self, registry: &Registry) -> Option<Box<Envelope>> {
        if self.kept.is_empty() {
            registry.take_outbound()
        } else {
            Some(self.kept.remove(0))
        }
    }

    /// Every answer kept, then every one left in the outbound queue of `registry`, in the order
    /// they came out.
    pub fn take_all(&mut self, registry: &Registry) -> Vec<Box<Envelope>> {
        let mut all = core::mem::take(&mut self.kept);
        all.extend(core::iter::from_fn(|| registry.take_outbound()));
        all
    }

    /// The first answer to `invocation` among the kept ones, then the queue, the `pending` ones
    /// passed and let go when `only_final`.
    fn take_first(
        &mut self,
        registry: &Registry,
        invocation: crate::InvocationId,
        only_final: bool,
    ) -> Option<Box<Envelope>> {
        let wanted = |envelope: &Envelope| {
            envelope.invocation == invocation && !(only_final && envelope.status == Status::Pending)
        };
        if only_final {
            self.kept.retain(|envelope| {
                envelope.invocation != invocation || envelope.status != Status::Pending
            });
        }
        if let Some(at) = self.kept.iter().position(|envelope| wanted(envelope)) {
            return Some(self.kept.remove(at));
        }
        while let Some(envelope) = registry.take_outbound() {
            if wanted(&envelope) {
                return Some(envelope);
            }
            if envelope.invocation != invocation {
                self.kept.push(envelope);
            }
        }
        None
    }
}

/// Fixed (structure): the memory the rules of the settings of the commands of the tests read,
/// one gibibyte.
const TEST_MEMORY_BYTES: u64 = 1 << 30;

/// The settings of the commands of the tests: the defaults of their rules on
/// one gibibyte of memory.
pub fn test_command_settings() -> CommandSettingsValues {
    CommandSettingsValues::with_rules(None, TEST_MEMORY_BYTES)
}

/// A builder of a registry of the tests: the directory `directory`, the settings of the
/// commands of the tests ([`test_command_settings`]), the host `host`.
pub fn test_registry_builder(
    directory: &'static [KnownModule],
    host: HostFacts,
) -> RegistryBuilder {
    RegistryBuilder::new(directory, &test_command_settings(), host)
}

/// The pairs of [`crate::SHIPPED_SYNONYMS`] whose right word the catalogue of the tooling lacks and
/// that of the editor holds, in the order of that table. The tests of the tooling refuse any other
/// pair without a command; those of the editor find a command for each of these.
pub const SYNONYMS_OF_THE_EDITOR: &str = include_str!("../data/synonyms_of_the_editor.tsv");

/// The pairs of the table of synonyms `table` whose right word no command holds, in its order:
/// each is searched by `command.search` in the registry of `host`, the commands of the engine and
/// those of `sets`, of the modules `directory`. The registry has no synonym, so that a right word
/// is never met through another pair.
pub fn synonyms_without_command(
    directory: &'static [KnownModule],
    host: HostFacts,
    sets: &[&'static CommandSet],
    table: &str,
) -> Result<Vec<(String, String)>, String> {
    let mut settings = test_command_settings();
    settings.search.synonyms = Vec::new();
    let mut builder = RegistryBuilder::new(directory, &settings, host);
    for set in core::iter::once(&&crate::CORE_SET).chain(sets) {
        builder
            .add_set(set)
            .map_err(|error| format!("a set is added: {error}"))?;
    }
    let registry = builder
        .freeze()
        .map_err(|error| format!("the registry freezes: {error}"))?;
    let pairs = crate::parse_synonyms(table)
        .map_err(|error| format!("the table does not read: {error:?}"))?;
    let mut silent = Vec::new();
    for (from, to) in pairs {
        let args = serde_json::json!({ "query": to }).to_string();
        let found: crate::commands::SearchResult = result_now(&registry, "command.search", &args)?;
        if found.hits.is_empty() {
            silent.push((from, to));
        }
    }
    Ok(silent)
}

/// A registry of the tests, on the host of the tests ([`HostFacts::for_tests`]), no directory:
/// the sets `sets` added, the states `published` published, then frozen; the refusal said when a
/// step refuses.
pub fn test_registry(
    sets: &[&'static CommandSet],
    published: Vec<Box<dyn Any + Send + Sync>>,
) -> Result<Registry, String> {
    let mut builder = builder_with_sets(&[], sets)?;
    for state in published {
        builder
            .publish(state)
            .map_err(|error| format!("the state is published: {error}"))?;
    }
    builder
        .freeze()
        .map_err(|error| format!("the registry freezes: {error}"))
}

/// A registry of the tests, on the host of the tests ([`HostFacts::for_tests`]), of the modules
/// `directory`: the sets `sets` added, then frozen after `previous` when one is given (a hot
/// reload: a new generation); the refusal said when a step refuses.
pub fn test_registry_after(
    directory: &'static [KnownModule],
    sets: &[&'static CommandSet],
    previous: Option<&Registry>,
) -> Result<Registry, String> {
    let mut builder = builder_with_sets(directory, sets)?;
    if let Some(previous) = previous {
        builder.after(previous);
    }
    builder
        .freeze()
        .map_err(|error| format!("the registry freezes: {error}"))
}

/// A builder of a registry of the tests of the modules `directory`, on the host of the tests,
/// the sets `sets` added.
fn builder_with_sets(
    directory: &'static [KnownModule],
    sets: &[&'static CommandSet],
) -> Result<RegistryBuilder, String> {
    let mut builder = test_registry_builder(directory, HostFacts::for_tests());
    for set in sets {
        builder
            .add_set(set)
            .map_err(|error| format!("the set is taken: {error}"))?;
    }
    Ok(builder)
}

/// A world of the tests that holds a list of resources, each found by its type: the first of
/// the type answers.
#[derive(Default)]
pub struct ResourceList {
    /// The resources, in the order they were given.
    pub resources: Vec<Box<dyn Any + Send + Sync>>,
}

impl ResourceList {
    /// A world of `resources`.
    pub fn new(resources: Vec<Box<dyn Any + Send + Sync>>) -> Self {
        Self { resources }
    }

    /// The resource of type `T`, to write; `None` when the world has none.
    pub fn resource<T: 'static>(&mut self) -> Option<&mut T> {
        self.resources
            .iter_mut()
            .find_map(|resource| resource.as_mut().downcast_mut::<T>())
    }
}

impl WorldRead for ResourceList {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        for resource in &self.resources {
            let any: &dyn Any = resource.as_ref();
            if any.type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for ResourceList {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        for resource in &mut self.resources {
            let any: &mut dyn Any = resource.as_mut();
            if (*any).type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A world of the tests that holds one resource, given typed back to the test, and answers
/// for its type alone: what a service lot lends a node (the settings service to node S2, the
/// table of reads to the boundary of a track).
#[derive(Default)]
pub struct OneResource<T>(pub T);

impl<T: Any + Send + Sync> WorldRead for OneResource<T> {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let found = id == TypeId::of::<T>();
        if found {
            f(&self.0);
        }
        found
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl<T: Any + Send + Sync> WorldAccess for OneResource<T> {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        let found = id == TypeId::of::<T>();
        if found {
            f(&mut self.0);
        }
        found
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl HostFacts {
    /// The host the registries of the commands of the tests serve (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md
    /// §4): a game in development, without capability, whose caller may
    /// wait, playing `TEST_STEPS_PER_SECOND`; a test that needs another host changes its fields
    /// (`HostFacts { kind: HostKind::Tool, ..HostFacts::for_tests() }`).
    pub fn for_tests() -> Self {
        Self {
            kind: HostKind::Game,
            profile: HostProfile::Development,
            output: ShippedOutput::Development,
            capabilities: Capabilities::NONE,
            caller_may_wait: true,
            session_seed: SessionSeed(TEST_SEED),
            steps_per_second: TEST_STEPS_PER_SECOND,
            project_fingerprint: TEST_FINGERPRINT,
        }
    }
}

/// Fixed (structure): the seed of the session of the host of the tests.
const TEST_SEED: u64 = 0xa1;
/// Fixed (structure): the fingerprint of the project of the host of the tests.
const TEST_FINGERPRINT: u64 = 0x7e57;
/// Fixed (structure): the steps a second the host of the tests plays, a cadence of the tests
/// written once (it does not copy the default of `frame.sim.rate_hz`, which lives elsewhere).
const TEST_STEPS_PER_SECOND: u32 = 120;

/// Fixed (structure): the nanoseconds of a second, from which the step of the main track of the
/// tests is counted.
const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// Fixed (structure): the service lots `CommandGate::answer` plays at most for one call before
/// it says the call unanswered.
const ANSWER_LOTS: u32 = 4;

/// One service lot of the tests, as the host runs it: the boundary of the main track, then node
/// S2 on the world the test lends. The boundary reads a world of its own: its table of reads and
/// a table of players with one local player; the history keeps the least its settings admit.
pub struct TestServiceLot {
    main: TrackCommands,
    boundary: ResourceList,
    history: HistoryStore,
    global: GlobalCommands,
    limits: PlayLimits,
    step_ns: u64,
    tick: u64,
}

impl TestServiceLot {
    /// The service lot of `registry`, its main track playing the steps a second of its host: the
    /// main track and node S2 opened.
    pub fn open(registry: &Registry) -> Result<Self, String> {
        Self::open_holding(registry, Vec::new(), 0)
    }

    /// [`TestServiceLot::open`], the world of its boundary holding `more` after its table of
    /// reads and its table of players, its main track opened with `held_places` places for the
    /// answers its handlers hold (`Registry::open_track_holding`), as the loop opens its tracks.
    pub fn open_holding(
        registry: &Registry,
        more: Vec<Box<dyn Any + Send + Sync>>,
        held_places: usize,
    ) -> Result<Self, String> {
        let rate = NonZeroU32::new(registry.host().steps_per_second).ok_or("a rate of steps")?;
        let limits = PlayLimits::with_rules(rate);
        let main = registry
            .open_track_holding(TrackId::MAIN, &limits, held_places)
            .map_err(|error| format!("the main track opens: {error:?}"))?;
        let mut players = PlayerTable::new(&limits)
            .map_err(|error| format!("the table of the players: {error:?}"))?;
        players.add(true).ok_or("a local player")?;
        let mut resources: Vec<Box<dyn Any + Send + Sync>> =
            vec![Box::new(BoundaryReads::new(&main)), Box::new(players)];
        resources.extend(more);
        Ok(Self {
            boundary: ResourceList::new(resources),
            main,
            history: HistoryStore::new(HistoryBounds {
                max_steps: bounds::HISTORY_MAX_STEPS_LEAST,
                max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
                max_bytes: bounds::HISTORY_MAX_BYTES_LEAST,
            }),
            global: registry.open_global().ok_or("the state of node S2 opens")?,
            limits,
            step_ns: NANOS_PER_SECOND / u64::from(rate.get()),
            tick: 0,
        })
    }

    /// The step the next lot plays.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// The duration of a step of the main track, in nanoseconds.
    pub fn step_ns(&self) -> u64 {
        self.step_ns
    }

    /// One lot: the boundary of the main track, then node S2 on `lent`; the calls each applied.
    pub fn run(&mut self, registry: &Registry, lent: &mut dyn WorldAccess) -> (u32, u32) {
        let boundary = self.apply_boundary(registry, None, None);
        let global = apply_global_writes(
            registry,
            self.global
                .input(lent, &mut self.history, TickIndex(self.tick), None, None),
        );
        self.tick += 1;
        (boundary, global.applied)
    }

    /// One lot of the boundary of the main track alone, without node S2: the calls applied.
    pub fn run_boundary(&mut self, registry: &Registry) -> u32 {
        self.run_boundary_with(registry, None)
    }

    /// [`TestServiceLot::run_boundary`], its boundary with `hook`, as a host that pairs tracks
    /// runs it.
    pub fn run_boundary_with(
        &mut self,
        registry: &Registry,
        hook: Option<&mut dyn BoundaryHook>,
    ) -> u32 {
        let applied = self.apply_boundary(registry, hook, None);
        self.tick += 1;
        applied
    }

    /// [`TestServiceLot::run_boundary`], its handlers lent `owner_state`, as the loop lends them
    /// the cell of control of the track (`BoundaryInput::owner_state`).
    pub fn run_boundary_lending(
        &mut self,
        registry: &Registry,
        owner_state: &mut (dyn Any + Send),
    ) -> u32 {
        let applied = self.apply_boundary(registry, None, Some(owner_state));
        self.tick += 1;
        applied
    }

    /// Gives the answer held of `held` at the step the next lot plays, before its boundary, as
    /// the holder of a track does (`TrackCommands::answer_held`).
    pub fn answer_held(
        &mut self,
        registry: &Registry,
        held: HeldCall,
        end: HeldEnd<'_>,
    ) -> Result<(), CommandError> {
        self.main
            .answer_held(registry, TickIndex(self.tick), held, end)
    }

    /// The boundary of the main track at the step of the lot, with `hook`, its handlers lent
    /// `owner_state`: the calls applied.
    fn apply_boundary(
        &mut self,
        registry: &Registry,
        hook: Option<&mut dyn BoundaryHook>,
        owner_state: Option<&mut (dyn Any + Send)>,
    ) -> u32 {
        apply_surface_writes(
            registry,
            BoundaryInput {
                world: &mut self.boundary,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: TrackId::MAIN,
                budget: BoundaryBudget::with_defaults(self.step_ns),
                play_limits: self.limits,
                commands: &mut self.main,
                // Lent for this boundary only.
                hook: match hook {
                    Some(hook) => Some(&mut *hook),
                    None => None,
                },
                owner_state,
            },
        )
        .applied
    }
}

/// The gate of the commands of a module in the tests (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4): a person who may call every class, whose calls service lots run on the world
/// the test lends.
pub struct CommandGate {
    registry: Arc<Registry>,
    lot: TestServiceLot,
    source: CallSource,
    answers: KeptAnswers,
}

impl CommandGate {
    /// The gate of `registry`, its main track playing the steps a second of its host.
    pub fn open(registry: &Arc<Registry>) -> Result<Self, String> {
        Ok(Self {
            registry: Arc::clone(registry),
            lot: TestServiceLot::open(registry)?,
            source: interface_person(),
            answers: KeptAnswers::default(),
        })
    }

    /// Calls `request`; its answer, once a service lot on `lent` puts it out, at most
    /// `ANSWER_LOTS` lots.
    pub fn answer(
        &mut self,
        lent: &mut dyn WorldAccess,
        request: CallRequest<'_>,
    ) -> Result<Box<Envelope>, String> {
        let name = request.name;
        let invocation = match self.registry.call(&mut self.source, request) {
            CallTicket::Ready(envelope) => return Ok(envelope),
            CallTicket::Queued(invocation) => invocation,
        };
        for _ in 0..ANSWER_LOTS {
            self.lot.run(&self.registry, lent);
            if let Some(envelope) = self.answers.take(&self.registry, invocation) {
                return Ok(envelope);
            }
        }
        Err(format!("{name} answers after {ANSWER_LOTS} service lots"))
    }

    /// One service lot on `lent`, no call made: the end of a prepared command whose job ended is
    /// applied by it.
    pub fn run_lot(&mut self, lent: &mut dyn WorldAccess) {
        self.lot.run(&self.registry, lent);
    }

    /// The result of `name` called with `args`, read as `T`.
    pub fn result<T: Reflect + Clone>(
        &mut self,
        lent: &mut dyn WorldAccess,
        name: &str,
        args: &str,
    ) -> Result<T, String> {
        let envelope = self.answer(lent, CallRequest::json(name, args))?;
        result_of(name, &envelope)
    }

    /// The result of `name` called with `args`, read as `T`: a command whose job runs on the
    /// scheduler, answered `pending` first, then by its end, which node S2 puts out at a later
    /// lot; at most `wait`.
    pub fn job_result<T: Reflect + Clone>(
        &mut self,
        lent: &mut dyn WorldAccess,
        name: &str,
        args: &str,
        wait: Duration,
    ) -> Result<T, String> {
        let mut envelope = self.answer(lent, CallRequest::json(name, args))?;
        let start = Instant::now();
        while envelope.status == Status::Pending {
            if start.elapsed() > wait {
                return Err(format!("{name}: its job never ended"));
            }
            std::thread::yield_now();
            self.lot.run(&self.registry, lent);
            if let Some(out) = self.answers.take_final(&self.registry, envelope.invocation) {
                envelope = out;
            }
        }
        result_of(name, &envelope)
    }

    /// The refusal of `name` called with `args`.
    pub fn refused(
        &mut self,
        lent: &mut dyn WorldAccess,
        name: &str,
        args: &str,
    ) -> Result<EngineError, String> {
        self.answer(lent, CallRequest::json(name, args))?
            .error
            .map(|error| error.0)
            .ok_or_else(|| format!("{name} is refused"))
    }

    /// The code `name` called with `args` is refused with.
    pub fn refusal(
        &mut self,
        lent: &mut dyn WorldAccess,
        name: &str,
        args: &str,
    ) -> Result<String, String> {
        self.refused(lent, name, args)
            .map(|error| error.code.as_str().to_owned())
    }
}

/// The topics named `names` of `registry`, subscribed by `listener`, and the one sorter of its
/// events: what a test that hears events takes before anything is emitted. Refused, said by a
/// text, when a topic is not declared, the subscription refused or the sorter taken.
pub fn listen(
    registry: &Registry,
    names: &[&str],
    listener: SourceId,
) -> Result<(Vec<TopicId>, EventSorter), String> {
    let topics = subscribed(registry, names, listener)?;
    let sorter = registry.event_sorter().ok_or("the sorter was taken")?;
    Ok((topics, sorter))
}

/// The topics named `names` of `registry`, subscribed by `listener`. Refused, said by a text,
/// when a topic is not declared or the subscription refused.
fn subscribed(
    registry: &Registry,
    names: &[&str],
    listener: SourceId,
) -> Result<Vec<TopicId>, String> {
    let topics = names
        .iter()
        .map(|name| {
            registry
                .topic(name)
                .ok_or_else(|| format!("no topic {name}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    registry
        .subscribe(listener, &topics)
        .ok_or("the subscription was refused")?;
    Ok(topics)
}

/// The result of `name` its answer `envelope` carries, read as `T`; an error when it was not
/// done.
pub fn result_of<T: Reflect + Clone>(name: &str, envelope: &Envelope) -> Result<T, String> {
    if envelope.status != Status::Done {
        return Err(format!("{name}: {:?}", envelope.error));
    }
    envelope
        .result_as::<T>()
        .cloned()
        .ok_or_else(|| format!("{name} answers its result"))
}

/// What the runner of the tests keeps under its lock.
#[derive(Default)]
struct HeldQueue {
    /// The jobs given and not yet stepped to their end, oldest first.
    waiting: VecDeque<JobTask>,
    /// The command and the band of each job given, in the order given.
    given: Vec<(&'static str, JobPriority)>,
}

/// The runner of the background jobs of the tests (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4): it keeps each job given for the test to step, notes its command and its band, and
/// counts the panics of handlers it is told. The registry holds it behind an `Arc` the test
/// shares (`registry.set_runner(Box::new(Arc::clone(&jobs)))`). A cancel wakes nothing here: a
/// job held is stepped by the test, whose next step reads the cancel and ends it.
#[derive(Default)]
pub struct HeldJobs {
    /// The jobs and what was given, under one lock: a test that sees a job given, on another
    /// thread, finds it to step.
    held: Mutex<HeldQueue>,
    /// The panics of handlers the registry told.
    panics: AtomicUsize,
}

impl HeldJobs {
    /// Steps each job waiting once, a job that goes on held again: how many were stepped.
    pub fn run_once(&self, registry: &Registry) -> usize {
        let taken = self.take_all();
        let ran = taken.len();
        for task in taken {
            if let JobPoll::Continue(task) = registry.step_job(task) {
                self.hold(task);
            }
        }
        ran
    }

    /// Steps every job waiting to its end, in turn, a job that goes on stepped again after the
    /// others; the jobs given meanwhile wait for the next call.
    pub fn finish(&self, registry: &Registry) {
        let mut turn = VecDeque::from(self.take_all());
        while let Some(task) = turn.pop_front() {
            if let JobPoll::Continue(task) = registry.step_job(task) {
                turn.push_back(task);
            }
        }
    }

    /// Every job waiting, taken out of the runner, oldest first.
    pub fn take_all(&self) -> Vec<JobTask> {
        self.held.locked().waiting.drain(..).collect()
    }

    /// The job waiting first, taken out of the runner, when one is.
    pub fn take_first(&self) -> Option<JobTask> {
        self.held.locked().waiting.pop_front()
    }

    /// Holds `task` again, last, as a step that goes on does.
    pub fn hold(&self, task: JobTask) {
        self.held.locked().waiting.push_back(task);
    }

    /// Room for `more` jobs given without growing: to call before any counted span that gives
    /// jobs, so that a test of the allocations counts none of the runner's.
    pub fn reserve(&self, more: usize) {
        let mut held = self.held.locked();
        held.waiting.reserve(more);
        held.given.reserve(more);
    }

    /// The jobs given so far.
    pub fn given(&self) -> usize {
        self.held.locked().given.len()
    }

    /// The jobs of the command `name` given so far.
    pub fn given_of(&self, name: &str) -> usize {
        self.held
            .locked()
            .given
            .iter()
            .filter(|(command, _)| *command == name)
            .count()
    }

    /// The band of each job given, in the order given.
    pub fn bands(&self) -> Vec<JobPriority> {
        self.held
            .locked()
            .given
            .iter()
            .map(|&(_, band)| band)
            .collect()
    }

    /// The jobs waiting for a step.
    pub fn held(&self) -> usize {
        self.held.locked().waiting.len()
    }

    /// The job waiting first, when one is.
    pub fn first(&self) -> Option<JobId> {
        self.held.locked().waiting.front().map(JobTask::id)
    }

    /// The panics of handlers the registry told so far.
    pub fn panics(&self) -> usize {
        self.panics.load(Ordering::Acquire)
    }
}

impl BackgroundRunner for HeldJobs {
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>> {
        let mut held = self.held.locked();
        held.given.push((job.command(), job.priority()));
        held.waiting.push_back(job);
        Ok(())
    }

    fn handler_panicked(&self) {
        self.panics.fetch_add(1, Ordering::Release);
    }
}

/// The events of `read` on `topics`, in order: the rank of each one's topic among `topics`, and
/// its words. An event on another topic is left out.
fn ranked_events(topics: &[TopicId], read: &crate::EventsRead) -> Vec<(usize, EventPayload)> {
    read.events
        .iter()
        .filter_map(|event| {
            let rank = topics.iter().position(|topic| topic.0 == event.topic)?;
            Some((rank, event.payload))
        })
        .collect()
}

/// The events of some topics of a registry a test hears from the moment of [`Heard::of`], or of
/// [`Heard::sorted_by_the_host`]: each reading gives those emitted since the one before.
pub struct Heard {
    topics: Vec<TopicId>,
    /// The one sorter of the registry, taken by the test; `None` when the host holds it and
    /// sorts at its lots: the test then reads what the host numbered.
    sorter: Option<EventSorter>,
    after: u64,
}

impl Heard {
    /// Subscribes to the topics `names` of `registry`, and takes its one sorter of events
    /// ([`listen`]).
    ///
    /// # Errors
    ///
    /// The text of [`listen`]: a topic not declared, the subscription refused or the sorter taken.
    pub fn of(registry: &Registry, names: &[&str]) -> Result<Self, String> {
        let (topics, sorter) = listen(registry, names, TEST_LISTENER)?;
        Ok(Self {
            topics,
            sorter: Some(sorter),
            after: 0,
        })
    }

    /// Subscribes to the topics `names` of `registry`, whose host holds the one sorter and sorts
    /// at its lots (every host, docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md): each reading gives what
    /// the host numbered, the test never sorts.
    ///
    /// # Errors
    ///
    /// A topic not declared, or the subscription refused, said by a text.
    pub fn sorted_by_the_host(registry: &Registry, names: &[&str]) -> Result<Self, String> {
        Ok(Self {
            topics: subscribed(registry, names, TEST_LISTENER)?,
            sorter: None,
            after: 0,
        })
    }

    /// Every event heard since [`Heard::of`] or [`Heard::sorted_by_the_host`], in order: the rank
    /// of its topic among the names heard, and its words. Built by `sorted_by_the_host`, it reads
    /// only what the host numbered: a host without a track sorts at each lot and at rest, a host
    /// with a conductor at the return of each lot of service and at the end of its cycles
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). An event lost (by the queue or the ring)
    /// fails the test, and so do more than `at_most`: never cut in silence.
    pub fn all(&mut self, registry: &Registry, at_most: usize) -> Vec<(usize, EventPayload)> {
        let read = self.read_from(registry, 0, at_most);
        ranked_events(&self.topics, &read)
    }

    /// The events heard since the last reading, in order: the rank of each one's topic among the
    /// names heard, and its words (`ranked_events`). An event lost (by the queue or the ring)
    /// fails the test, and so do more than `at_most`: never cut in silence.
    pub fn since(&mut self, registry: &Registry, at_most: usize) -> Vec<(usize, EventPayload)> {
        let read = self.read_from(registry, self.after, at_most);
        self.after = read.last;
        ranked_events(&self.topics, &read)
    }

    /// The events sorted (by the test, when it holds the sorter), then those after `after`: an
    /// event lost fails the test, named by its topic and count, and so do more than `at_most`.
    /// The losses are looked at first: the marks of losses take places of the `at_most + 1`
    /// records read, then leave the events, so only a read without a loss counts its events
    /// exactly against `at_most`.
    fn read_from(&mut self, registry: &Registry, after: u64, at_most: usize) -> crate::EventsRead {
        if let Some(sorter) = &mut self.sorter {
            registry.sort_events(sorter);
        }
        let read = registry.read_events(&self.topics, after, at_most.saturating_add(1));
        if !read.gaps.is_empty() {
            // One total per topic, in the order the topics were first met: a loss is told in
            // more than one gap when both the queue and the ring lost some.
            let mut totals: Vec<(u16, u64)> = Vec::new();
            for &(topic, count) in &read.gaps {
                match totals.iter_mut().find(|(seen, _)| *seen == topic) {
                    Some((_, total)) => *total = total.saturating_add(count),
                    None => totals.push((topic, count)),
                }
            }
            let lost: Vec<String> = totals
                .iter()
                .map(|&(topic, count)| {
                    let name = registry
                        .topic_decls()
                        .nth(usize::from(topic))
                        .map_or("an unknown topic", |(decl, _)| decl.name);
                    format!("{count} of {name}")
                })
                .collect();
            panic!(
                "a test lost events it hears: {}; the queue or the ring is too small for them",
                lost.join(", ")
            );
        }
        assert!(
            read.events.len() <= at_most,
            "a test heard more than {at_most} events: they would be cut"
        );
        read
    }
}

/// A sink of the commands the systems send, for a test: it counts what they report, never
/// stores it, so that a test of the sends allocates nothing; its tick is 1 and its track the
/// first. The one sink of the tests that send commands (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §4).
pub struct CountingSink<'r> {
    /// The registry the commands are run against.
    pub registry: &'r Registry,
    /// No document: a send records no step.
    pub steps: NoDocuments,
    /// The identities the commands make.
    pub ids: IdSource,
    /// The rank of the last send.
    pub rank: u32,
    /// The sends that changed something.
    pub done: u32,
    /// The sends that found their value there already.
    pub unchanged: u32,
    /// The sends refused or failed.
    pub failed: u32,
    /// The sends left pending: a job running, or the application deferred.
    pub pending: u32,
}

impl<'r> CountingSink<'r> {
    /// A sink of `registry`, its identities from `ids`, nothing counted yet.
    pub fn new(registry: &'r Registry, ids: IdSource) -> Self {
        Self {
            registry,
            steps: NoDocuments,
            ids,
            rank: 0,
            done: 0,
            unchanged: 0,
            failed: 0,
            pending: 0,
        }
    }
}

impl SentCommandSink for CountingSink<'_> {
    fn registry(&self) -> &Registry {
        self.registry
    }

    fn tick(&self) -> TickIndex {
        TickIndex(1)
    }

    fn track(&self) -> TrackId {
        TrackId::MAIN
    }

    fn steps(&mut self) -> &mut dyn StepSink {
        &mut self.steps
    }

    fn ids(&mut self) -> &mut IdSource {
        &mut self.ids
    }

    fn next_rank(&mut self) -> u32 {
        self.rank += 1;
        self.rank
    }

    fn record(&mut self, _command: CommandId, status: Status) {
        match status {
            Status::Done => self.done += 1,
            Status::Unchanged => self.unchanged += 1,
            Status::Failed => self.failed += 1,
            Status::Pending => self.pending += 1,
        }
    }
}

std::thread_local! {
    /// The folders whose entries the native files synced on this thread, in order
    /// ([`folders_synced_count`], [`folders_synced_since`]).
    static FOLDERS_SYNCED: core::cell::RefCell<Vec<std::path::PathBuf>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

/// Notes that the native files synced the entries of `folder` on this thread.
pub(crate) fn note_folder_synced(folder: &std::path::Path) {
    FOLDERS_SYNCED.with(|synced| synced.borrow_mut().push(folder.to_path_buf()));
}

/// How many folders the native files synced the entries of on this thread since its start: the
/// mark [`folders_synced_since`] takes.
pub fn folders_synced_count() -> usize {
    FOLDERS_SYNCED.with(|synced| synced.borrow().len())
}

/// The folders whose entries the native files synced on this thread after the `mark`-th one, in
/// order: what a test of another crate sees of a sync that no operation of a disk asks, such as
/// the entry of a folder a write makes, synced in the folder that holds it.
pub fn folders_synced_since(mark: usize) -> Vec<std::path::PathBuf> {
    FOLDERS_SYNCED.with(|synced| {
        synced
            .borrow()
            .get(mark..)
            .map_or_else(Vec::new, <[_]>::to_vec)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A registry of the tests whose topics keep `ring` events each, and `job.finished`.
    fn small_rings(ring: u32) -> Result<(Registry, TopicId), String> {
        let mut values = crate::tests::settings();
        values.event_ring_capacity = ring;
        let registry = crate::tests::registry_with(&values, crate::tests::host(true), |_| Ok(()))
            .map_err(|error| error.to_string())?;
        let finished = registry.topic("job.finished").ok_or("job.finished")?;
        Ok((registry, finished))
    }

    /// Emits `count` events of `topic` on `registry`.
    fn emit(registry: &Registry, topic: TopicId, count: u64) {
        for word in 0..count {
            registry.emit(
                topic,
                TrackId::MAIN,
                TickIndex(word),
                crate::InvocationId::NONE,
                [word; crate::EVENT_PAYLOAD_WORDS],
            );
        }
    }

    #[test]
    #[should_panic(
        expected = "a test lost events it hears: 137 of job.finished; the queue or the ring is too small"
    )]
    fn a_ring_that_loses_fails_the_test_that_hears_it() {
        let (registry, finished) = small_rings(64).unwrap_or_else(|said| panic!("{said}"));
        let mut heard =
            Heard::of(&registry, &["job.finished"]).unwrap_or_else(|said| panic!("{said}"));
        // The queue keeps 64 of 200 and loses 136; the mark of the loss pushes the first of
        // them out of the ring: 63 events, under the cap, and 137 lost.
        emit(&registry, finished, 200);
        let _ = heard.all(&registry, 1000);
    }

    #[test]
    fn a_ring_that_keeps_everything_is_heard_whole_and_counted_against_the_cap() {
        let (registry, finished) = small_rings(64).unwrap_or_else(|said| panic!("{said}"));
        let mut heard =
            Heard::of(&registry, &["job.finished"]).unwrap_or_else(|said| panic!("{said}"));
        emit(&registry, finished, 10);
        assert_eq!(
            heard.since(&registry, 10).len(),
            10,
            "ten heard, at the cap"
        );
        emit(&registry, finished, 3);
        assert_eq!(heard.since(&registry, 3).len(), 3, "the three since");
        assert_eq!(heard.all(&registry, 13).len(), 13, "all thirteen");
    }

    #[test]
    #[should_panic(expected = "a test heard more than 9 events")]
    fn more_than_the_cap_fails_the_test() {
        let (registry, finished) = small_rings(64).unwrap_or_else(|said| panic!("{said}"));
        let mut heard =
            Heard::of(&registry, &["job.finished"]).unwrap_or_else(|said| panic!("{said}"));
        emit(&registry, finished, 10);
        let _ = heard.all(&registry, 9);
    }

    #[test]
    fn a_list_answers_for_the_first_resource_of_a_type_and_no_other() {
        let mut world = ResourceList::new(vec![Box::new(1_u32), Box::new(2_u32), Box::new('a')]);
        let mut seen = None;
        assert!(world.with_resource(TypeId::of::<u32>(), &mut |any| {
            seen = any.downcast_ref::<u32>().copied();
        }));
        assert_eq!(seen, Some(1));
        assert!(world.with_resource_mut(TypeId::of::<char>(), &mut |any| {
            if let Some(c) = any.downcast_mut::<char>() {
                *c = 'b';
            }
        }));
        assert_eq!(world.resource::<char>().copied(), Some('b'));
        assert!(!world.with_resource(TypeId::of::<u64>(), &mut |_| {}));
    }

    #[test]
    fn one_resource_answers_for_its_type_alone() {
        let mut world = OneResource(5_u8);
        assert!(world.with_resource_mut(TypeId::of::<u8>(), &mut |any| {
            if let Some(n) = any.downcast_mut::<u8>() {
                *n += 1;
            }
        }));
        assert_eq!(world.0, 6);
        assert!(!world.with_resource(TypeId::of::<u16>(), &mut |_| {}));
    }

    /// A copy is found in the code, never in a comment, and a code is found by its whole name.
    #[test]
    fn a_refusal_written_again_is_found_in_the_code_alone() {
        let words = ["its answer goes to it"];
        let codes = ["::BUSY".to_owned()];
        let copied = "static A: &str = \"its answer goes to it\";";
        assert_eq!(refusals_in(copied, &words, &codes).len(), 1);
        let said = "/// its answer goes to it\n    a(); // its answer goes to it";
        let said = t3dd_base::test_support::without_comments(said);
        assert!(refusals_in(&said, &words, &codes).is_empty());
        let longer = "t3dd_base::message!(\"x\"); codes::BUSY_ELSEWHERE";
        assert!(refusals_in(longer, &words, &codes).is_empty());
        let whole = "t3dd_base::message!(\"x\"); codes::BUSY;";
        assert_eq!(refusals_in(whole, &words, &codes).len(), 1);
        let address = "let a = \"t3dd://its answer goes to it\";";
        assert_eq!(refusals_in(address, &words, &codes).len(), 1);
    }
}

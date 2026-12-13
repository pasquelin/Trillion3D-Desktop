//! A local call that costs nothing once warm (docs/design/commandes.md, amendment 82 part A):
//! the arguments lent by the caller, the envelopes kept by their source and given back, the
//! journal of the arguments written in its place.

use core::num::NonZeroU32;

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_collections::{NameId, intern};
use t3dd_math::WorldPosition;
use t3dd_reflect::{CellCoords, ValueKind, ValueToSerde};

use super::*;
use crate::codes;
use crate::decl::Applied;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};

// --- The commands of these tests -----------------------------------------------------------

/// The arguments of a step of a drag: numbers, and a text of a constant length.
#[crate::command_args]
#[reflect(name = "world.drag_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DragArgs {
    /// Where the pointer is, across.
    #[reflect(range(-1_000_000.0..=1_000_000.0))]
    pub x: f64,
    /// Where the pointer is, down.
    #[reflect(range(-1_000_000.0..=1_000_000.0))]
    pub y: f64,
    /// What is dragged.
    pub label: String,
    /// What the step adds to the value of the world.
    #[reflect(range(-1_000..=1_000))]
    pub steps: i32,
}

/// What a step of a drag gives back.
#[crate::command_result]
#[reflect(name = "world.drag_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DragResult {
    /// The value of the world after the step.
    #[reflect(range(-1_000_000_000..=1_000_000_000))]
    pub value: i64,
    /// What was dragged.
    pub label: String,
}

/// A mark set in one of two fields of the result; a negative value is refused, with a
/// warning.
#[crate::command_args]
#[reflect(name = "world.mark_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkArgs {
    /// Which field of the result it sets: 0 the first, any other the second.
    #[reflect(range(0..=1))]
    pub which: u8,
    /// The value set.
    #[reflect(range(-1_000..=1_000))]
    pub value: i64,
}

/// The two fields of a mark.
#[crate::command_result]
#[reflect(name = "world.mark_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkResult {
    /// Set by a mark of `which` 0.
    #[reflect(range(-1_000..=1_000))]
    pub first: i64,
    /// Set by a mark of `which` 1.
    #[reflect(range(-1_000..=1_000))]
    pub second: i64,
}

/// A float that admits any value: its field has no range.
#[crate::command_args]
#[reflect(name = "world.far_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FarArgs {
    /// The distance.
    pub far: f64,
}

/// A composite inside the arguments.
#[crate::command_args]
#[reflect(name = "world.kinds_inner", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KindsInner {
    /// A number.
    #[reflect(range(0..=100))]
    pub depth: u8,
}

/// A link between two entities, as an argument.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "world.kinds_link", relation, default)]
pub struct KindsLink {
    /// Its weight.
    #[reflect(range(0.0..=1.0))]
    pub weight: f32,
}

/// One field of each kind of value an argument can take.
#[crate::command_args]
#[reflect(name = "world.kinds_args", default)]
#[derive(Clone, Debug, PartialEq)]
pub struct KindsArgs {
    pub on: bool,
    #[reflect(range(-5..=5))]
    pub count: i32,
    #[reflect(range(0.0..=10.0))]
    pub ratio: f64,
    pub label: String,
    /// A name has no default: it sits in an optional value.
    pub name: Option<NameId>,
    pub stable: StableId,
    pub target: RawHandle,
    pub position: WorldPosition,
    pub inner: KindsInner,
    pub items: Vec<u16>,
    pub maybe: Option<u16>,
    pub follow: KindsLink,
    pub asset: AssetId,
    pub rate: Rate,
    #[reflect(timecode(format = "30000/1001", drop_frame = true))]
    pub start: Timecode,
    pub format: TimecodeFormat,
    pub cell: CellCoords,
    #[reflect(text_key)]
    pub title: String,
}

impl Default for KindsArgs {
    fn default() -> Self {
        Self {
            on: false,
            count: 0,
            ratio: 0.0,
            label: String::new(),
            name: None,
            stable: StableId::from_bits(0),
            target: RawHandle::new(0, NonZeroU32::MIN),
            position: WorldPosition::default(),
            inner: KindsInner::default(),
            items: Vec::new(),
            maybe: None,
            follow: KindsLink::default(),
            asset: AssetId::from_bits(0),
            rate: Rate::whole(24),
            start: Timecode {
                hours: 0,
                minutes: 0,
                seconds: 0,
                frames: 0,
            },
            format: TimecodeFormat {
                rate: Rate::whole(25),
                drop_frame: false,
            },
            cell: CellCoords::default(),
            title: String::from("menu.start"),
        }
    }
}

/// The field of `KindsArgs` that carries `kind`, as its own kind or as that of its item.
/// Written without a joker: a kind added stops the compilation here until a field carries it.
fn field_of_kind(kind: ValueKind) -> &'static str {
    match kind {
        ValueKind::Bool => "on",
        ValueKind::Int { .. } => "count",
        ValueKind::Float { .. } => "ratio",
        ValueKind::Text => "label",
        ValueKind::Name => "name",
        ValueKind::StableId => "stable",
        ValueKind::EntityHandle => "target",
        ValueKind::WorldPosition => "position",
        ValueKind::Composite => "inner",
        ValueKind::List { .. } => "items",
        ValueKind::Optional => "maybe",
        ValueKind::Relation => "follow",
        ValueKind::AssetRef => "asset",
        ValueKind::Rate => "rate",
        ValueKind::Timecode { .. } => "start",
        ValueKind::TimecodeFormat => "format",
        ValueKind::CellKey => "cell",
        ValueKind::TextKey => "title",
    }
}

fn world_drag(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let args = value_as::<DragArgs>(raw).ok_or_else(crate::gate::internal)?;
    let world = world_of(ctx.world()?)?;
    world.value += i64::from(args.steps);
    let result = value_as_mut::<DragResult>(out).ok_or_else(crate::gate::internal)?;
    result.value = world.value;
    result.label.clone_from(&args.label);
    Ok(Applied::Done)
}

fn world_mark(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let args = value_as::<MarkArgs>(raw).ok_or_else(crate::gate::internal)?;
    if args.value < 0 {
        ctx.site().warn(codes::INVALID_STATE);
        return Err(CommandError::new(
            codes::INVALID_STATE,
            t3dd_base::message!("a mark is never negative"),
        ));
    }
    let result = value_as_mut::<MarkResult>(out).ok_or_else(crate::gate::internal)?;
    if args.which == 0 {
        result.first = args.value;
    } else {
        result.second = args.value;
    }
    Ok(Applied::Done)
}

fn world_nothing(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    Ok(Applied::Done)
}

static WORLD_DRAG: CommandDecl = CommandDecl::new(
    "gi.view.set",
    "Drag the view of test by a step.",
    desc!(DragArgs),
    desc!(DragResult),
    Entry::Control(world_drag),
)
.examples(&[Example {
    args: "{\"x\":1.0,\"y\":2.0,\"label\":\"view\",\"steps\":1}",
    result: None,
}])
.plan(plan)
.alloc_free();
static WORLD_MARK: CommandDecl = CommandDecl::new(
    "gi.mark.set",
    "Set a mark of test in one field of its result.",
    desc!(MarkArgs),
    desc!(MarkResult),
    Entry::Control(world_mark),
)
.examples(&[Example {
    args: "{\"which\":0,\"value\":1}",
    result: None,
}])
.plan(plan)
.alloc_free();
static WORLD_FAR: CommandDecl = CommandDecl::new(
    "gi.far.set",
    "Set a distance of test, any float.",
    desc!(FarArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(world_nothing),
)
.examples(&[Example {
    args: "{\"far\":1.0}",
    result: None,
}])
.plan(plan);
static WORLD_KINDS: CommandDecl = CommandDecl::new(
    "gi.kinds.set",
    "Take one argument of each kind of value.",
    desc!(KindsArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(world_nothing),
)
.examples(&[Example {
    args: "{}",
    result: None,
}])
.plan(plan);

static LOCAL_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&WORLD_DRAG, &WORLD_MARK, &WORLD_FAR, &WORLD_KINDS],
    topics: &[],
};

// --- The aids of these tests ----------------------------------------------------------------

/// The journal of the arguments of a source, in bytes, small enough to turn often.
const SMALL_RING: u64 = 512;

/// A registry of the foundation, the module `demo` and the commands of these tests, of
/// `values`.
fn local_registry(values: &CommandSettingsValues) -> Outcome<Registry> {
    Ok(registry_with(values, host(true), |builder| {
        builder.add_set(&LOCAL_SET).map(|_| ())
    })?)
}

/// The settings of these tests: the journal of each source `ring` bytes, the reserve `most`
/// envelopes.
fn local_settings(ring: u64, most: u32) -> CommandSettingsValues {
    CommandSettingsValues {
        session_args_log_bytes: ring,
        local_envelope_reserve: most,
        ..settings()
    }
}

/// The interface of the editor, that gives its envelopes back, its reserve made.
fn keeping_source(registry: &Registry) -> CallSource {
    let mut source = interface();
    source.reserve_envelopes(registry);
    source
}

/// The arguments of the drag `round`: a label of a constant length.
fn drag(round: i32) -> DragArgs {
    DragArgs {
        x: f64::from(round),
        y: f64::from(-round),
        label: String::from("view"),
        steps: round % 7,
    }
}

/// Calls `name` with `args` lent, plays the boundary, and takes its answer.
fn lent_call(
    registry: &Registry,
    track: &mut Track,
    source: &mut CallSource,
    answers: &mut KeptAnswers,
    request: CallRequest<'_>,
) -> Outcome<Box<Envelope>> {
    match registry.call(source, request) {
        CallTicket::Ready(envelope) => Ok(envelope),
        CallTicket::Queued(invocation) => {
            track.step(registry);
            Ok(answer_to(answers, registry, invocation)?)
        }
    }
}

/// The canonical copy of `args`, as the journal must hold it.
fn canonical(args: &dyn Reflect) -> Outcome<Vec<u8>> {
    Ok(serde_json::to_vec(&ValueToSerde(args))?)
}

// --- Part A ----------------------------------------------------------------------------------

#[test]
fn a_local_call_allocates_nothing_once_warm() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let mut args = drag(0);
    for round in 0..1000 {
        args.x = f64::from(round);
        args.y = f64::from(-round);
        args.steps = round % 7;
        let counted = allocation_counter::measure(|| {
            let ticket = registry.call(&mut source, CallRequest::lent("gi.view.set", &args));
            let CallTicket::Queued(invocation) = ticket else {
                return;
            };
            track.step(&registry);
            if let Some(envelope) = answers.take(&registry, invocation) {
                source.give_back(envelope);
            }
        })
        .count_total;
        if round >= 8 {
            assert_eq!(counted, 0, "round {round}");
        }
    }
    let counts = source.reserve_counts();
    assert_eq!(counts.args_not_kept, 0);
    assert!(counts.hits >= 990, "{counts:?}");
    // The ring turned: the journal holds its last calls, never more than its bytes.
    assert!(source.args_log_bytes() <= usize::try_from(SMALL_RING)?);
    assert_eq!(
        track.world.value,
        (0..1000).map(|round| i64::from(round % 7)).sum::<i64>()
    );
    Ok(())
}

#[test]
fn a_non_finite_float_is_refused() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    // No field of the arguments of a command admits an infinity (JSON, the form of the journal
    // and of a replay, has none): each float that is not finite is refused at the gate, as in
    // JSON, the field named; nothing runs, nothing is written in the journal.
    for far in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        let args = FarArgs { far };
        let refused = lent_call(
            &registry,
            &mut track,
            &mut source,
            &mut answers,
            CallRequest::lent("gi.far.set", &args),
        )?;
        assert_eq!(
            refused.error_code(),
            Some(codes::INVALID_ARGUMENTS),
            "{refused:?}"
        );
        assert!(refused.to_json(&registry).contains("far"), "{refused:?}");
        assert_eq!(source.arguments(&refused), None);
        source.give_back(refused);
    }
    assert_eq!(source.reserve_counts().args_not_kept, 0);
    // A finite value after them is applied and kept whole.
    let near = FarArgs { far: 2.5 };
    let answer = lent_call(
        &registry,
        &mut track,
        &mut source,
        &mut answers,
        CallRequest::lent("gi.far.set", &near),
    )?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(source.arguments(&answer), Some(&canonical(&near)?[..]));
    Ok(())
}

#[test]
fn a_typed_argument_out_of_its_range_is_refused() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let wide = DragArgs {
        x: 2.0e6,
        ..drag(1)
    };
    let before = track.world.value;
    for request in [
        CallRequest::lent("gi.view.set", &wide),
        CallRequest::value("gi.view.set", Box::new(wide.clone())),
    ] {
        let refused = lent_call(&registry, &mut track, &mut source, &mut answers, request)?;
        assert_eq!(
            refused.error_code(),
            Some(codes::INVALID_ARGUMENTS),
            "{refused:?}"
        );
        // The field and its range, as for arguments read from JSON.
        let json = refused.to_json(&registry);
        assert!(json.contains("/x"), "{json}");
        assert!(json.contains("1000000"), "{json}");
        source.give_back(refused);
    }
    assert_eq!(track.world.value, before);
    Ok(())
}

#[test]
fn args_written_in_place_equal_the_canonical_copy() -> Outcome {
    // Every kind an argument can take has its field: the kinds held name every field.
    let desc = desc!(KindsArgs);
    let kinds = desc
        .fields
        .iter()
        .flat_map(|field| [field.value_kind, field.item_kind])
        .map(field_of_kind)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(kinds.len(), 18, "a kind without its field: {kinds:?}");
    let registry = local_registry(&local_settings(SMALL_RING * 8, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let args = KindsArgs {
        on: true,
        count: -3,
        ratio: 0.1,
        label: String::from("quote \" and \u{e9}"),
        name: Some(intern("world.kind")?),
        stable: StableId::from_bits(7),
        target: RawHandle::new(3, NonZeroU32::MIN),
        position: WorldPosition::from_array([1.5, -2.25, 1.0e12]),
        inner: KindsInner { depth: 9 },
        items: vec![1, 2, 65_535],
        maybe: Some(4),
        follow: KindsLink { weight: 0.5 },
        asset: AssetId::from_bits(11),
        rate: Rate::whole(60),
        start: Timecode {
            hours: 1,
            minutes: 2,
            seconds: 3,
            frames: 4,
        },
        format: TimecodeFormat {
            rate: Rate::whole(30),
            drop_frame: false,
        },
        cell: CellCoords::default(),
        title: String::from("menu.quit"),
    };
    // At the start of the ring, then past it, the envelope given back between them.
    for round in 0..3 {
        let answer = lent_call(
            &registry,
            &mut track,
            &mut source,
            &mut answers,
            CallRequest::lent("gi.kinds.set", &args),
        )?;
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(
            source.arguments(&answer),
            Some(&canonical(&args)?[..]),
            "round {round}"
        );
        source.give_back(answer);
    }
    Ok(())
}

#[test]
fn the_ring_turns_and_every_kept_entry_reads_back() -> Outcome {
    let mut log = crate::endpoint::ArgsLog::default();
    log.make_whole_at(SMALL_RING);
    let mut written = Vec::new();
    let mut total = 0;
    let mut round: i32 = 0;
    // Three turns of calls of sizes that do not divide the ring.
    while total < 3 * SMALL_RING {
        let args = DragArgs {
            label: "l".repeat(usize::try_from(round % 23)?),
            ..drag(round)
        };
        let reference = log.write_with(SMALL_RING, &args);
        let bytes = canonical(&args)?;
        assert_eq!(u64::from(reference.len), u64::try_from(bytes.len())?);
        total = reference.at + u64::from(reference.len);
        written.push((reference, bytes));
        round += 1;
        for (kept, bytes) in &written {
            let still = total - kept.at <= SMALL_RING;
            let read = log.read(*kept);
            if still {
                assert_eq!(read, Some(&bytes[..]), "round {round}");
            } else {
                assert_eq!(read, None, "round {round}");
            }
        }
    }
    Ok(())
}

#[test]
fn an_argument_past_the_ring_leaves_the_old_entries_whole() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let mut kept = Vec::new();
    for round in 0..10 {
        let args = drag(round);
        let answer = lent_call(
            &registry,
            &mut track,
            &mut source,
            &mut answers,
            CallRequest::lent("gi.view.set", &args),
        )?;
        kept.push((answer, canonical(&args)?));
    }
    let wide = DragArgs {
        label: "w".repeat(usize::try_from(SMALL_RING)?),
        ..drag(1)
    };
    let before = track.world.value;
    let answer = lent_call(
        &registry,
        &mut track,
        &mut source,
        &mut answers,
        CallRequest::lent("gi.view.set", &wide),
    )?;
    // Applied, not kept, and nothing written over the entries kept.
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(track.world.value, before + 1);
    assert_eq!(source.arguments(&answer), None);
    for (answer, bytes) in &kept {
        assert_eq!(source.arguments(answer), Some(&bytes[..]));
    }
    Ok(())
}

#[test]
fn a_reused_envelope_carries_nothing_of_its_last_call() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let refused = MarkArgs {
        which: 0,
        value: -1,
    };
    let answer = lent_call(
        &registry,
        &mut track,
        &mut source,
        &mut answers,
        CallRequest::lent("gi.mark.set", &refused).key("mark-1"),
    )?;
    assert_eq!(
        answer.error_code(),
        Some(codes::INVALID_STATE),
        "{answer:?}"
    );
    assert!(!answer.warnings.codes().is_empty());
    assert!(answer.request_key.is_some());
    source.give_back(answer);
    let applied = MarkArgs { which: 0, value: 3 };
    let answer = lent_call(
        &registry,
        &mut track,
        &mut source,
        &mut answers,
        CallRequest::lent("gi.mark.set", &applied),
    )?;
    assert_eq!(source.reserve_counts().hits, 1);
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert!(answer.error.is_none());
    assert!(answer.warnings.codes().is_empty());
    assert_eq!(answer.warnings.dropped(), 0);
    assert!(answer.request_key.is_none());
    assert_eq!(
        answer.result_as::<MarkResult>(),
        Some(&MarkResult {
            first: 3,
            second: 0
        })
    );
    Ok(())
}

#[test]
fn a_reused_result_starts_from_its_default() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    for (round, which) in (0..6).zip([0, 1].into_iter().cycle()) {
        let args = MarkArgs {
            which,
            value: round + 1,
        };
        let answer = lent_call(
            &registry,
            &mut track,
            &mut source,
            &mut answers,
            CallRequest::lent("gi.mark.set", &args),
        )?;
        let expected = if which == 0 {
            MarkResult {
                first: round + 1,
                second: 0,
            }
        } else {
            MarkResult {
                first: 0,
                second: round + 1,
            }
        };
        assert_eq!(
            answer.result_as::<MarkResult>(),
            Some(&expected),
            "round {round}"
        );
        source.give_back(answer);
    }
    assert_eq!(source.reserve_counts().hits, 5);
    Ok(())
}

#[test]
fn a_reserve_of_zero_keeps_today_s_path() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING * 8, 0))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    for round in 0..4 {
        let args = drag(round);
        let ticket = registry.call(&mut source, CallRequest::lent("gi.view.set", &args));
        let CallTicket::Queued(invocation) = ticket else {
            return Err("queued for the boundary".into());
        };
        track.step(&registry);
        let answer = answer_to(&mut answers, &registry, invocation)?;
        // Nothing kept: an envelope without boxes, a new one at each call.
        assert!(answer.kept.is_none());
        source.give_back(answer);
    }
    let counts = source.reserve_counts();
    assert_eq!((counts.kept, counts.hits, counts.misses), (0, 0, 0));
    assert_eq!(counts.dropped, 4);
    // Its ring grew only as far as it was written, as a source that keeps nothing.
    assert!(source.args_log_bytes() < usize::try_from(SMALL_RING * 8)?);
    Ok(())
}

#[test]
fn a_full_reserve_drops_and_counts() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 2))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let mut calls = Vec::new();
    for round in 0..3 {
        let args = drag(round);
        match registry.call(&mut source, CallRequest::lent("gi.view.set", &args)) {
            CallTicket::Queued(invocation) => calls.push(invocation),
            CallTicket::Ready(envelope) => return Err(format!("{envelope:?}").into()),
        }
    }
    track.step(&registry);
    for invocation in calls {
        let answer = answer_to(&mut answers, &registry, invocation)?;
        source.give_back(answer);
    }
    let counts = source.reserve_counts();
    assert_eq!((counts.kept, counts.dropped), (2, 1));
    Ok(())
}

#[test]
fn an_envelope_of_another_source_is_dropped() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut first = keeping_source(&registry);
    let mut second = CallSource::interface(2);
    second.reserve_envelopes(&registry);
    let mut answers = KeptAnswers::default();
    let args = drag(1);
    let answer = lent_call(
        &registry,
        &mut track,
        &mut first,
        &mut answers,
        CallRequest::lent("gi.view.set", &args),
    )?;
    second.give_back(answer);
    let counts = second.reserve_counts();
    assert_eq!((counts.kept, counts.dropped), (0, 1));
    // Its next call never takes it: its envelope is its own.
    let answer = lent_call(
        &registry,
        &mut track,
        &mut second,
        &mut answers,
        CallRequest::lent("gi.view.set", &args),
    )?;
    assert_eq!(answer.invocation.source, second.id());
    assert_eq!(second.reserve_counts().hits, 0);
    Ok(())
}

#[test]
fn export_script_replays_a_gesture_written_in_place() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING * 64, 8))?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let mut args = drag(0);
    for round in 0..100 {
        args.steps = round % 7 - 3;
        args.x = f64::from(round) / 3.0;
        let answer = lent_call(
            &registry,
            &mut track,
            &mut source,
            &mut answers,
            CallRequest::lent("gi.view.set", &args),
        )?;
        source.give_back(answer);
    }
    let reached = track.world.value;
    assert!(source.reserve_counts().hits >= 99);
    let script = registry
        .call(
            &mut source,
            CallRequest::json("session.export_script", "{}"),
        )
        .ready()
        .and_then(|envelope| {
            envelope
                .result_as::<crate::scripts::ExportResult>()
                .map(|result| result.script.clone())
        })
        .ok_or("a script")?;
    track.world.value = 0;
    let replay = serde_json::json!({"script": script, "timing": "asap"}).to_string();
    let pending = registry
        .call(&mut source, CallRequest::json("script.run", &replay))
        .ready()
        .ok_or("now")?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    let (report, _) =
        super::lot::run_until_answered(&registry, &runner, &mut track, pending.invocation, 400);
    let report = report.ok_or("a report")?;
    let lines = report
        .result_as::<crate::scripts::ScriptReport>()
        .ok_or("the report")?;
    assert_eq!(lines.status, "done", "{report:?}");
    assert_eq!(lines.lines.len(), 100);
    assert_eq!(track.world.value, reached);
    Ok(())
}

// --- The reserve under several commands, and the paths that stop early ---------------------

/// One step of a gesture: `request` called, the boundary played, its answer read and given
/// back.
fn gesture_step(
    registry: &Registry,
    track: &mut Track,
    source: &mut CallSource,
    answers: &mut KeptAnswers,
    request: CallRequest<'_>,
) -> Outcome {
    let answer = lent_call(registry, track, source, answers, request)?;
    source.give_back(answer);
    Ok(())
}

#[test]
fn several_commands_up_to_the_reserve_allocate_nothing_once_warm() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING * 8, 4))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let mut drag_args = drag(1);
    let mut mark = MarkArgs { which: 0, value: 1 };
    let mut far = FarArgs { far: 1.0 };
    let mut kinds = KindsArgs::default();
    // Two commands in turn, then four, as many as the reserve.
    for (commands, rounds) in [(2, 200), (4, 400)] {
        for round in 0..rounds {
            drag_args.steps = round % 3;
            mark.value = i64::from(round % 100);
            far.far = f64::from(round);
            kinds.count = round % 5;
            let mut step = Ok(());
            let counted = allocation_counter::measure(|| {
                let request = match round % commands {
                    0 => CallRequest::lent("gi.view.set", &drag_args),
                    1 => CallRequest::lent("gi.mark.set", &mark),
                    2 => CallRequest::lent("gi.far.set", &far),
                    _ => CallRequest::lent("gi.kinds.set", &kinds),
                };
                step = gesture_step(&registry, &mut track, &mut source, &mut answers, request);
            })
            .count_total;
            step?;
            if round >= 2 * commands {
                assert_eq!(counted, 0, "{commands} commands, round {round}");
            }
        }
    }
    let counts = source.reserve_counts();
    assert_eq!(counts.kept, 4, "{counts:?}");
    assert_eq!(counts.misses, 4, "{counts:?}");
    Ok(())
}

#[test]
fn a_full_reserve_gives_its_oldest_to_another_command() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 2))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let drag_args = drag(1);
    let mark = MarkArgs { which: 0, value: 1 };
    let far = FarArgs { far: 1.0 };
    // Kept in this order: the drag, then the mark; the reserve full.
    for request in [
        CallRequest::lent("gi.view.set", &drag_args),
        CallRequest::lent("gi.mark.set", &mark),
    ] {
        gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    }
    // A third command takes the oldest, the drag's: the mark's stays for its next call.
    let request = CallRequest::lent("gi.far.set", &far);
    gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    let before = source.reserve_counts();
    let request = CallRequest::lent("gi.mark.set", &mark);
    gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    assert_eq!(source.reserve_counts().hits, before.hits + 1);
    Ok(())
}

#[test]
fn an_unknown_name_takes_no_kept_envelope() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 1))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let drag_args = drag(1);
    let request = CallRequest::lent("gi.view.set", &drag_args);
    gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    let misses = source.reserve_counts().misses;
    let refused = registry
        .call(&mut source, CallRequest::lent("gi.nothing.set", &drag_args))
        .ready()
        .ok_or("refused at once")?;
    assert_eq!(refused.error_code(), Some(codes::UNKNOWN_COMMAND));
    let counts = source.reserve_counts();
    assert_eq!(counts.kept, 1, "{counts:?}");
    // A miss, counted as the reserve says it.
    assert_eq!(counts.misses, misses + 1, "{counts:?}");
    let before = counts.hits;
    let request = CallRequest::lent("gi.view.set", &drag_args);
    gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    assert_eq!(source.reserve_counts().hits, before + 1);
    Ok(())
}

#[test]
fn reserve_envelopes_makes_the_ring_whole_ahead() -> Outcome {
    let ring = SMALL_RING * 8;
    let registry = local_registry(&local_settings(ring, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let mut answers = KeptAnswers::default();
    let args = drag(3);
    // A call before the reserve: the ring grows only as far as it is written.
    let answer = lent_call(
        &registry,
        &mut track,
        &mut source,
        &mut answers,
        CallRequest::lent("gi.view.set", &args),
    )?;
    assert!(source.args_log_bytes() < usize::try_from(ring)?);
    // The reserve made: the ring whole before any call, what it held still read.
    source.reserve_envelopes(&registry);
    assert_eq!(source.args_log_bytes(), usize::try_from(ring)?);
    assert_eq!(source.arguments(&answer), Some(&canonical(&args)?[..]));
    Ok(())
}

#[test]
fn a_kept_box_that_takes_no_copy_gives_way_to_a_new_one() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let args = drag(2);
    let mut answer = lent_call(
        &registry,
        &mut track,
        &mut source,
        &mut answers,
        CallRequest::lent("gi.view.set", &args),
    )?;
    // A box of another type kept for the drag: the next copy into it fails.
    answer.args = Some(Box::new(MarkArgs::default()));
    source.give_back(answer);
    let answer = lent_call(
        &registry,
        &mut track,
        &mut source,
        &mut answers,
        CallRequest::lent("gi.view.set", &args),
    )?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(source.reserve_counts().hits, 1);
    Ok(())
}

#[test]
fn a_call_joined_by_its_key_gives_its_envelope_back() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    source.follow_request_key_settings();
    let mark = MarkArgs { which: 0, value: 1 };
    let first = match registry.call(
        &mut source,
        CallRequest::lent("gi.mark.set", &mark).key("mark-1"),
    ) {
        CallTicket::Queued(invocation) => invocation,
        CallTicket::Ready(envelope) => return Err(format!("{envelope:?}").into()),
    };
    let again = registry.call(
        &mut source,
        CallRequest::lent("gi.mark.set", &mark).key("mark-1"),
    );
    assert!(matches!(again, CallTicket::Queued(joined) if joined == first));
    // The envelope the joined call did not use waits in the reserve.
    assert_eq!(source.reserve_counts().kept, 1);
    Ok(())
}

#[test]
fn a_call_refused_after_its_arguments_keeps_their_box() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    source.follow_request_key_settings();
    let mut answers = KeptAnswers::default();
    let args = drag(1);
    // Two drags: the second makes the last box its envelope keeps, the default of its result.
    for _ in 0..2 {
        let request = CallRequest::lent("gi.view.set", &args);
        gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    }
    // The key held by a call of another command: the drag is refused once its arguments are
    // copied, and their box stays with its envelope.
    let mark = MarkArgs { which: 0, value: 1 };
    let CallTicket::Queued(held) = registry.call(
        &mut source,
        CallRequest::lent("gi.mark.set", &mark).key("shared"),
    ) else {
        return Err("the held call runs".into());
    };
    let refused = registry
        .call(
            &mut source,
            CallRequest::lent("gi.view.set", &args).key("shared"),
        )
        .ready()
        .ok_or("refused at once")?;
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    assert_eq!(source.reserve_counts().hits, 2);
    assert!(
        refused
            .kept
            .as_ref()
            .is_some_and(|boxes| boxes.args.is_some()),
        "{refused:?}"
    );
    // Given back, it serves the next drag without an allocation, the held call answered first.
    source.give_back(refused);
    track.step(&registry);
    answer_to(&mut answers, &registry, held)?;
    let mut step = Ok(());
    let counted = allocation_counter::measure(|| {
        let request = CallRequest::lent("gi.view.set", &args);
        step = gesture_step(&registry, &mut track, &mut source, &mut answers, request);
    })
    .count_total;
    step?;
    assert_eq!(counted, 0);
    Ok(())
}

#[test]
fn a_call_refused_before_its_name_is_checked_keeps_its_command() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let args = drag(1);
    let request = CallRequest::lent("gi.view.set", &args);
    gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    // An empty key is refused before any step of the gate: the envelope keeps its command.
    let refused = registry
        .call(&mut source, CallRequest::lent("gi.view.set", &args).key(""))
        .ready()
        .ok_or("refused at once")?;
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    source.give_back(refused);
    let before = source.reserve_counts().hits;
    let request = CallRequest::lent("gi.view.set", &args);
    gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    assert_eq!(source.reserve_counts().hits, before + 1);
    Ok(())
}

#[test]
fn a_full_reserve_keeps_the_envelopes_given_back_last() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 2))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    let mut answers = KeptAnswers::default();
    let drag_args = drag(1);
    let mark = MarkArgs { which: 0, value: 1 };
    let far = FarArgs { far: 1.0 };
    // Three calls in flight, given back in this order: the drag, the mark, the distance.
    let mut calls = Vec::new();
    for request in [
        CallRequest::lent("gi.view.set", &drag_args),
        CallRequest::lent("gi.mark.set", &mark),
        CallRequest::lent("gi.far.set", &far),
    ] {
        match registry.call(&mut source, request) {
            CallTicket::Queued(invocation) => calls.push(invocation),
            CallTicket::Ready(envelope) => return Err(format!("{envelope:?}").into()),
        }
    }
    track.step(&registry);
    for invocation in calls {
        let answer = answer_to(&mut answers, &registry, invocation)?;
        source.give_back(answer);
    }
    // Full at the third: the oldest, the drag's, went; the last two stay.
    let counts = source.reserve_counts();
    assert_eq!((counts.kept, counts.dropped), (2, 1), "{counts:?}");
    for request in [
        CallRequest::lent("gi.far.set", &far),
        CallRequest::lent("gi.mark.set", &mark),
    ] {
        let before = source.reserve_counts().hits;
        gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
        assert_eq!(source.reserve_counts().hits, before + 1);
    }
    // A reserve made smaller keeps its most recent envelope: the mark's, given back last.
    let smaller = local_registry(&local_settings(SMALL_RING, 1))?;
    source.reserve_envelopes(&smaller);
    assert_eq!(source.reserve_counts().kept, 1);
    let before = source.reserve_counts().hits;
    let request = CallRequest::lent("gi.mark.set", &mark);
    gesture_step(&registry, &mut track, &mut source, &mut answers, request)?;
    assert_eq!(source.reserve_counts().hits, before + 1);
    Ok(())
}

/// Four lists of lists: twenty bytes of a path, each index of a list of any count taking five.
type FourLists = Vec<Vec<Vec<Vec<u8>>>>;

/// Arguments whose paths do not fit a field path: seven lists of lists.
#[crate::command_args]
#[reflect(name = "gi.deep_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeepArgs {
    /// Lists, seven deep: each index of a list of any count takes five bytes of a path.
    pub lists: Vec<Vec<Vec<FourLists>>>,
}

static GI_DEEP: CommandDecl = CommandDecl::new(
    "gi.deep.set",
    "Take arguments deeper than a path reaches.",
    desc!(DeepArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(world_nothing),
)
.examples(&[Example {
    args: "{}",
    result: None,
}])
.plan(plan);

static DEEP_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_DEEP],
    topics: &[],
};

#[test]
fn arguments_whose_paths_do_not_fit_are_refused_at_the_freeze() {
    let refused = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&DEEP_SET).map(|_| ())
    });
    let error = refused.err();
    assert_eq!(
        error.as_ref().map(|error| error.code()),
        Some(codes::DECLARATION_INVALID),
        "{error:?}"
    );
}

#[test]
fn arguments_without_bounds_are_not_walked() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let bounded = |name: &str| {
        registry
            .find(name)
            .map(|id| registry.commands[id.index()].args_bounded)
    };
    // Ranges, floats: walked. No field at all: nothing to walk.
    assert_eq!(bounded("gi.view.set"), Some(true));
    assert_eq!(bounded("gi.far.set"), Some(true));
    assert_eq!(bounded("demo.get"), Some(false));
    // At the gate: a call of arguments without bounds walks nothing, one with bounds walks
    // them once.
    let walks = || crate::gate::ARGS_WALKS.with(core::cell::Cell::get);
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    // Accepted: queued for the boundary, or answered without an error.
    let accepted = |ticket: CallTicket| match ticket {
        CallTicket::Queued(_) => Ok(()),
        CallTicket::Ready(envelope) if envelope.error.is_none() => Ok(()),
        CallTicket::Ready(envelope) => Err(format!("{envelope:?}")),
    };
    let nothing = crate::commands::NoArgs::default();
    let before = walks();
    accepted(registry.call(&mut source, CallRequest::lent("demo.get", &nothing)))?;
    assert_eq!(walks(), before);
    let args = drag(1);
    accepted(registry.call(&mut source, CallRequest::lent("gi.view.set", &args)))?;
    assert_eq!(walks(), before + 1);
    Ok(())
}

#[test]
fn a_source_that_gives_nothing_back_never_reads_the_reserve_setting() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut answers = KeptAnswers::default();
    let reads = || crate::endpoint::RESERVE_READS.with(core::cell::Cell::get);
    let args = drag(1);
    // A source that gives nothing back: one word read per call, its reserve never made.
    let mut passing = interface();
    let before = reads();
    for _ in 0..4 {
        lent_call(
            &registry,
            &mut track,
            &mut passing,
            &mut answers,
            CallRequest::lent("gi.view.set", &args),
        )?;
    }
    assert_eq!(reads(), before);
    // Once it gives one back, the next call reads the setting and makes the reserve at it:
    // the calls after take their envelope from it.
    let answer = lent_call(
        &registry,
        &mut track,
        &mut passing,
        &mut answers,
        CallRequest::lent("gi.view.set", &args),
    )?;
    passing.give_back(answer);
    let before = reads();
    for _ in 0..4 {
        gesture_step(
            &registry,
            &mut track,
            &mut passing,
            &mut answers,
            CallRequest::lent("gi.view.set", &args),
        )?;
    }
    assert_eq!(reads(), before + 4);
    assert_eq!(passing.reserve_counts().hits, 4);
    Ok(())
}

#[test]
fn a_call_answered_by_its_key_copies_nothing() -> Outcome {
    let registry = local_registry(&local_settings(SMALL_RING, 8))?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = keeping_source(&registry);
    source.follow_request_key_settings();
    let copies = || crate::gate::ARGS_COPIES.with(core::cell::Cell::get);
    let mark = MarkArgs { which: 0, value: 1 };
    let before = copies();
    let CallTicket::Queued(first) = registry.call(
        &mut source,
        CallRequest::lent("gi.mark.set", &mark).key("mark-1"),
    ) else {
        return Err("the first call runs".into());
    };
    assert_eq!(copies(), before + 1);
    // Called again under its key: joined to the first, its arguments checked, never copied.
    let again = registry.call(
        &mut source,
        CallRequest::lent("gi.mark.set", &mark).key("mark-1"),
    );
    assert!(matches!(again, CallTicket::Queued(joined) if joined == first));
    assert_eq!(copies(), before + 1);
    // Its arguments are still checked first: out of their range, refused as before.
    let wrong = MarkArgs {
        which: 0,
        value: 5000,
    };
    let refused = registry
        .call(
            &mut source,
            CallRequest::lent("gi.mark.set", &wrong).key("mark-1"),
        )
        .ready()
        .ok_or("refused at once")?;
    assert_eq!(refused.error_code(), Some(codes::INVALID_ARGUMENTS));
    assert_eq!(copies(), before + 1);
    Ok(())
}

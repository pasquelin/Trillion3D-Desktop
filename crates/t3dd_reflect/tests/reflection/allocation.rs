//! A write of a scalar through the reflection allocates nothing (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.14
//! and §12): by path, by the reader, and the checks and walks around it; and a reader whose
//! stacks are lent from one value to the next allocates nothing of its own (`004-monde-entites-et-composants` 17.1).
//! Counted on this thread only, so the other tests running meanwhile do not count.

use core::fmt;
use core::sync::atomic::{AtomicUsize, Ordering};
use t3dd_base::test_support::allocations_of;

use t3dd_base::FieldPath;
use t3dd_reflect::{
    FieldDesc, NameRule, ReaderStacks, Reflect, ReflectError, ReflectReader, Reflected, TextSpan,
    TypeDesc, UnknownFields, UnknownSink, ValueEvent as E, ValueKind, ValueVisitor, VariantDesc,
    boxed_default, check_bounds, check_fields_bounds, copy_value, resolve, resolve_mut,
    visit_composite, write_path_names,
};

use crate::Outcome;
use crate::kinds::kinds_sample;
use crate::reader::{path, spawn_events, spawn_expected};
use crate::refusals::{NTSC_EVENTS, one_field};
use crate::types::{Cue, Labelled, SPAWN_FIELDS, Shape, Spawn};

#[test]
fn every_field_checked_allocates_nothing() {
    let spawn = spawn_expected();
    let mut fast = spawn_expected();
    fast.speed = 11.0;
    let mut checked = (false, false);
    let counted = allocations_of!(|| {
        checked = (
            check_fields_bounds(&spawn).is_ok(),
            check_fields_bounds(&fast).is_err(),
        );
    });
    assert_eq!(checked, (true, true));
    assert_eq!(counted, 0);
}

#[test]
fn a_scalar_written_by_path_allocates_nothing() -> Outcome {
    let mut spawn = spawn_expected();
    let paths: [(FieldPath, &dyn Reflect); 4] = [
        (path(&[0])?, &7u32),
        (path(&[11, 1, 0])?, &9u16),
        (path(&[6, 1, 0])?, &3.5f32),
        (path(&[7, 2])?, &4.0f32),
    ];
    let mut failures = 0;
    let counted = allocations_of!(|| {
        for (at, value) in &paths {
            let written = resolve_mut(&mut spawn, at).and_then(|target| target.set_from(*value));
            failures += usize::from(written.is_err());
        }
    });
    assert_eq!((counted, failures), (0, 0));
    assert_eq!(spawn.count, 7);
    assert_eq!(spawn.items[1].count, 9);
    assert_eq!(spawn.scale.z, 4.0);
    Ok(())
}

#[test]
fn the_reader_writes_a_scalar_without_allocating() {
    let mut count = 0u32;
    let mut failures = 0;
    let counted = allocations_of!(|| {
        let mut reader = ReflectReader::new(&mut count, UnknownFields::Refuse, NameRule::Intern);
        failures += usize::from(reader.push(E::Int(42), TextSpan::NONE).is_err());
        failures += usize::from(reader.finish().is_err());
    });
    assert_eq!((counted, failures, count), (0, 0, 42));
}

/// A walk that keeps nothing.
struct Count(usize);

impl ValueVisitor for Count {
    fn begin_composite(&mut self, _desc: &'static t3dd_reflect::TypeDesc) {}
    fn variant(&mut self, _variant: &'static t3dd_reflect::VariantDesc, _rank: usize) {}
    fn field(&mut self, _field: &'static t3dd_reflect::FieldDesc, _rank: usize) {
        self.0 += 1;
    }
    fn end_composite(&mut self) {}
    fn begin_list(&mut self, _count: usize) {}
    fn end_list(&mut self) {}
    fn none(&mut self) {}
    fn bool(&mut self, _value: bool) {}
    fn signed(&mut self, _value: i64, _bits: u8) {}
    fn unsigned(&mut self, _value: u64, _bits: u8) {}
    fn float(&mut self, _value: f64, _bits: u8) {}
    fn text(&mut self, _value: &str) {}
    fn name(&mut self, _value: &str) {}
    fn stable_id(&mut self, _value: t3dd_base::StableId) {}
    fn entity(&mut self, _value: t3dd_base::RawHandle) {}
    fn world_position(&mut self, _value: [f64; 3]) {}
    fn asset_ref(&mut self, _value: t3dd_base::AssetId) {}
    fn rate(&mut self, _value: t3dd_base::Rate) {}
    fn timecode(
        &mut self,
        _value: t3dd_base::Timecode,
        _format: Option<t3dd_base::TimecodeFormat>,
    ) {
    }
    fn cell_key(&mut self, _value: t3dd_reflect::CellCoords) {}
    fn text_key(&mut self, _value: &str) {}
}

/// Writes nowhere.
struct Nowhere;

impl fmt::Write for Nowhere {
    fn write_str(&mut self, _text: &str) -> fmt::Result {
        Ok(())
    }
}

#[test]
fn walks_checks_and_names_allocate_nothing() -> Outcome {
    let spawn = spawn_expected();
    let kinds = kinds_sample()?;
    let deep = path(&[6, 1, 0])?;
    let whole = FieldDesc::of::<Spawn>("spawn");
    let mut walked = Count(0);
    let mut failures = 0;
    let counted = allocations_of!(|| {
        spawn.visit(&mut walked);
        kinds.visit(&mut walked);
        failures += usize::from(check_bounds(&SPAWN_FIELDS[0], &spawn.count).is_err());
        failures += usize::from(check_bounds(&SPAWN_FIELDS[1], &spawn.label).is_err());
        // A whole composite: every field inside against its own bounds, patterns included.
        failures += usize::from(check_bounds(&whole, &spawn).is_err());
        failures += usize::from(resolve(&spawn, &deep).is_err());
        failures += usize::from(write_path_names(Spawn::TYPE_DESC, &deep, &mut Nowhere).is_err());
    });
    assert_eq!((counted, failures), (0, 0));
    assert!(walked.0 > SPAWN_FIELDS.len());
    Ok(())
}

/// A list of floats that counts the steps taken into it: what the reader costs per item,
/// counted rather than timed.
struct Counted {
    steps: AtomicUsize,
    list: Vec<f32>,
}

const COUNTED_FIELDS: &[FieldDesc] = &[FieldDesc::of::<Vec<f32>>("list")];

impl Reflected for Counted {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.counted",
        1,
        COUNTED_FIELDS,
        None,
    );
}

impl Reflect for Counted {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        self.steps.fetch_add(1, Ordering::Relaxed);
        (index == 0).then_some(&self.list as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        self.steps.fetch_add(1, Ordering::Relaxed);
        (index == 0).then_some(&mut self.list as &mut dyn Reflect)
    }

    fn set_from(&mut self, _other: &dyn Reflect) -> Result<(), ReflectError> {
        Err(ReflectError::TypeMismatch)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

/// Reads `count` floats into the list of a `Counted`: the steps taken into it, the
/// allocations, the list.
fn read_floats(count: usize) -> (usize, u64, Vec<f32>) {
    let mut counted = Counted {
        steps: AtomicUsize::new(0),
        list: Vec::new(),
    };
    let mut failures = 0;
    let allocated = allocations_of!(|| {
        let mut reader = ReflectReader::new(&mut counted, UnknownFields::Refuse, NameRule::Intern);
        for event in [E::TableStart, E::Key("list"), E::ListStart] {
            failures += usize::from(reader.push(event, TextSpan::NONE).is_err());
        }
        for at in 0..count {
            let value = f64::from(u16::try_from(at % 1000).unwrap_or(0));
            failures += usize::from(reader.push(E::Float(value), TextSpan::NONE).is_err());
        }
        for event in [E::ListEnd, E::TableEnd] {
            failures += usize::from(reader.push(event, TextSpan::NONE).is_err());
        }
        failures += usize::from(reader.finish().is_err());
    });
    assert_eq!(failures, 0);
    (counted.steps.into_inner(), allocated, counted.list)
}

#[test]
fn a_long_list_is_read_in_linear_work() {
    const SHORT: usize = 10_000;
    const LONG: usize = 100_000;
    let (short_steps, _, _) = read_floats(SHORT);
    let (long_steps, allocated, list) = read_floats(LONG);
    assert_eq!(list.len(), LONG);
    assert_eq!(list[LONG - 1], 999.0);
    // One step into the value per item, and a few for the list itself: the same cost for
    // every item, whatever the length.
    assert!(
        short_steps <= SHORT + 8,
        "{short_steps} steps for {SHORT} items"
    );
    assert!(
        long_steps <= LONG + 8,
        "{long_steps} steps for {LONG} items"
    );
    assert_eq!(long_steps.abs_diff(LONG), short_steps.abs_diff(SHORT));
    // Each item is made from the value read, unboxed: only the list grows, by doubling,
    // and the frames of the reader once.
    let doublings = u64::from(usize::BITS - LONG.leading_zeros());
    assert!(allocated <= doublings + 6, "{allocated} allocations");
}

/// Reads `N` shapes, each one changing its variant from a circle to a segment: the
/// allocations it makes.
fn read_shapes<const N: usize>() -> u64 {
    let mut shapes: [Shape; N] = core::array::from_fn(|_| Shape::Circle(1.0));
    let mut failures = 0;
    let allocated = allocations_of!(|| {
        let mut reader = ReflectReader::new(&mut shapes, UnknownFields::Refuse, NameRule::Intern);
        failures += usize::from(reader.push(E::ListStart, TextSpan::NONE).is_err());
        for _ in 0..N {
            for event in [
                E::TableStart,
                E::Key("segment"),
                E::ListStart,
                E::Float(1.0),
                E::Float(2.0),
                E::ListEnd,
                E::TableEnd,
            ] {
                failures += usize::from(reader.push(event, TextSpan::NONE).is_err());
            }
        }
        failures += usize::from(reader.push(E::ListEnd, TextSpan::NONE).is_err());
        failures += usize::from(reader.finish().is_err());
    });
    assert_eq!(failures, 0);
    assert!(
        shapes
            .iter()
            .all(|shape| *shape == Shape::Segment(1.0, 2.0))
    );
    allocated
}

/// A sink of unknown fields that counts them and keeps nothing.
struct Forget(usize);

impl UnknownSink for Forget {
    fn keep(&mut self, _path: &FieldPath, _name: &str, _value_span: TextSpan) {
        self.0 += 1;
    }
}

/// The events of a whole `Spawn`, an unknown field among them, whose texts the value read
/// into holds already: what a loader reads component after component. Its lists of tags and
/// of items are empty: a text added to a list is a text the list owns, made for it, and an
/// item written by hand is made from the boxed starting value of its type; what they cost
/// is the value's, not the reader's.
fn component_events() -> Vec<E<'static>> {
    let mut events = spawn_events();
    events.retain(|event| !matches!(event, E::Text("a" | "b")));
    // The items lie between the start of their list and the two ends that close the value.
    let items = events
        .iter()
        .position(|event| *event == E::Key("items"))
        .map_or(events.len(), |at| at + 2);
    let end = events.len().saturating_sub(2).max(items);
    events.drain(items..end);
    events.splice(1..1, [E::Key("colour"), E::Text("red")]);
    events
}

/// Reads `events` into `target` in `stacks`, unknown fields kept: the failures, an unknown
/// field more or fewer than `unknown` counted as one.
fn read_reusing(
    target: &mut dyn Reflect,
    events: &[E<'_>],
    stacks: &mut ReaderStacks,
    unknown: usize,
) -> usize {
    let mut forget = Forget(0);
    let mut reader = ReflectReader::reusing(
        target,
        UnknownFields::Keep(&mut forget),
        NameRule::Intern,
        stacks,
    );
    let mut failures = 0;
    for event in events {
        failures += usize::from(reader.push(*event, TextSpan::NONE).is_err());
    }
    failures += usize::from(reader.finish().is_err());
    failures + usize::from(forget.0 != unknown)
}

/// `events` of a `Spawn`, its shape given by `shape` instead.
fn with_shape(events: &[E<'static>], shape: &[E<'static>]) -> Vec<E<'static>> {
    let mut changed = events.to_vec();
    if let Some(at) = changed.iter().position(|event| *event == E::Key("shape")) {
        // The sphere of `spawn_events`: a table of one key, whose value is a table of one
        // field, seven events.
        let end = (at + 8).min(changed.len());
        changed.splice(at + 1..end, shape.iter().copied());
    }
    changed
}

/// The shape of a segment, as events: changing a sphere into it copies the sphere first.
const SEGMENT: [E<'static>; 7] = [
    E::TableStart,
    E::Key("segment"),
    E::ListStart,
    E::Float(1.0),
    E::Float(2.0),
    E::ListEnd,
    E::TableEnd,
];

/// A value with a name, which the reading holds and interns at its end.
const LABELLED: [E<'static>; 6] = [
    E::TableStart,
    E::Key("count"),
    E::Int(1),
    E::Key("name"),
    E::Text("glow"),
    E::TableEnd,
];

/// A variant without data and a variant of one array: changing into the array keeps the
/// variant to put back, which covers the array, so that no copy of the array is made, nor
/// dropped.
#[derive(Clone, Debug, PartialEq, Default)]
enum Outline {
    #[default]
    Dot,
    Points([f32; 3]),
}

const POINTS_FIELDS: &[FieldDesc] = &[FieldDesc::of::<[f32; 3]>("0")];
const OUTLINE_VARIANTS: &[VariantDesc] = &[
    VariantDesc::unit("dot"),
    VariantDesc::with_ranked("points", POINTS_FIELDS),
];

impl Reflected for Outline {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
        core::any::TypeId::of::<Self>(),
        "test.outline",
        1,
        OUTLINE_VARIANTS,
        Some(boxed_default::<Outline>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for Outline {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match (self, index) {
            (Self::Points(points), 0) => Some(points),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match (self, index) {
            (Self::Points(points), 0) => Some(points),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        crate::types::set_by_clone(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }

    fn variant_rank(&self) -> Option<usize> {
        Some(match self {
            Self::Dot => 0,
            Self::Points(_) => 1,
        })
    }

    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        if self.variant_rank() == Some(rank) {
            return Ok(());
        }
        *self = match rank {
            0 => Self::Dot,
            1 => Self::Points([0.0; 3]),
            _ => return Err(ReflectError::NoSuchField),
        };
        Ok(())
    }
}

/// A recursive type whose list of children is bounded: a branch inside a branch opens two
/// copies of that list at once.
#[derive(Clone, Debug, PartialEq, Default)]
struct Branch {
    children: Vec<Branch>,
}

const BRANCH_FIELDS: &[FieldDesc] = &[FieldDesc::of::<Vec<Branch>>("children").with_length(0, 4)];

impl Reflected for Branch {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.branch",
        1,
        BRANCH_FIELDS,
        Some(boxed_default::<Branch>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for Branch {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        (index == 0).then_some(&self.children as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        (index == 0).then_some(&mut self.children as &mut dyn Reflect)
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

/// A branch inside a branch, as events: the list of the inner branch opens while the list
/// of the outer one is open. The inner one has no children: a child of it would be a list
/// the value read makes again each time, its own cost and not the reader's.
const BRANCHES: [E<'static>; 10] = [
    E::TableStart,
    E::Key("children"),
    E::ListStart,
    E::TableStart,
    E::Key("children"),
    E::ListStart,
    E::ListEnd,
    E::TableEnd,
    E::ListEnd,
    E::TableEnd,
];

/// The points of an outline, as events.
const POINTS: [E<'static>; 8] = [
    E::TableStart,
    E::Key("points"),
    E::ListStart,
    E::Float(1.0),
    E::Float(2.0),
    E::Float(3.0),
    E::ListEnd,
    E::TableEnd,
];

#[test]
fn a_reader_reused_from_value_to_value_allocates_nothing_of_its_own() {
    // `004-monde-entites-et-composants` 17.1: the stacks are kept from one value to the next, and
    // a loading allocates nothing per component once they have grown. The values alternate
    // a sphere and a segment, so that a variant is copied before it changes each time; each
    // is followed by a value with a name, held until its end, by an outline that changes
    // into its variant of one array and back, by a recursive branch, which opens two copies
    // of one type at once, and by two tuples read in place, one of them of a variant.
    const VALUES: usize = 100;
    let sphere = component_events();
    let segment = with_shape(&sphere, &SEGMENT);
    let mut spawn = Spawn::default();
    let mut labelled = Labelled::default();
    let mut outline = Outline::default();
    let mut branch = Branch::default();
    let mut cue = Cue::default();
    let mut stroke = Shape::Segment(0.0, 0.0);
    let dot = [E::Text("dot")];
    let midnight = [
        &[E::ListStart, E::Text("00:00:00;00")],
        &NTSC_EVENTS[..],
        &[E::ListEnd],
    ];
    let midnight = midnight.concat();
    let ends = [E::ListStart, E::Float(3.0), E::Float(4.0), E::ListEnd];
    let ends = one_field("segment", &ends);
    let mut stacks = ReaderStacks::keeping_at_most(usize::MAX);
    // The spawn read from `events`, then each of the other values: the failures met.
    let mut read_all = |events: &[E<'static>]| {
        read_reusing(&mut spawn, events, &mut stacks, 1)
            + read_reusing(&mut labelled, &LABELLED, &mut stacks, 0)
            + read_reusing(&mut outline, &POINTS, &mut stacks, 0)
            + read_reusing(&mut outline, &dot, &mut stacks, 0)
            + read_reusing(&mut branch, &BRANCHES, &mut stacks, 0)
            + read_reusing(&mut cue, &midnight, &mut stacks, 0)
            + read_reusing(&mut stroke, &ends, &mut stacks, 0)
    };
    let mut failures = 0;
    // The first values grow the stacks, make the copies of the array and of the shape, intern
    // the name, and give the values read their texts.
    for events in [&sphere, &segment] {
        failures += read_all(events);
    }
    let counted = allocations_of!(|| {
        for value in 0..VALUES {
            let events = if value % 2 == 0 { &sphere } else { &segment };
            failures += read_all(events);
        }
    });
    assert_eq!((counted, failures), (0, 0));
    let expected = Spawn {
        tags: Vec::new(),
        items: Vec::new(),
        shape: Shape::Segment(1.0, 2.0),
        ..spawn_expected()
    };
    assert_eq!(spawn, expected);
    assert_eq!(labelled.count, 1);
    assert_eq!(labelled.name.map(|name| name.text()), Some("glow"));
    assert_eq!(outline, Outline::Dot);
    assert_eq!(stroke, Shape::Segment(3.0, 4.0));
    assert_eq!(
        branch,
        Branch {
            children: vec![Branch::default()]
        }
    );
    // A reader with stacks of its own grows them for each value: what the reuse saves.
    let alone = allocations_of!(|| {
        let mut forget = Forget(0);
        let mut reader = ReflectReader::new(
            &mut spawn,
            UnknownFields::Keep(&mut forget),
            NameRule::Intern,
        );
        for event in &sphere {
            failures += usize::from(reader.push(*event, TextSpan::NONE).is_err());
        }
        failures += usize::from(reader.finish().is_err());
    });
    assert_eq!(failures, 0);
    assert!(alone > 0, "a reader alone allocated nothing");
}

#[test]
fn stacks_left_by_an_abandoned_value_serve_the_next() -> Outcome {
    // A value abandoned in the middle, its frames still open: the next reader of the same
    // stacks starts from them emptied, and the copies those frames held to put their value
    // back are kept for the next value of their type, which then allocates nothing.
    let sphere = component_events();
    let mut stacks = ReaderStacks::keeping_at_most(usize::MAX);
    let mut spawn = Spawn::default();
    assert_eq!(read_reusing(&mut spawn, &sphere, &mut stacks, 1), 0);
    // Abandoned while the sphere changes into a segment: the copy of the sphere is open.
    // Then abandoned inside the array of corners: the copy of the array is open.
    let abandoned: [&[E<'_>]; 2] = [
        &[
            E::TableStart,
            E::Key("shape"),
            E::TableStart,
            E::Key("segment"),
            E::ListStart,
            E::Float(1.0),
        ],
        &[E::TableStart, E::Key("corners"), E::ListStart, E::Int(1)],
    ];
    for events in abandoned {
        let mut reader = ReflectReader::reusing(
            &mut spawn,
            UnknownFields::Refuse,
            NameRule::Intern,
            &mut stacks,
        );
        for event in events {
            reader.push(*event, TextSpan::NONE)?;
        }
    }
    // The next value changes the segment left back into a sphere, and reads the array: both
    // copies come from the abandoned frames.
    let mut failures = 0;
    let counted = allocations_of!(|| {
        failures += read_reusing(&mut spawn, &sphere, &mut stacks, 1);
    });
    assert_eq!((counted, failures), (0, 0));
    let expected = Spawn {
        tags: Vec::new(),
        items: Vec::new(),
        ..spawn_expected()
    };
    assert_eq!(spawn, expected);
    // A whole value, its lists full, reads right after an abandoned one.
    let mut again = Spawn::default();
    {
        let mut reader = ReflectReader::reusing(
            &mut again,
            UnknownFields::Refuse,
            NameRule::Intern,
            &mut stacks,
        );
        for event in [E::TableStart, E::Key("items"), E::ListStart, E::TableStart] {
            reader.push(event, TextSpan::NONE)?;
        }
    }
    assert_eq!(read_reusing(&mut again, &spawn_events(), &mut stacks, 0), 0);
    assert_eq!(again, spawn_expected());
    Ok(())
}

#[test]
fn the_memory_kept_between_two_values_is_bounded() {
    const MOST: usize = 64 * 1024;
    let events = component_events();
    let mut stacks = ReaderStacks::keeping_at_most(MOST);
    let mut spawn = Spawn::default();
    // The second value finds a shape with data, and makes the copy that would put it back.
    for _ in 0..2 {
        assert_eq!(read_reusing(&mut spawn, &events, &mut stacks, 1), 0);
    }
    let usual = stacks.kept_bytes();
    assert!(usual > 0 && usual <= MOST, "{usual} bytes kept");
    // Under the limit, the next value allocates nothing and leaves as much.
    let mut failures = 0;
    let counted = allocations_of!(|| {
        failures += read_reusing(&mut spawn, &events, &mut stacks, 1);
    });
    assert_eq!((counted, failures), (0, 0));
    assert_eq!(stacks.kept_bytes(), usual);

    // A huge value read over: the copy that would put it back holds its text, and goes as
    // soon as the reading ends, whole or abandoned. The small memory of the others stays.
    for ends in [true, false] {
        let mut texts = vec!["n".repeat(4 * MOST)];
        let mut reader = ReflectReader::reusing(
            &mut texts,
            UnknownFields::Refuse,
            NameRule::Intern,
            &mut stacks,
        );
        let events: &[E<'_>] = if ends {
            &[E::ListStart, E::Text("a"), E::ListEnd]
        } else {
            &[E::ListStart, E::Text("a")]
        };
        for event in events {
            assert!(reader.push(*event, TextSpan::NONE).is_ok());
        }
        if ends {
            assert!(reader.finish().is_ok());
        } else {
            drop(reader);
        }
        let kept = stacks.kept_bytes();
        assert!((usual..=MOST).contains(&kept), "{kept} bytes kept");
    }
    let counted = allocations_of!(|| {
        failures += read_reusing(&mut spawn, &events, &mut stacks, 1);
    });
    assert_eq!((counted, failures), (0, 0));

    // At zero, nothing stays, and a value is read all the same.
    let mut none = ReaderStacks::keeping_at_most(0);
    assert_eq!(read_reusing(&mut spawn, &events, &mut none, 1), 0);
    assert_eq!(none.kept_bytes(), 0);
}

#[test]
fn a_variant_changed_again_and_again_copies_into_one_box() {
    // The copy that puts a variant back is made once per type and per reading, then reused:
    // eight shapes or sixty-four cost the same.
    assert_eq!(read_shapes::<8>(), read_shapes::<64>());
}

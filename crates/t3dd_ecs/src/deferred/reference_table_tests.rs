//! The table of the references of a freeze, and the bound of its walk (docs/design/ecs.md
//! amendment 34 points 12 and 13).

use t3dd_reflect::{ReflectError, Reflected};

use super::reference_table::{STACK_LOWEST, TABLE_WALKED, TABLES_MADE};
use super::values::{deepest_frames, map_entity_references};
use crate::entity::EntityHandle;
use crate::registry::error::EcsError;
use crate::test_support::{test_facts, test_world, types_of};
use crate::{
    BatchOrigin, Component, ComponentDecl, ComponentKey, ComponentSet, CreationBatch, EcsRules,
    ExtractMode, ExtractSelection, FrozenTypes, ReflectedValues, SystemId, TypeRegistry, World,
};

/// The handle of index `index`.
fn handle(index: u32) -> EntityHandle {
    EntityHandle::from_raw(t3dd_base::RawHandle::new(index, core::num::NonZeroU32::MIN))
}

/// A part several types share, without a reference.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.common")]
struct Common {
    first: u32,
    second: u32,
}

/// A type holding the common part only.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.plain")]
struct Plain {
    common: Common,
}

/// A type holding the common part and a reference.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.pointed")]
struct Pointed {
    common: Common,
    target: EntityHandle,
}

/// Where a reference may be held: in a variant.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.aim")]
enum Aim {
    #[default]
    Nowhere,
    Common(Common),
    At(EntityHandle),
}

/// References in every shape: plain, optional, in a list, in a variant, in a list of optional
/// variants; numbers beside them.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.mixed")]
struct Mixed {
    weights: Vec<f32>,
    maybe: Option<EntityHandle>,
    many: Vec<EntityHandle>,
    aim: Aim,
    aims: Vec<Option<Aim>>,
    count: u32,
}

/// A list of 1 000 numbers and a handle: the first value the measure of the point 12 places.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.listed")]
struct Listed {
    values: Vec<f32>,
    target: EntityHandle,
}

/// Ten fields, one a handle: the second value the measure of the point 12 places.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.wide")]
struct Wide {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    target: EntityHandle,
    f: u32,
    g: u32,
    h: u64,
    i: u64,
}

/// A loop of two types: the reference is reached through the other.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.ring")]
struct Ring {
    back: Vec<Back>,
    target: EntityHandle,
}

/// The other half of the loop.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.back")]
struct Back {
    rings: Vec<Ring>,
}

/// A chain of distinct structures, each holding the next, the last a reference: deeper than
/// any depth of a walk the build setting admits.
macro_rules! chain {
    ($last:ident $last_name:tt) => {
        #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
        #[reflect(name = $last_name)]
        struct $last {
            target: EntityHandle,
        }
    };
    ($first:ident $first_name:tt, $next:ident $next_name:tt $(, $rest:ident $rest_name:tt)*) => {
        #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
        #[reflect(name = $first_name)]
        struct $first {
            next: $next,
        }
        chain!($next $next_name $(, $rest $rest_name)*);
    };
}

chain!(L00 "table.l00", L01 "table.l01", L02 "table.l02", L03 "table.l03", L04 "table.l04", L05 "table.l05", L06 "table.l06", L07 "table.l07", L08 "table.l08", L09 "table.l09", L10 "table.l10", L11 "table.l11", L12 "table.l12", L13 "table.l13", L14 "table.l14", L15 "table.l15", L16 "table.l16", L17 "table.l17", L18 "table.l18", L19 "table.l19", L20 "table.l20", L21 "table.l21", L22 "table.l22", L23 "table.l23", L24 "table.l24", L25 "table.l25", L26 "table.l26", L27 "table.l27", L28 "table.l28", L29 "table.l29", L30 "table.l30", L31 "table.l31", L32 "table.l32", L33 "table.l33");

/// A list of numbers, and nothing else.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.numbers")]
struct Numbers {
    values: Vec<f32>,
}

/// A knot of a chain of lists: references at the end of a path of chosen length.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.knot")]
struct Knot {
    next: Vec<Knot>,
    targets: Vec<EntityHandle>,
}

/// A twig of a tree of optional values: a reference may wait at any depth.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.twig")]
struct Twig {
    kids: Vec<Option<Twig>>,
    target: Option<EntityHandle>,
}

/// A tree of numbers, without a reference.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.grove")]
struct Grove {
    value: u32,
    branches: Vec<Grove>,
}

/// A reference beside a tree of numbers.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.planted")]
struct Planted {
    target: EntityHandle,
    grove: Grove,
}

macro_rules! components {
    ($($ty:ident),*) => {
        $(impl Component for $ty {
            const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<$ty>();
        })*
    };
}

components!(
    Plain, Pointed, Mixed, Listed, Wide, Ring, Back, L00, Numbers, Knot, Twig, Planted
);

static TABLE_TYPES: ComponentSet = ComponentSet {
    module: "table",
    components: &[
        Plain::DECL,
        Pointed::DECL,
        Mixed::DECL,
        Listed::DECL,
        Wide::DECL,
        Ring::DECL,
        Back::DECL,
        L00::DECL,
        Numbers::DECL,
        Knot::DECL,
        Twig::DECL,
        Planted::DECL,
    ],
};

/// A type of another module, for a second freeze.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "lone.value")]
struct Lone {
    value: u32,
}

components!(Lone);

static LONE_TYPES: ComponentSet = ComponentSet {
    module: "lone",
    components: &[Lone::DECL],
};

/// The frozen types of the socle and of the module `table`.
fn table_types() -> Result<FrozenTypes, EcsError> {
    types_of(&[&TABLE_TYPES])
}

/// The key of `T` in `types`.
fn key<T: Component>(types: &FrozenTypes) -> Result<ComponentKey, EcsError> {
    types.key_of::<T>().ok_or(EcsError::UnknownType)
}

/// The table answers each type exactly, at any depth of the build: a reference behind 34
/// distinct structures, a loop, the variants of an enumeration; a « no » for the types that
/// hold none, a list of numbers among them.
#[test]
fn the_table_answers_each_type_exactly() -> Result<(), EcsError> {
    let types = table_types()?;
    for (holds, key) in [
        (false, key::<Plain>(&types)?),
        (true, key::<Pointed>(&types)?),
        (true, key::<Mixed>(&types)?),
        (true, key::<Listed>(&types)?),
        (true, key::<Wide>(&types)?),
        (true, key::<Ring>(&types)?),
        (true, key::<Back>(&types)?),
        (true, key::<L00>(&types)?),
        (false, key::<Numbers>(&types)?),
        (true, key::<Knot>(&types)?),
        (true, key::<Twig>(&types)?),
        (true, key::<Planted>(&types)?),
    ] {
        assert_eq!(types.may_hold_references(key), holds, "{key:?}");
        assert_eq!(types.reference_table().may_hold(key), holds, "{key:?}");
    }
    assert!(!types.may_hold_references(ComponentKey(u16::MAX)));
    Ok(())
}

/// The table is made once per freeze, never again for a world made of it, nor for a world
/// given new keys, nor in a step (docs/design/ecs.md amendment 35 point 3).
#[test]
fn a_world_makes_no_table_at_its_creation_nor_at_a_rekey() -> Result<(), EcsError> {
    TABLES_MADE.take();
    let types = table_types()?;
    assert_eq!(TABLES_MADE.take(), 1, "one table at the freeze");
    let mut world = World::new(&types, &EcsRules::with_rules(test_facts()))?;
    assert_eq!(TABLES_MADE.take(), 0, "none at the creation of a world");
    let writer = world.add_writer(SystemId(t3dd_tasks::NodeRank(1)))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut ReflectedValues(&[(
            Pointed::DECL,
            &Pointed {
                common: Common::default(),
                target: EntityHandle::DANGLING,
            },
        )]));
    })?;
    world.write_queued_now()?;
    assert_eq!(TABLES_MADE.take(), 0, "none in a step");
    let other = types_of(&[&TABLE_TYPES, &LONE_TYPES])?;
    assert_eq!(TABLES_MADE.take(), 1, "one table at the other freeze");
    world.rekey(&other)?;
    assert_eq!(TABLES_MADE.take(), 0, "none at a rekey");
    Ok(())
}

/// Replaces the references of `value`, of the type `T`, through the table of `types`; the
/// values the walk entered.
fn through_table<T: Component + Reflected>(
    types: &FrozenTypes,
    value: &mut T,
    shift: u32,
) -> Result<u64, EcsError> {
    let key = key::<T>(types)?;
    TABLE_WALKED.take();
    types
        .reference_table()
        .map_references(key, value, &mut |held| handle(held.raw().index() + shift))?;
    Ok(TABLE_WALKED.take())
}

/// A walk of the table enters a value once, and of it only the parts that may hold a
/// reference: the list of 1 000 numbers beside a handle, the nine numbers beside one, the
/// common part beside one are never looked at.
#[test]
fn the_table_enters_only_the_parts_that_hold_a_reference() -> Result<(), EcsError> {
    let types = table_types()?;
    let mut listed = Listed {
        values: vec![0.5; 1_000],
        target: handle(1),
    };
    assert_eq!(through_table(&types, &mut listed, 1)?, 1);
    assert_eq!(listed.target, handle(2));
    let mut wide = Wide {
        a: 1.0,
        b: 2.0,
        c: 3.0,
        d: 4.0,
        e: 5.0,
        target: handle(3),
        f: 6,
        g: 7,
        h: 8,
        i: 9,
    };
    assert_eq!(through_table(&types, &mut wide, 1)?, 1);
    assert_eq!(wide.target, handle(4));
    let mut pointed = Pointed {
        common: Common::default(),
        target: handle(5),
    };
    assert_eq!(through_table(&types, &mut pointed, 1)?, 1);
    assert_eq!(pointed.target, handle(6));
    Ok(())
}

/// A mixed value whose handles start at `first`, its list of numbers `long` items long.
fn mixed(first: u32, long: usize) -> Mixed {
    Mixed {
        weights: vec![0.5; long],
        maybe: Some(handle(first)),
        many: vec![handle(first + 1), handle(first + 2)],
        aim: Aim::At(handle(first + 3)),
        aims: vec![
            Some(Aim::At(handle(first + 4))),
            None,
            Some(Aim::Common(Common::default())),
        ],
        count: 9,
    }
}

/// A walk of the table replaces every reference, in every shape, as the judged walk does; it
/// enters the value, its optional value, its two lists of references and of optional
/// variants, the variants that hold one, and nothing of the list of numbers.
#[test]
fn the_table_replaces_every_reference_as_the_judged_walk_does() -> Result<(), EcsError> {
    let types = table_types()?;
    let mut by_table = mixed(1, 1_000);
    let walked = through_table(&types, &mut by_table, 10)?;
    let mut judged = mixed(1, 1_000);
    map_entity_references(&mut judged, &mut |held| handle(held.raw().index() + 10))?;
    assert_eq!(by_table, judged);
    assert_eq!(by_table, mixed(11, 1_000));
    // The value; `maybe`; `many`; `aim`; `aims`, its three optional values (the empty one
    // too), the two variants inside: ten, none of the 1 000 numbers.
    assert_eq!(walked, 10);
    Ok(())
}

/// The walk of the table allocates nothing: the table is made with the freeze, and copied
/// with it into each world, at its creation.
#[test]
fn the_table_walk_allocates_nothing() -> Result<(), EcsError> {
    let types = table_types()?;
    let key = key::<Mixed>(&types)?;
    let mut value = mixed(1, 100);
    let mut outcome = Ok(());
    let allocations = allocation_counter::measure(|| {
        outcome = types
            .reference_table()
            .map_references(key, &mut value, &mut |held| handle(held.raw().index() + 1));
    })
    .count_total;
    outcome?;
    assert_eq!(value, mixed(2, 100));
    assert_eq!(allocations, 0);
    Ok(())
}

/// A knot whose references sit `depth` knots down (each a field and the rank 0 of a list: two
/// bytes of a path), in its list of references, `targets` of them.
fn knot(depth: u32, targets: Vec<EntityHandle>) -> Knot {
    let mut knot = Knot {
        next: Vec::new(),
        targets,
    };
    for _ in 0..depth {
        knot = Knot {
            next: vec![knot],
            targets: Vec::new(),
        };
    }
    knot
}

/// A twig whose reference sits `depth` twigs down (each a field, the rank 0 of a list, and an
/// optional value: two bytes and three values entered), its own the field `target`.
fn twig(depth: u32, target: Option<EntityHandle>) -> Twig {
    let mut twig = Twig {
        kids: Vec::new(),
        target,
    };
    for _ in 0..depth {
        twig = Twig {
            kids: vec![Some(twig)],
            target: None,
        };
    }
    twig
}

/// The references of a knot at `depth`, its first holding the rank `rank` of the list.
fn knot_targets(rank: usize, target: EntityHandle) -> Vec<EntityHandle> {
    let mut targets = vec![EntityHandle::DANGLING; rank + 1];
    if let Some(last) = targets.last_mut() {
        *last = target;
    }
    targets
}

/// A world of the module `table`, a writer ready for one block.
fn table_world() -> Result<(World, crate::WriterId), EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&TABLE_TYPES);
    let mut world = test_world(registry)?;
    let writer = world.add_writer(SystemId(t3dd_tasks::NodeRank(1)))?;
    world.begin_writes(writer, 1)?;
    Ok((world, writer))
}

/// The values of `T` in `world`.
fn all_of<T: Component + Reflected + Clone>(world: &mut World) -> Result<Vec<T>, EcsError> {
    let mut state = crate::query::QueryState::<&T>::new(world.types())?;
    let since = world.version();
    let mut found = Vec::new();
    world
        .query(&mut state, since)?
        .for_each(|value| found.push(value.clone()))?;
    Ok(found)
}

/// A value whose reference lies deeper than a path can name is refused at the plan, its
/// creation counted refused, its reserved handle given back, nothing of it in the world; one
/// at the end of a path of 31 bytes is replaced; so is one at the end of a tree of optional
/// values, 20 steps down (docs/design/ecs.md amendment 34 point 13).
#[test]
fn a_value_deeper_than_a_path_is_refused() -> Result<(), EcsError> {
    let (mut world, writer) = table_world()?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        let made = deferred.create(&mut ReflectedValues(&[(
            Numbers::DECL,
            &Numbers::default(),
        )]));
        let pending = crate::deferred::lanes::pending_handle_of(made.rank());
        // 15 knots: 30 bytes, then `targets` and the rank 0: 32 bytes.
        let deep = knot(15, knot_targets(0, pending));
        deferred.create(&mut ReflectedValues(&[(Knot::DECL, &deep)]));
        // 14 knots: 28 bytes, then `targets` and the rank 128, two bytes: 31 bytes.
        let fits = knot(14, knot_targets(128, pending));
        deferred.create(&mut ReflectedValues(&[(Knot::DECL, &fits)]));
        // 9 twigs, then `target`: 19 bytes, 20 steps with the optional values.
        let tree = twig(9, Some(pending));
        deferred.create(&mut ReflectedValues(&[(Twig::DECL, &tree)]));
    })?;
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.refused), (3, 1));
    // No pending handle left in the world: the handle of the refused creation was given back.
    assert_eq!(world.cells.entities()?.reserved(), 0);
    let made = all_of::<Numbers>(&mut world)?;
    assert_eq!(made.len(), 1);
    let numbers = {
        let mut state = crate::query::QueryState::<&Numbers>::new(world.types())?;
        let since = world.version();
        let mut found = Vec::new();
        world
            .query(&mut state, since)?
            .for_each_chunk(|view| found.extend_from_slice(view.entities()))?;
        found.first().copied().ok_or(EcsError::NoSuchRow)?
    };
    let knots = all_of::<Knot>(&mut world)?;
    assert_eq!(knots, [knot(14, knot_targets(128, numbers))]);
    let twigs = all_of::<Twig>(&mut world)?;
    assert_eq!(twigs, [twig(9, Some(numbers))]);
    Ok(())
}

/// The same refusal in a creation batch: the row whose local reference lies deeper than a
/// path can name is refused, counted, its handle given back; the batch goes on.
#[test]
fn a_row_of_a_batch_deeper_than_a_path_is_refused() -> Result<(), EcsError> {
    let (mut world, _) = table_world()?;
    let types = world.types().clone();
    let knot_key = key::<Knot>(&types)?;
    let mut batch = CreationBatch::new(&types);
    let section = batch.section(&[knot_key])?;
    let to_second = batch.local_reference(section, 1)?;
    let to_first = batch.local_reference(section, 0)?;
    batch
        .column(section, knot_key)?
        .push_reflected(&knot(15, knot_targets(0, to_second)))?;
    batch
        .column(section, knot_key)?
        .push_reflected(&knot(14, knot_targets(128, to_first)))?;
    batch.group(&[(section, 0, 2)])?;
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!((progress.rows_applied, progress.values_refused), (2, 1));
    assert_eq!(world.cells.entities()?.reserved(), 0);
    let knots = all_of::<Knot>(&mut world)?;
    // The first row refused: the second names its handle, dangling.
    assert_eq!(knots, [knot(14, knot_targets(128, EntityHandle::DANGLING))]);
    Ok(())
}

/// An extraction meets a value placed at once, never walked, whose reference lies deeper than
/// a path can name: the batch refuses it, and the extraction stops with the refusal; in `Copy`
/// the world is left as it was.
#[test]
fn an_extraction_refuses_a_value_deeper_than_a_path() -> Result<(), EcsError> {
    let (mut world, _) = table_world()?;
    let entity = world.create_now(&mut ReflectedValues(&[(
        Knot::DECL,
        &knot(15, knot_targets(0, handle(1))),
    )]))?;
    let mut out = CreationBatch::new(&world.types().clone());
    let refused = world.extract(
        &ExtractSelection::entities(&[entity], &[]),
        ExtractMode::Copy,
        &mut out,
    );
    assert_eq!(
        refused.err(),
        Some(EcsError::Reflect(ReflectError::PathTooLong))
    );
    assert_eq!(all_of::<Knot>(&mut world)?.len(), 1);
    Ok(())
}

/// A tree of numbers beside a reference is neither walked nor refused, however deep: the
/// table says its parts hold none.
#[test]
fn a_deep_tree_of_numbers_is_not_walked() -> Result<(), EcsError> {
    let types = table_types()?;
    let mut grove = Grove::default();
    for value in 0..1_000 {
        grove = Grove {
            value,
            branches: vec![grove],
        };
    }
    let mut planted = Planted {
        target: handle(1),
        grove,
    };
    assert_eq!(through_table(&types, &mut planted, 1)?, 1);
    assert_eq!(planted.target, handle(2));
    Ok(())
}

/// The longest chain of twigs a walk enters whole: a twig enters three values (itself, its
/// list, the optional value), the last its empty list: 3 × twigs − 1 values.
fn twigs_that_fit() -> u32 {
    u32::try_from((deepest_frames() + 1) / 3).unwrap_or(u32::MAX)
}

/// The deepest walk the bound admits holds in the stack of a worker of service (the smaller of
/// the two stacks of the workers, `task.stack_bytes.service` at its default), with half of it
/// to spare: a chain of twigs that takes every value the bound admits, without a reference past a
/// path, is walked; one twig more is refused, never a stack worn out.
#[test]
fn the_deepest_walk_holds_in_the_stack_of_a_worker() -> Result<(), EcsError> {
    let stack =
        usize::try_from(t3dd_tasks::TaskStackSettings::default().service).unwrap_or(usize::MAX);
    let fits = twigs_that_fit();
    let used = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || -> Result<usize, EcsError> {
            let types = table_types()?;
            let mut deepest = twig(fits - 1, None);
            let mark = 0_u8;
            let top = core::ptr::from_ref(&mark).addr();
            STACK_LOWEST.set(usize::MAX);
            through_table(&types, &mut deepest, 1)?;
            let used = top.saturating_sub(STACK_LOWEST.get());
            let mut past = twig(fits, None);
            assert_eq!(
                through_table(&types, &mut past, 1),
                Err(EcsError::Reflect(ReflectError::PathTooLong))
            );
            Ok(used)
        })
        .map_err(|_| EcsError::Busy)?
        .join()
        .map_err(|_| EcsError::Busy)??;
    // The stack the walk took: 0.15 MiB at the default of the build setting, in the build of
    // the tests (about 290 bytes a value entered).
    assert!(used > 0);
    assert!(used.saturating_mul(2) < stack, "{used} bytes of {stack}");
    Ok(())
}

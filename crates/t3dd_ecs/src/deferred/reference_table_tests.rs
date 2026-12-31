//! The table of the references of a freeze, and the bound of its walk (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md
//! precision 34 points 12 and 13).

use t3dd_base::test_support::allocations_of;
use t3dd_reflect::{ReflectError, Reflected};

use super::SectionId;
use super::reference_table::{DESCRIPTIONS_WALKED, STACK_LOWEST, TABLE_WALKED, TABLES_MADE};
use super::test_chains::nested_chain;
use super::values::{deepest_frames, map_entity_references};
use crate::entity::EntityHandle;
use crate::registry::error::EcsError;
use crate::test_support::{test_world, types_of};
use crate::{
    BatchOrigin, Component, ComponentDecl, ComponentKey, ComponentSet, CreationBatch, EventDecl,
    ExtractMode, ExtractSelection, FrozenTypes, ReflectedValues, ResourceDecl, ResourceSet,
    SystemId, TypeRegistry, World,
};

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

/// A handle of the game whose reflection, written by hand, gives it the kind of a reference: the
/// walks read it, and could not write it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Odd(EntityHandle);

/// A number whose reflection, written by hand, carries the identity of `Common`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Borrower(u32);

/// A reflection written by hand, whole, whose description is `$desc`.
macro_rules! described_by_hand {
    ($ty:ty, $kind:expr, $desc:expr) => {
        impl Reflected for $ty {
            const VALUE_KIND: t3dd_reflect::ValueKind = $kind;
            const TYPE_DESC: &'static t3dd_reflect::TypeDesc = &$desc;

            fn starting() -> Option<Self> {
                None
            }

            fn from_reflected(value: &dyn t3dd_reflect::Reflect) -> Option<Self> {
                t3dd_reflect::value_as::<Self>(value).copied()
            }
        }

        impl t3dd_reflect::Reflect for $ty {
            fn type_desc(&self) -> &'static t3dd_reflect::TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, _: usize) -> Option<&dyn t3dd_reflect::Reflect> {
                None
            }

            fn field_mut(&mut self, _: usize) -> Option<&mut dyn t3dd_reflect::Reflect> {
                None
            }

            fn set_from(&mut self, _: &dyn t3dd_reflect::Reflect) -> Result<(), ReflectError> {
                Err(ReflectError::TypeMismatch)
            }

            fn visit(&self, _: &mut dyn t3dd_reflect::ValueVisitor) {}
        }
    };
}

described_by_hand!(
    Odd,
    t3dd_reflect::ValueKind::EntityHandle,
    t3dd_reflect::TypeDesc::opaque(
        core::any::TypeId::of::<Self>(),
        "table.odd",
        t3dd_reflect::ValueKind::EntityHandle,
        None,
    )
);
described_by_hand!(
    Borrower,
    t3dd_reflect::ValueKind::Composite,
    t3dd_reflect::TypeDesc::opaque(
        core::any::TypeId::of::<Common>(),
        "table.borrower",
        t3dd_reflect::ValueKind::Composite,
        None,
    )
);

/// A type holding the handle of the game.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect, Component)]
#[reflect(name = "table.holds_odd")]
#[component(no_same_bits)]
struct HoldsOdd {
    odd: Odd,
}

/// A type holding the common part and the number that borrows its identity.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect, Component)]
#[reflect(name = "table.holds_both")]
#[component(no_same_bits)]
struct HoldsBoth {
    common: Common,
    borrower: Borrower,
}

/// A part described wrong by a reflection written by hand is refused at the freeze, named,
/// wherever it is nested: its references would be read and never written, or judged by those of
/// another type.
#[test]
fn a_part_described_wrong_is_refused_at_the_freeze() {
    static ODD: ComponentSet = ComponentSet {
        module: "table",
        components: &[HoldsOdd::DECL],
    };
    static BOTH: ComponentSet = ComponentSet {
        module: "table",
        components: &[HoldsBoth::DECL],
    };
    let refused = |set| match types_of(&[set]).err() {
        Some(EcsError::DeclarationRefused { ty, .. }) => Some(ty),
        _ => None,
    };
    assert_eq!(refused(&ODD), Some("table.odd"));
    // Either of the two descriptions may be the one met second.
    assert!(matches!(
        refused(&BOTH),
        Some("table.borrower" | "table.common")
    ));
}

/// A value of a resource or of an event that holds the handle of the game, two parts deep.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.deep_odd")]
struct DeepOdd {
    held: HoldsOdd,
}

/// A value of a resource that holds the number that borrows the identity of `Common`.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.holds_borrower")]
struct HoldsBorrower {
    borrower: Borrower,
}

/// The parts of the resources and of the events are judged as those of the components, at any
/// depth, and against them: a component of one, a resource of the other, of one identity.
#[test]
fn a_part_described_wrong_is_refused_in_a_resource_and_in_an_event() {
    static ODD_HELD: ResourceDecl = ResourceDecl::of::<DeepOdd>();
    static ODD_SAID: EventDecl = EventDecl::of::<DeepOdd>();
    static BORROWER_HELD: ResourceDecl = ResourceDecl::of::<HoldsBorrower>();
    const fn set(
        resources: &'static [&'static ResourceDecl],
        events: &'static [&'static EventDecl],
    ) -> ResourceSet {
        ResourceSet {
            module: "table",
            resources,
            events,
        }
    }
    static SETS: [ResourceSet; 3] = [
        set(&[&ODD_HELD], &[]),
        set(&[], &[&ODD_SAID]),
        set(&[&BORROWER_HELD], &[]),
    ];
    let refused = SETS.each_ref().map(|set| {
        let mut registry = TypeRegistry::new();
        registry.declare(&SHARED_TYPES);
        registry.declare_resources(set);
        match registry.freeze().err() {
            Some(EcsError::DeclarationRefused { ty, .. }) => ty,
            other => panic!("{other:?}"),
        }
    });
    assert_eq!(refused[..2], ["table.odd"; 2]);
    assert!(["table.borrower", "table.common"].contains(&refused[2]));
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

/// A list of 1 000 numbers and a handle: the first value the measure of the table of the references
/// places.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.listed")]
struct Listed {
    values: Vec<f32>,
    target: EntityHandle,
}

/// Ten fields, one a handle: the second value the measure of the table of the references places.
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

// Chains of distinct structures, each holding the next, the last a reference, one byte of a
// path a structure. 30 structures, deeper than the walk of a judgment of any build: the reference
// 30 bytes down.
nested_chain!(#[derive(Clone, Debug, PartialEq)] [next] { target: EntityHandle } L00 "table.l00", L01 "table.l01", L02 "table.l02", L03 "table.l03", L04 "table.l04", L05 "table.l05", L06 "table.l06", L07 "table.l07", L08 "table.l08", L09 "table.l09", L10 "table.l10", L11 "table.l11", L12 "table.l12", L13 "table.l13", L14 "table.l14", L15 "table.l15", L16 "table.l16", L17 "table.l17", L18 "table.l18", L19 "table.l19", L20 "table.l20", L21 "table.l21", L22 "table.l22", L23 "table.l23", L24 "table.l24", L25 "table.l25", L26 "table.l26", L27 "table.l27", L28 "table.l28", L29 "table.l29");

// 32 structures: the reference 32 bytes down, farther than a path can name.
nested_chain!(#[derive(Clone, Debug, PartialEq)] [next] { target: EntityHandle } F00 "far.f00", F01 "far.f01", F02 "far.f02", F03 "far.f03", F04 "far.f04", F05 "far.f05", F06 "far.f06", F07 "far.f07", F08 "far.f08", F09 "far.f09", F10 "far.f10", F11 "far.f11", F12 "far.f12", F13 "far.f13", F14 "far.f14", F15 "far.f15", F16 "far.f16", F17 "far.f17", F18 "far.f18", F19 "far.f19", F20 "far.f20", F21 "far.f21", F22 "far.f22", F23 "far.f23", F24 "far.f24", F25 "far.f25", F26 "far.f26", F27 "far.f27", F28 "far.f28", F29 "far.f29", F30 "far.f30", F31 "far.f31");

// A chain of distinct structures, each holding the next, the last a number: more composites
// than a judgment of any build enters, so that it judges the chain « may hold one ».
nested_chain!(#[derive(Clone, Debug, Default, PartialEq)] [next] { value: u32 } N00 "table.n00", N01 "table.n01", N02 "table.n02", N03 "table.n03", N04 "table.n04", N05 "table.n05", N06 "table.n06", N07 "table.n07", N08 "table.n08", N09 "table.n09", N10 "table.n10", N11 "table.n11", N12 "table.n12", N13 "table.n13", N14 "table.n14", N15 "table.n15", N16 "table.n16", N17 "table.n17", N18 "table.n18", N19 "table.n19", N20 "table.n20", N21 "table.n21", N22 "table.n22", N23 "table.n23", N24 "table.n24", N25 "table.n25", N26 "table.n26", N27 "table.n27", N28 "table.n28", N29 "table.n29", N30 "table.n30", N31 "table.n31", N32 "table.n32", N33 "table.n33");

/// A deep chain of lists beside the chain of numbers, without a reference: a judgment says it
/// « may hold one », the table knows it holds none.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.hollow")]
struct Hollow {
    next: Vec<Hollow>,
    numbers: N00,
}

/// A reference beside a hollow chain.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.rooted")]
struct Rooted {
    target: EntityHandle,
    hollow: Hollow,
}

/// A reference beside many hollow chains.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.grove_of_hollows")]
struct Hollows {
    target: EntityHandle,
    many: Vec<Hollow>,
}

/// The same chain, a reference at each link.
#[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "table.barbed")]
struct Barbed {
    next: Vec<Barbed>,
    numbers: N00,
    target: Option<EntityHandle>,
}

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
    Plain, Pointed, Mixed, Listed, Wide, Ring, Back, L00, Numbers, Knot, Twig, Planted, Rooted,
    Barbed, F00, Hollows
);

static FAR_TYPES: ComponentSet = ComponentSet {
    module: "far",
    components: &[F00::DECL],
};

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
        Rooted::DECL,
        Barbed::DECL,
        Hollows::DECL,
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

/// The table answers each type exactly, at any depth of the build: a reference behind 30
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

/// Past its bound, a judged walk answers whether a description reaches a reference once for
/// the walk, never once per item: a list of 40 hollow chains deeper than the bound asks the
/// exact answer of at most the 36 descriptions a chain holds (the link, its list, the 34
/// structures of numbers), not of each item.
#[test]
fn past_its_bound_a_judged_walk_answers_each_description_once() -> Result<(), EcsError> {
    let links = t3dd_base::saturated_u32(deepest_frames());
    let mut hollow = Hollow::default();
    for _ in 0..links {
        hollow = Hollow {
            next: vec![hollow],
            numbers: N00::default(),
        };
    }
    let mut hollows = Hollows {
        target: EntityHandle::first_of(1),
        many: vec![hollow; 40],
    };
    super::values::REACHED_EXACTLY.take();
    map_entity_references(&mut hollows, &mut |held| {
        EntityHandle::first_of(held.raw().index() + 1)
    })?;
    let reached = super::values::REACHED_EXACTLY.take();
    assert_eq!(hollows.target, EntityHandle::first_of(2));
    assert!((1..=36).contains(&reached), "{reached} exact answers");
    Ok(())
}

/// A type that holds a reference farther than a path can name by the shape of its types alone
/// (32 bytes down a chain of structures) is refused at the freeze (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md
/// precision 42 point (g)); one 30 bytes down is taken (`the_table_answers_each_type_exactly`).
#[test]
fn a_type_whose_reference_no_path_can_name_is_refused_at_the_freeze() {
    assert_eq!(
        types_of(&[&FAR_TYPES]).err(),
        Some(EcsError::Reflect(ReflectError::PathTooLong))
    );
}

/// The judged walk refuses exactly what the walk of the table refuses: past the bound of the
/// values entered, a part its judgment only says « may hold one » (a hollow chain deeper than
/// the bound, beside a reference) is not entered and refuses nothing, as the table, which
/// knows it holds none, never enters it; a chain with a reference at each link, as deep, is
/// refused by both.
#[test]
fn the_judged_walk_refuses_what_the_table_refuses() -> Result<(), EcsError> {
    let types = table_types()?;
    let links = t3dd_base::saturated_u32(deepest_frames());
    let mut hollow = Hollow::default();
    let mut barbed = Barbed::default();
    for _ in 0..links {
        hollow = Hollow {
            next: vec![hollow],
            numbers: N00::default(),
        };
        barbed = Barbed {
            next: vec![barbed],
            numbers: N00::default(),
            target: None,
        };
    }
    let mut rooted = Rooted {
        target: EntityHandle::first_of(1),
        hollow,
    };
    let mut judged = rooted.clone();
    through_table(&types, &mut rooted, 1)?;
    map_entity_references(&mut judged, &mut |held| {
        EntityHandle::first_of(held.raw().index() + 1)
    })?;
    assert_eq!(
        (rooted.target, judged.target),
        (EntityHandle::first_of(2), EntityHandle::first_of(2))
    );
    let too_deep = Err(EcsError::Reflect(ReflectError::PathTooLong));
    let mut judged = barbed.clone();
    assert_eq!(through_table(&types, &mut barbed, 1).map(|_| ()), too_deep);
    assert_eq!(
        map_entity_references(&mut judged, &mut |held| held),
        too_deep
    );
    Ok(())
}

/// The table is made once per freeze, never again for a world made of it, nor for a world
/// given new keys, nor in a step (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 3).
#[test]
fn a_world_makes_no_table_at_its_creation_nor_at_a_rekey() -> Result<(), EcsError> {
    TABLES_MADE.take();
    let types = table_types()?;
    assert_eq!(TABLES_MADE.take(), 1, "one table at the freeze");
    let mut world = World::new(&types, &crate::test_support::test_rules())?;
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
        .map_references(key, value, &mut |held| {
            EntityHandle::first_of(held.raw().index() + shift)
        })?;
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
        target: EntityHandle::first_of(1),
    };
    assert_eq!(through_table(&types, &mut listed, 1)?, 1);
    assert_eq!(listed.target, EntityHandle::first_of(2));
    let mut wide = Wide {
        a: 1.0,
        b: 2.0,
        c: 3.0,
        d: 4.0,
        e: 5.0,
        target: EntityHandle::first_of(3),
        f: 6,
        g: 7,
        h: 8,
        i: 9,
    };
    assert_eq!(through_table(&types, &mut wide, 1)?, 1);
    assert_eq!(wide.target, EntityHandle::first_of(4));
    let mut pointed = Pointed {
        common: Common::default(),
        target: EntityHandle::first_of(5),
    };
    assert_eq!(through_table(&types, &mut pointed, 1)?, 1);
    assert_eq!(pointed.target, EntityHandle::first_of(6));
    Ok(())
}

/// A mixed value whose handles start at `first`, its list of numbers `long` items long.
fn mixed(first: u32, long: usize) -> Mixed {
    Mixed {
        weights: vec![0.5; long],
        maybe: Some(EntityHandle::first_of(first)),
        many: vec![
            EntityHandle::first_of(first + 1),
            EntityHandle::first_of(first + 2),
        ],
        aim: Aim::At(EntityHandle::first_of(first + 3)),
        aims: vec![
            Some(Aim::At(EntityHandle::first_of(first + 4))),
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
    map_entity_references(&mut judged, &mut |held| {
        EntityHandle::first_of(held.raw().index() + 10)
    })?;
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
    let allocations = allocations_of!(|| {
        outcome = types
            .reference_table()
            .map_references(key, &mut value, &mut |held| {
                EntityHandle::first_of(held.raw().index() + 1)
            });
    });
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

/// The entities that hold a `T` in `world`.
fn holders_of<T: Component + Reflected>(world: &mut World) -> Result<Vec<EntityHandle>, EcsError> {
    let mut state = crate::query::QueryState::<&T>::new(world.types())?;
    let since = world.version();
    let mut found = Vec::new();
    world
        .query(&mut state, since)?
        .for_each_chunk(|view| found.extend_from_slice(view.entities()))?;
    Ok(found)
}

/// One application of a step of the plan: eight twigs that name an entity created in the
/// same block, and a knot refused for its depth (its handle given back, a line in the
/// journal); the application alone measured, its allocations counted. The entities made are
/// destroyed after it, so that each round finds the world as the one before left it.
fn applied_round(
    world: &mut World,
    writer: crate::WriterId,
    deep: &Knot,
) -> Result<(crate::ApplyReport, u64), EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        let made = deferred.create(&mut ReflectedValues(&[(
            Numbers::DECL,
            &Numbers::default(),
        )]));
        let pending = crate::deferred::lanes::pending_handle_of(made.rank());
        for _ in 0..8 {
            deferred.create(&mut ReflectedValues(&[(
                Twig::DECL,
                &twig(0, Some(pending)),
            )]));
        }
        deferred.create(&mut ReflectedValues(&[(Knot::DECL, deep)]));
    })?;
    let mut applied = Err(EcsError::Busy);
    let allocations = allocations_of!(|| applied = world.write_queued_now());
    let report = applied?;
    for entity in holders_of::<Twig>(world)?
        .into_iter()
        .chain(holders_of::<Numbers>(world)?)
    {
        world.destroy_now(entity)?;
    }
    Ok((report, allocations))
}

/// The application of a step whose values hold references allocates nothing once warm: the
/// plan replaces their pending entities through the table, refuses a record for its depth,
/// gives its handle back and says it in the journal, without an allocation.
#[test]
fn an_application_with_references_allocates_nothing_once_warm() -> Result<(), EcsError> {
    let (mut world, writer) = table_world()?;
    // The round `table_world` began, closed.
    world.write_queued_now()?;
    let deep = knot(15, knot_targets(0, EntityHandle::DANGLING));
    for _ in 0..40 {
        applied_round(&mut world, writer, &deep)?;
    }
    let (report, allocations) = applied_round(&mut world, writer, &deep)?;
    assert_eq!((report.created, report.refused), (9, 1));
    assert_eq!(allocations, 0);
    Ok(())
}

/// A batch of `rows` rows of `T`, each naming the row after it (the last the first) when
/// `named` gives the value of a row from the handle of the row it names.
fn named_batch<T: Component + Reflected>(
    world: &World,
    rows: u32,
    named: &dyn Fn(EntityHandle) -> T,
) -> Result<CreationBatch, EcsError> {
    let types = world.types().clone();
    let key = key::<T>(&types)?;
    let mut batch = CreationBatch::new(&types);
    let section = batch.section(&[key])?;
    for row in 0..rows {
        let next = batch.local_reference(section, (row + 1) % rows)?;
        batch.column(section, key)?.push_reflected(&named(next))?;
    }
    batch.group(&[(section, 0, rows)])?;
    Ok(batch)
}

/// The allocations of the application of `batch`, of rows of `T`; the entities made are
/// destroyed after it, so that each application finds the stores as the one before left them.
fn batch_allocations<T: Component + Reflected>(
    world: &mut World,
    mut batch: CreationBatch,
) -> Result<u64, EcsError> {
    let mut applied = Err(EcsError::Busy);
    let allocations = allocations_of!(|| {
        applied = world.apply_creation_batch(&mut batch, BatchOrigin::World);
    });
    applied?;
    for entity in holders_of::<T>(world)? {
        world.destroy_now(entity)?;
    }
    Ok(allocations)
}

/// The replacement of the local references of a batch (`resolve_row`) allocates nothing: a
/// batch of rows that name each other allocates no more to apply than the same rows that name
/// nobody.
#[test]
fn the_references_of_a_batch_are_replaced_without_an_allocation() -> Result<(), EcsError> {
    const ROWS: u32 = 64;
    let (mut world, _) = table_world()?;
    // The same rows, naming each other or not: the same type, the same archetype, the same
    // stores, every row walked; only the references written differ. The stores and the tables
    // of the world still grow, now and then, over the first applications: the fewest
    // allocations of each kind over the last rounds are compared.
    let (mut with_references, mut without) = (u64::MAX, u64::MAX);
    for round in 0..12 {
        let named = named_batch(&world, ROWS, &|next| twig(0, Some(next)))?;
        let named = batch_allocations::<Twig>(&mut world, named)?;
        let unnamed = named_batch(&world, ROWS, &|_| twig(0, None))?;
        let unnamed = batch_allocations::<Twig>(&mut world, unnamed)?;
        if round >= 8 {
            with_references = with_references.min(named);
            without = without.min(unnamed);
        }
    }
    assert_eq!(with_references, without);
    Ok(())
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
/// values, 20 steps down (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 13).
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
    assert_eq!(world.status()?.values_refused, 1);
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

/// A creation that names the pending entity of a creation written after it, refused for its
/// depth, keeps the handle reserved for that one, given back with the refusal: a stale handle,
/// as that of an entity destroyed (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 42 point (d)).
#[test]
fn a_reference_to_a_creation_refused_after_it_is_stale() -> Result<(), EcsError> {
    let (mut world, writer) = table_world()?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        // The rank the next creation takes: the one written after this one.
        let next = crate::deferred::lanes::pending_handle_of(1);
        deferred.create(&mut ReflectedValues(&[(Twig::DECL, &twig(0, Some(next)))]));
        deferred.create(&mut ReflectedValues(&[(
            Knot::DECL,
            &knot(15, knot_targets(0, EntityHandle::DANGLING)),
        )]));
    })?;
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.refused), (1, 1));
    // The handle of the refused creation given back: nothing reserved is left.
    assert_eq!(world.cells.entities()?.reserved(), 0);
    let twigs = all_of::<Twig>(&mut world)?;
    let named = twigs
        .first()
        .and_then(|twig| twig.target)
        .ok_or(EcsError::NoSuchRow)?;
    assert_ne!(named, EntityHandle::DANGLING);
    assert!(world.cells.entities()?.locate(named).is_err(), "stale");
    Ok(())
}

/// A creation of many from a model refused for its depth counts once, as one record: one in
/// `refused`, one in `values_refused`, every handle of it given back.
#[test]
fn a_creation_of_many_refused_counts_once() -> Result<(), EcsError> {
    let (mut world, writer) = table_world()?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create_n(
            &mut ReflectedValues(&[(
                Knot::DECL,
                &knot(15, knot_targets(0, EntityHandle::first_of(1))),
            )]),
            5,
        );
    })?;
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.refused), (0, 1));
    assert_eq!(world.status()?.values_refused, 1);
    assert_eq!(world.cells.entities()?.reserved(), 0);
    Ok(())
}

/// The descriptions the types of a freeze reach, its resources and its events included, by the
/// identity of their types, each once, the references left out: what `Reached::of` walks.
fn distinct_descriptions(types: &FrozenTypes) -> u64 {
    let mut seen = std::collections::HashSet::new();
    let mut ahead: Vec<&'static t3dd_reflect::TypeDesc> = types
        .keys()
        .filter_map(|key| types.decl(key).ok().map(|decl| decl.desc))
        .chain(types.resources().descs())
        .chain(types.events().descs())
        .collect();
    while let Some(desc) = ahead.pop() {
        if super::values::is_reference(desc) || !seen.insert(desc.identity) {
            continue;
        }
        ahead.extend(
            super::values::fields_of_every_variant(desc).map(t3dd_reflect::FieldDesc::type_desc),
        );
    }
    u64::try_from(seen.len()).unwrap_or(u64::MAX)
}

static SHARED_TYPES: ComponentSet = ComponentSet {
    module: "table",
    components: &[Plain::DECL, Pointed::DECL],
};

/// One walk serves every type of a freeze (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 points 27 and 29
/// (a)): each description is walked once, the common part two types hold among them, never
/// once per type that holds it.
#[test]
fn a_shared_description_is_walked_once() -> Result<(), EcsError> {
    DESCRIPTIONS_WALKED.take();
    let types = types_of(&[&SHARED_TYPES])?;
    let walked = DESCRIPTIONS_WALKED.take();
    // The common part reached by both types is counted once among the distinct ones.
    assert_eq!(walked, distinct_descriptions(&types));
    Ok(())
}

/// A second description of `Common`, at an address of its own: what the compiler may give a
/// constant in another place. A former name more, so that no build folds it into the first;
/// the same type, so the same identity.
static COMMON_COPY: t3dd_reflect::TypeDesc =
    <Common as Reflected>::TYPE_DESC.with_aliases(&["table.former_common"]);

/// `COMMON_COPY`.
fn common_copy() -> &'static t3dd_reflect::TypeDesc {
    &COMMON_COPY
}

/// The type `Twice` names: two fields of `Common`, the second named by `COMMON_COPY`.
struct Twice;

/// The fields of `Twice`.
static TWICE_FIELDS: [t3dd_reflect::FieldDesc; 2] = [
    t3dd_reflect::FieldDesc::of::<Common>("first"),
    t3dd_reflect::FieldDesc {
        kind: common_copy,
        ..t3dd_reflect::FieldDesc::of::<Common>("second")
    },
];

/// A structure whose two fields name one type by two descriptions at two addresses.
static TWICE: t3dd_reflect::TypeDesc = t3dd_reflect::TypeDesc::structure(
    core::any::TypeId::of::<Twice>(),
    "table.twice",
    1,
    &TWICE_FIELDS,
    None,
);

/// A description is walked once for its type, whatever the addresses the compiler gives it:
/// `Twice`, `Common` and the `u32` of its fields, never `Common` twice.
#[test]
fn a_type_named_at_two_addresses_is_walked_once() {
    assert!(!core::ptr::eq(
        <Common as Reflected>::TYPE_DESC,
        &COMMON_COPY
    ));
    DESCRIPTIONS_WALKED.take();
    assert!(!super::reference_table::reaches_a_reference(&TWICE));
    assert_eq!(DESCRIPTIONS_WALKED.take(), 3);
}

/// The check of the records that refuses every record.
struct RefuseAll;

impl crate::deferred::RecordCheck for RefuseAll {
    fn check(
        &mut self,
        _system: SystemId,
        _record: &crate::deferred::DeferredRecord,
    ) -> crate::deferred::RecordVerdict {
        crate::deferred::RecordVerdict::Refuse
    }
}

/// The check of the records comes before the refusal for the depth: a record it refuses is
/// counted refused once, never as a value refused (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 42 point (d)).
#[test]
fn the_check_of_the_records_comes_before_the_refusal_for_the_depth() -> Result<(), EcsError> {
    let (mut world, writer) = table_world()?;
    world.set_record_check(Some(Box::new(RefuseAll)));
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut ReflectedValues(&[(
            Knot::DECL,
            &knot(15, knot_targets(0, EntityHandle::DANGLING)),
        )]));
    })?;
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.refused), (0, 1));
    assert_eq!(world.status()?.values_refused, 0);
    assert_eq!(world.cells.entities()?.reserved(), 0);
    Ok(())
}

/// A world of the module `table`, and a creation batch of its types with one section of
/// `Knot`; the section and the key of `Knot`.
fn knot_batch() -> Result<(World, CreationBatch, SectionId, ComponentKey), EcsError> {
    let (world, _) = table_world()?;
    let types = world.types().clone();
    let knot_key = key::<Knot>(&types)?;
    let mut batch = CreationBatch::new(&types);
    let section = batch.section(&[knot_key])?;
    Ok((world, batch, section, knot_key))
}

/// The same refusal in a creation batch: the row whose local reference lies deeper than a
/// path can name is refused, counted, its handle given back; the batch goes on.
#[test]
fn a_row_of_a_batch_deeper_than_a_path_is_refused() -> Result<(), EcsError> {
    let (mut world, mut batch, section, knot_key) = knot_batch()?;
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
    assert_eq!(world.status()?.values_refused, 1);
    assert_eq!(world.cells.entities()?.reserved(), 0);
    let knots = all_of::<Knot>(&mut world)?;
    // The first row refused: the second names its handle, dangling.
    assert_eq!(knots, [knot(14, knot_targets(128, EntityHandle::DANGLING))]);
    Ok(())
}

/// A row that names a row after it, refused for its depth, keeps the handle reserved for that
/// one, given back with the refusal: a stale handle (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 42 point (d)).
#[test]
fn a_reference_to_a_row_refused_after_it_is_stale() -> Result<(), EcsError> {
    let (mut world, mut batch, section, knot_key) = knot_batch()?;
    let to_second = batch.local_reference(section, 1)?;
    batch
        .column(section, knot_key)?
        .push_reflected(&knot(0, knot_targets(0, to_second)))?;
    batch
        .column(section, knot_key)?
        .push_reflected(&knot(15, knot_targets(0, EntityHandle::DANGLING)))?;
    batch.group(&[(section, 0, 2)])?;
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(progress.values_refused, 1);
    assert_eq!(world.cells.entities()?.reserved(), 0);
    let knots = all_of::<Knot>(&mut world)?;
    let named = knots
        .first()
        .and_then(|knot| knot.targets.first().copied())
        .ok_or(EcsError::NoSuchRow)?;
    assert_ne!(named, EntityHandle::DANGLING);
    assert!(world.cells.entities()?.locate(named).is_err(), "stale");
    Ok(())
}

/// An extraction meets a value placed at once, never walked, whose reference lies deeper than
/// a path can name: it is refused whole, the world intact, in `Copy` as in `Move`, where every
/// value that may hold a reference is read before the first entity leaves; the entity placed
/// before it in the selection stays too (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 42 point (e)).
#[test]
fn an_extraction_refuses_a_value_deeper_than_a_path() -> Result<(), EcsError> {
    for mode in [ExtractMode::Copy, ExtractMode::Move] {
        let (mut world, _) = table_world()?;
        let fits = world.create_now(&mut ReflectedValues(&[(
            Knot::DECL,
            &knot(1, knot_targets(0, EntityHandle::first_of(1))),
        )]))?;
        let deep = world.create_now(&mut ReflectedValues(&[(
            Knot::DECL,
            &knot(15, knot_targets(0, EntityHandle::first_of(1))),
        )]))?;
        let mut out = CreationBatch::new(&world.types().clone());
        let refused = world.extract(
            &ExtractSelection::entities(&[fits, deep], &[]),
            mode,
            &mut out,
        );
        assert_eq!(
            refused.err(),
            Some(EcsError::Reflect(ReflectError::PathTooLong)),
            "{mode:?}"
        );
        assert_eq!(all_of::<Knot>(&mut world)?.len(), 2, "{mode:?}");
        assert_eq!(world.status()?.values_refused, 1, "{mode:?}");
    }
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
        target: EntityHandle::first_of(1),
        grove,
    };
    assert_eq!(through_table(&types, &mut planted, 1)?, 1);
    assert_eq!(planted.target, EntityHandle::first_of(2));
    Ok(())
}

/// The longest chain of twigs a walk enters whole: a twig enters three values (itself, its
/// list, the optional value), the last its empty list: 3 × twigs − 1 values.
fn twigs_that_fit() -> u32 {
    t3dd_base::saturated_u32((deepest_frames() + 1) / 3)
}

/// The stack a walk took to enter `frames` values one inside the other, from `top`, read from
/// `STACK_LOWEST`, as the stack of the deepest walk the highest bound of the build setting
/// `ecs.deferred.reference_depth` admits would take, at as many bytes a value.
fn stack_at_the_highest_bound(top: usize, frames: usize) -> usize {
    let used = top.saturating_sub(STACK_LOWEST.get());
    let deepest = t3dd_base::FIELD_PATH_BYTES.saturating_mul(
        usize::try_from(crate::settings::REFERENCE_DEPTH_MOST)
            .unwrap_or(usize::MAX)
            .saturating_add(1),
    );
    (used / frames.max(1)).saturating_mul(deepest)
}

/// The deepest walk the bound admits, of the table and judged, holds in the stack of a worker
/// of service (the smaller of the two stacks of the workers, `task.stack_bytes.service` at its
/// default), even at the highest bound of the build setting `ecs.deferred.reference_depth`
/// (the stack a value entered, measured, times the values that bound admits), with room to
/// spare: a chain of twigs that takes every value the bound admits, without a reference past a
/// path, is walked by both; one twig more is refused by both, never a stack worn out.
#[test]
fn the_deepest_walk_holds_in_the_stack_of_a_worker() -> Result<(), EcsError> {
    let stack =
        usize::try_from(t3dd_tasks::TaskStackSettings::default().service).unwrap_or(usize::MAX);
    let fits = twigs_that_fit();
    let frames = deepest_frames();
    let (table, judged) = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || -> Result<(usize, usize), EcsError> {
            let types = table_types()?;
            let mark = 0_u8;
            let top = core::ptr::from_ref(&mark).addr();
            let mut deepest = twig(fits - 1, None);
            STACK_LOWEST.set(usize::MAX);
            through_table(&types, &mut deepest, 1)?;
            let table = stack_at_the_highest_bound(top, frames);
            STACK_LOWEST.set(usize::MAX);
            map_entity_references(&mut deepest, &mut |held| held)?;
            let judged = stack_at_the_highest_bound(top, frames);
            let too_deep = Err(EcsError::Reflect(ReflectError::PathTooLong));
            let mut past = twig(fits, None);
            let mut judged_past = past.clone();
            assert_eq!(through_table(&types, &mut past, 1).map(|_| ()), too_deep);
            assert_eq!(
                map_entity_references(&mut judged_past, &mut |held| held),
                too_deep
            );
            Ok((table, judged))
        })
        .map_err(|_| EcsError::Busy)?
        .join()
        .map_err(|_| EcsError::Busy)??;
    // In the build of the tests, at the highest bound of the build setting (1 023 values): about
    // 0.28 MiB for the table and 0.41 MiB for the judged walk, of a stack of 1 MiB.
    assert!(table > 0 && judged > 0);
    for used in [table, judged] {
        assert!(used.saturating_mul(2) < stack, "{used} bytes of {stack}");
    }
    Ok(())
}

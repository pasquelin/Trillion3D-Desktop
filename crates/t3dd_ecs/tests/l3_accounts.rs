//! The memory accounts of the world (docs/design/ecs.md §3.22.8): every block it takes is
//! counted in its account, and given back. A program of its own, with one test, so that no
//! other world counts in the same accounts while it reads them.

#[path = "common/machine.rs"]
mod machine;

use t3dd_alloc::{TrimReport, TrimScope, declare_account};
use t3dd_base::test_support::Outcome;
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, ENTITIES_ACCOUNT, ReflectedValues, ReplicationGroup,
    STORAGE_ACCOUNT, Storage, Tracking, World,
};
use t3dd_reflect::{
    Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor, boxed_default, value_as,
    visit_composite,
};

/// A keyed mark, reflected by hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Tag;

impl Reflected for Tag {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "accounts.tag",
        1,
        &[],
        Some(boxed_default::<Tag>),
    );

    fn starting() -> Option<Self> {
        Some(Self)
    }

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        value_as::<Self>(value).copied()
    }
}

impl Reflect for Tag {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, _index: usize) -> Option<&dyn Reflect> {
        None
    }

    fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
        None
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        value_as::<Self>(other)
            .map(drop)
            .ok_or(ReflectError::TypeMismatch)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

impl Component for Tag {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Tag>().with_storage(Storage::Keyed);
}

/// The module of the keyed mark.
static ACCOUNT_TYPES: ComponentSet = ComponentSet {
    module: "accounts",
    components: &[Tag::DECL],
};

#[test]
fn world_blocks_counted_in_their_accounts() -> Outcome {
    let storage = declare_account(STORAGE_ACCOUNT)?;
    let entities = declare_account(ENTITIES_ACCOUNT)?;
    assert_eq!(storage.stats().name, "ecs.storage");
    assert_eq!(entities.stats().name, "ecs.entities");
    let (storage_before, entities_before) = (storage.stats(), entities.stats());
    // Chunks of 1024 rows of a `ReplicationGroup` (4 bytes), from the least rows of the rule:
    // the machine of the tests, its target of chunk given, so that its cache counts for
    // nothing.
    let rules = machine::rules_with_chunk(4096, machine::rules().chunk_min_rows);
    let types = t3dd_ecs::test_support::types_of(&[&ACCOUNT_TYPES])?;
    let mut world = World::new(&types, &rules)?;
    let mut born = Vec::new();
    for rank in 0..3000_u32 {
        born.push(world.create_now(&mut ReflectedValues(&[(
            ReplicationGroup::DECL,
            &ReplicationGroup(rank),
        )]))?);
    }
    // Three chunks, each a block of its column and a block of the list of its entities, and
    // the table of the cells of the chunks of the column (one cache line each); one block of
    // the table of entities. A type of the foundation says nothing of its marks: marked per
    // row by the build (`DEFAULT_TRACKING`), its chunk holds an offset of 32 bits per row too.
    let marks = match t3dd_ecs::settings::DEFAULT_TRACKING {
        Tracking::Rows => 1024 * 4,
        Tracking::Chunks => 0,
    };
    let chunk = 1024 * 4 + marks + 1024 * 8;
    assert_eq!(world.status()?.chunks, 3);
    assert_eq!(storage.stats().blocks - storage_before.blocks, 7);
    let table = storage.stats().reserved_bytes - storage_before.reserved_bytes - 3 * chunk;
    assert!(table > 0 && table <= 4 * 256, "{table} bytes of cells");
    assert_eq!(entities.stats().blocks - entities_before.blocks, 1);
    // Emptied, then trimmed: the one chunk kept in reserve stays counted.
    for entity in born {
        world.destroy_now(entity)?;
    }
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    assert_eq!(storage.stats().blocks - storage_before.blocks, 3);
    assert_eq!(
        storage.stats().reserved_bytes - storage_before.reserved_bytes,
        chunk + table
    );
    // A keyed value: its index page and the table of the pages, counted too and given back
    // with the world; and the list of entities of the chunk of the archetype without columns
    // the entity lives in.
    let keyed_before = storage.stats();
    let named = world.create_now(&mut ReflectedValues(&[(Tag::DECL, &Tag)]))?;
    assert_eq!(world.status()?.keyed_values, 1);
    assert_eq!(storage.stats().blocks - keyed_before.blocks, 3);
    world.destroy_now(named)?;
    // Gone with the world.
    drop(world);
    assert_eq!(storage.stats().blocks, storage_before.blocks);
    assert_eq!(
        storage.stats().reserved_bytes,
        storage_before.reserved_bytes
    );
    assert_eq!(entities.stats().blocks, entities_before.blocks);
    assert_eq!(
        entities.stats().reserved_bytes,
        entities_before.reserved_bytes
    );
    Ok(())
}

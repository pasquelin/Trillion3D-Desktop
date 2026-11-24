//! The tests of the compositions (docs/design/scene.md §3.9, §3.10, §3.17, §3.20, §12; lot
//! scene-L3): instances and their overrides at any depth, variants, inclusions; a value an
//! instance pinned keeps it when its source changes; an override whose target leaves its
//! source is orphaned, kept, and applies again when the target comes back; a composition that
//! contains itself, or nested too deep, is refused with its chain; the catalog grows past its
//! room, said, and refuses past its bound; a deferred subtree opens no source until it is
//! projected; a detachment copies an instance, overrides applied, under new identities.

#![cfg(feature = "engine")]

use t3dd_base::{HasErrorCode, IdSource, RawHandle, SessionSeed, StableId};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentKey, ComponentSet, EcsError, FrozenTypes, Role, TypeRegistry,
};
use t3dd_scene::compose::{
    CatalogLimits, ComposeError, CompositionGraph, CompositionSources, DetachPlan, DetachSources,
    Detached, DocumentCatalog, LinkKind, OrphanReason, OverrideKind, OverrideState, Resolution,
    ResolveContext, ResolveLimits, Resolver, ValueScratch, codes, each_link,
};
use t3dd_scene::document::{
    Document, DocumentError, DocumentKey, DocumentLimits, DocumentRead, DocumentWriter,
    InstanceLink, KeysReplaced, OverrideChange, OverrideSelector, Removed, Replaced,
};
use t3dd_scene::format::syntax::LoadMode;
use t3dd_scene::format::{EntityIds, ReadReport, RecordReader};
use t3dd_scene::index::codes as index_codes;
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::state::SceneCatalog;

/// A crate: a label, a mass, a count, and a reference to another object.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.crate", version = 2)]
struct Crate {
    label: String,
    mass: f32,
    count: u64,
    target: Option<RawHandle>,
}

/// Where an object lies.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.placement")]
struct Placement {
    position: [f64; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
}

impl Component for Crate {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Crate>().with_role(Role::Authored);
}

impl Component for Placement {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Placement>().with_role(Role::Authored);
}

static TEST_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Crate::DECL, Placement::DECL],
};

/// The component types of the tests, frozen.
fn types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&TEST_TYPES);
    registry.freeze()
}

/// The outcome of a test: a failure says what went wrong.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The bounds of the readings of the tests: the default of `scene.source_key.max_bytes`.
const LIMITS: DocumentLimits = DocumentLimits {
    source_key_max_bytes: 256,
};

/// The default of `scene.composition.max_depth`.
const MAX_DEPTH: u32 = 32;

/// The identity `<session>-<rank>` of the tests.
fn id(session: u64, rank: u64) -> StableId {
    StableId::from_parts(session, rank)
}

/// The documents of a test, open, and what reads them.
struct Open {
    types: FrozenTypes,
    migrations: MigrationRegistry,
    documents: Vec<Document>,
}

impl Open {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            types: types()?,
            migrations: MigrationRegistry::new(),
            documents: Vec::new(),
        })
    }

    /// Opens `text`; its key.
    fn open(&mut self, text: &str) -> Result<DocumentKey, Box<dyn std::error::Error>> {
        let context = DocumentRead {
            types: &self.types,
            migrations: &self.migrations,
            limits: LIMITS,
        };
        let mut document = Document::new();
        document.read(
            text,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        let key = document.key().ok_or("a document with an identity")?;
        self.documents.push(document);
        Ok(key)
    }

    fn document(&self, key: DocumentKey) -> Option<&Document> {
        self.documents
            .iter()
            .find(|document| document.key() == Some(key))
    }

    fn document_mut(&mut self, key: DocumentKey) -> Option<&mut Document> {
        self.documents
            .iter_mut()
            .find(|document| document.key() == Some(key))
    }

    /// Closes the document `key`.
    fn close(&mut self, key: DocumentKey) {
        self.documents
            .retain(|document| document.key() != Some(key));
    }

    /// Takes the document `key` out of the open ones, to change it alone.
    fn take(&mut self, key: DocumentKey) -> Option<Document> {
        let at = self
            .documents
            .iter()
            .position(|document| document.key() == Some(key))?;
        Some(self.documents.remove(at))
    }

    fn resolve_with(
        &self,
        root: DocumentKey,
        max_depth: u32,
        expanded: &[StableId],
        resolver: &mut Resolver,
        out: &mut Resolution,
    ) -> Result<(), ComposeError> {
        let context = ResolveContext {
            sources: self,
            types: &self.types,
            migrations: &self.migrations,
            limits: ResolveLimits { max_depth },
            expanded,
        };
        resolver.resolve(root, &context, out)
    }

    fn resolve(&self, root: DocumentKey) -> Result<Resolution, ComposeError> {
        let mut out = Resolution::new();
        self.resolve_with(root, MAX_DEPTH, &[], &mut Resolver::new(), &mut out)?;
        Ok(out)
    }

    fn key<T: t3dd_ecs::Component>(&self) -> Result<ComponentKey, Box<dyn std::error::Error>> {
        Ok(self.types.key_of::<T>().ok_or("a type of the tests")?)
    }

    /// The crate of the object `object` of `resolution`, its references given by `ids`.
    fn crate_of(
        &self,
        resolution: &Resolution,
        object: StableId,
        ids: &mut dyn EntityIds,
    ) -> Result<Option<Crate>, Box<dyn std::error::Error>> {
        let index = resolution
            .find(object)
            .ok_or("an object of the resolution")?;
        let mut value = Crate::default();
        let found = resolution.write_component(
            index,
            self.key::<Crate>()?,
            self,
            &mut ValueScratch::new(),
            &mut value,
            ids,
        )?;
        Ok(found.then_some(value))
    }
}

impl CompositionSources for Open {
    fn document(&self, key: DocumentKey) -> Option<&Document> {
        Open::document(self, key)
    }
}

/// References given handles in the order met: the handle of an identity is its rank.
#[derive(Default)]
struct Handles(Vec<StableId>);

impl Handles {
    fn id(&self, handle: Option<RawHandle>) -> Option<StableId> {
        self.0.get(handle?.index() as usize).copied()
    }
}

impl EntityIds for Handles {
    fn handle_of(&mut self, id: StableId) -> Option<RawHandle> {
        let at = match self.0.iter().position(|&known| known == id) {
            Some(at) => at,
            None => {
                self.0.push(id);
                self.0.len() - 1
            }
        };
        Some(RawHandle::new(
            u32::try_from(at).ok()?,
            core::num::NonZeroU32::MIN,
        ))
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        self.0.get(handle.index() as usize).copied()
    }
}

/// The canonical text of `document`.
fn written(document: &Document) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = String::new();
    DocumentWriter::new().write_text(document, &mut out)?;
    Ok(out)
}

// ---- three levels: a board with its nail, a shelf of boards, a room with a shelf ----

/// A board and the nail it holds, the nail named by a reference.
const BOARD: &str = r#"format = "t3dd.scene.v1"
id = "aaaa000000000000-0000000000000001"

[[object]]
id = "aaaa000000000000-0000000000000010"
name = "Board"
order = "a0"

[object."test.crate@2"]
label = "board"
mass = 1.0
target = "aaaa000000000000-0000000000000011"

[object."test.placement@1"]
position = [0.0, 0.0, 0.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object]]
id = "aaaa000000000000-0000000000000011"
name = "Nail"
parent = "aaaa000000000000-0000000000000010"
order = "a0"

[object."test.crate@2"]
label = "nail"
mass = 0.25
"#;

/// A shelf: an instance of the board, which relabels it; and a variant that weighs it.
const SHELF: &str = r#"format = "t3dd.scene.v1"
id = "bbbb000000000000-0000000000000001"

[[variant]]
name = "loaded"

[[variant.override]]
target = "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "mass"
value = 9.0

[[variant.override]]
target = "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "label"
value = "loaded"

[[object]]
id = "bbbb000000000000-0000000000000020"
name = "Shelf board"
order = "a0"
instance_of = { document = "aaaa000000000000-0000000000000001", path = "scenes/board.scene.toml" }

[[object.override]]
target = "aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "label"
value = "shelf"

[[object.override]]
target = "aaaa000000000000-0000000000000011"
component = "test.crate@2"
field = "count"
value = 4
"#;

/// A room: an instance of the shelf, which chooses its variant, and relabels the board two
/// levels down.
const ROOM: &str = r#"format = "t3dd.scene.v1"
id = "cccc000000000000-0000000000000001"

[[object]]
id = "cccc000000000000-0000000000000030"
name = "Shelf"
order = "a0"
instance_of = { document = "bbbb000000000000-0000000000000001", path = "scenes/shelf.scene.toml" }
variant = "loaded"

[[object.override]]
target = "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "label"
value = "room"
"#;

const BOARD_KEY: DocumentKey = DocumentKey(StableId::from_parts(0xaaaa_0000_0000_0000, 1));
const SHELF_KEY: DocumentKey = DocumentKey(StableId::from_parts(0xbbbb_0000_0000_0000, 1));
const ROOM_KEY: DocumentKey = DocumentKey(StableId::from_parts(0xcccc_0000_0000_0000, 1));

fn board() -> StableId {
    id(0xaaaa_0000_0000_0000, 0x10)
}

fn nail() -> StableId {
    id(0xaaaa_0000_0000_0000, 0x11)
}

fn shelf_board() -> StableId {
    id(0xbbbb_0000_0000_0000, 0x20)
}

fn room_shelf() -> StableId {
    id(0xcccc_0000_0000_0000, 0x30)
}

fn three_levels() -> Result<Open, Box<dyn std::error::Error>> {
    let mut open = Open::new()?;
    open.open(BOARD)?;
    open.open(SHELF)?;
    open.open(ROOM)?;
    Ok(open)
}

#[test]
fn nested_override_any_depth() -> Outcome {
    let open = three_levels()?;
    let resolution = open.resolve(ROOM_KEY)?;
    // The room's shelf, the shelf's board seen through it, the board and its nail two levels
    // down: parents first.
    let derived_board = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], board());
    let derived_nail = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], nail());
    let ids: Vec<StableId> = resolution.objects().map(|object| object.id()).collect();
    assert_eq!(
        ids,
        vec![
            room_shelf(),
            t3dd_scene::identity::derived_id(&[room_shelf()], shelf_board()),
            derived_board,
            derived_nail,
        ]
    );
    let parents: Vec<Option<StableId>> =
        resolution.objects().map(|object| object.parent()).collect();
    assert_eq!(parents.first(), Some(&None));
    assert_eq!(parents.get(1), Some(&Some(room_shelf())));
    assert_eq!(parents.get(2), ids.get(1).copied().map(Some).as_ref());
    assert_eq!(parents.get(3), Some(&Some(derived_board)));
    // The room is the strongest; the variant it chooses comes before its own overrides; the
    // shelf's own override on the board is weaker than both.
    let mut handles = Handles::default();
    let value = open
        .crate_of(&resolution, derived_board, &mut handles)?
        .ok_or("the board has its crate")?;
    assert_eq!(value.label, "room");
    assert_eq!(value.mass, 9.0, "the variant chosen by the room");
    // The nail keeps its value, but the count the shelf set two levels up.
    let nail_value = open
        .crate_of(&resolution, derived_nail, &mut handles)?
        .ok_or("the nail has its crate")?;
    assert_eq!(nail_value.label, "nail");
    assert_eq!(nail_value.count, 4);
    // A reference inside the composition names the nail of the same instance.
    assert_eq!(handles.id(value.target), Some(derived_nail));
    // Every override applies.
    assert!(
        resolution
            .overrides()
            .all(|view| view.state == OverrideState::Applied),
        "{:?}",
        resolution.overrides().collect::<Vec<_>>()
    );
    assert_eq!(resolution.overrides().count(), 5);
    assert_eq!(resolution.documents(), &[ROOM_KEY, SHELF_KEY, BOARD_KEY]);
    Ok(())
}

#[test]
fn the_same_source_twice_gives_two_sets_of_identities() -> Outcome {
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let twice = r#"format = "t3dd.scene.v1"
id = "dddd000000000000-0000000000000001"

[[object]]
id = "dddd000000000000-0000000000000001"
name = "Left"
order = "a0"
instance_of = { document = "aaaa000000000000-0000000000000001" }

[[object]]
id = "dddd000000000000-0000000000000002"
name = "Right"
order = "a1"
instance_of = { document = "aaaa000000000000-0000000000000001" }
"#;
    let key = open.open(twice)?;
    let resolution = open.resolve(key)?;
    assert_eq!(resolution.len(), 6);
    assert_eq!(resolution.collisions(), 0);
    // Each board is seen once per instance; both lead back to the one origin.
    let affected: Vec<u32> = resolution.affected(BOARD_KEY, board()).collect();
    assert_eq!(affected.len(), 2);
    for index in affected {
        let object = resolution.object(index).ok_or("an object")?;
        assert_eq!(object.origin_id(), board());
        assert_eq!(object.document(), BOARD_KEY);
    }
    assert_eq!(
        resolution.documents(),
        &[key, BOARD_KEY],
        "the source read once"
    );
    Ok(())
}

// ---- a source that changes ----

const BASE: &str = r#"format = "t3dd.scene.v1"
id = "eeee000000000000-0000000000000001"

[[object]]
id = "eeee000000000000-0000000000000010"
name = "Crate"
order = "a0"

[object."test.crate@2"]
label = "base"
mass = 1.0
"#;

const USER: &str = r#"format = "t3dd.scene.v1"
id = "ffff000000000000-0000000000000001"

[[object]]
id = "ffff000000000000-0000000000000010"
name = "Copy"
order = "a0"
instance_of = { document = "eeee000000000000-0000000000000001" }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.crate@2"
field = "label"
value = "base"
"#;

const BASE_KEY: DocumentKey = DocumentKey(StableId::from_parts(0xeeee_0000_0000_0000, 1));
const USER_KEY: DocumentKey = DocumentKey(StableId::from_parts(0xffff_0000_0000_0000, 1));

fn base_crate() -> StableId {
    id(0xeeee_0000_0000_0000, 0x10)
}

fn user_copy() -> StableId {
    id(0xffff_0000_0000_0000, 0x10)
}

#[test]
fn pinned_value_survives_base_change() -> Outcome {
    let mut open = Open::new()?;
    open.open(BASE)?;
    open.open(USER)?;
    let target = t3dd_scene::identity::derived_id(&[user_copy()], base_crate());
    let mut handles = Handles::default();
    let before = open
        .crate_of(&open.resolve(USER_KEY)?, target, &mut handles)?
        .ok_or("a crate")?;
    assert_eq!(before.label, "base", "pinned to the value it equals");
    // The source changes its label and its mass.
    let types = types()?;
    let base = open.document_mut(BASE_KEY).ok_or("the base")?;
    let slot = base.find(base_crate()).ok_or("the crate of the base")?;
    let changed = Crate {
        label: "changed".to_owned(),
        mass: 2.0,
        ..Crate::default()
    };
    base.set_component(slot, &types, &changed, &mut Replaced::default())?;
    let resolution = open.resolve(USER_KEY)?;
    let after = open
        .crate_of(&resolution, target, &mut handles)?
        .ok_or("a crate")?;
    assert_eq!(
        after.label, "base",
        "the instance keeps the value it pinned"
    );
    assert_eq!(after.mass, 2.0, "what it did not pin follows its source");
    assert!(
        resolution
            .overrides()
            .all(|view| view.state == OverrideState::Applied)
    );
    Ok(())
}

#[test]
fn orphan_overrides_survive_base_change() -> Outcome {
    let mut open = Open::new()?;
    open.open(BASE)?;
    open.open(USER)?;
    let user_text = written(open.document(USER_KEY).ok_or("the user")?)?;
    let types = types()?;
    // The source loses the object the override aims at.
    let mut removed = Removed::default();
    {
        let base = open.document_mut(BASE_KEY).ok_or("the base")?;
        let slot = base.find(base_crate()).ok_or("the crate of the base")?;
        base.remove_subtree(slot, &types, &mut removed)?;
    }
    let resolution = open.resolve(USER_KEY)?;
    assert_eq!(resolution.len(), 1, "the instance alone");
    let orphans: Vec<_> = resolution.orphaned().collect();
    assert_eq!(orphans.len(), 1);
    let orphan = orphans.first().ok_or("an orphan")?;
    assert_eq!(
        orphan.state,
        OverrideState::Orphaned(OrphanReason::TargetMissing)
    );
    assert_eq!(orphan.owner, user_copy());
    assert_eq!(orphan.target, "eeee000000000000-0000000000000010");
    assert_eq!(orphan.field, "label");
    assert_eq!(
        resolution.remarks().of(codes::OVERRIDES_ORPHANED).count(),
        1,
        "said once for the instance"
    );
    // Kept in its document, which nothing rewrote.
    assert_eq!(
        written(open.document(USER_KEY).ok_or("the user")?)?,
        user_text
    );
    // The object comes back to its source: the override applies again, by itself.
    {
        let base = open.document_mut(BASE_KEY).ok_or("the base")?;
        base.restore_subtree(&removed, None, &types)?;
    }
    let resolution = open.resolve(USER_KEY)?;
    assert_eq!(resolution.orphaned().count(), 0);
    assert!(
        resolution
            .remarks()
            .of(codes::OVERRIDES_ORPHANED)
            .next()
            .is_none()
    );
    let target = t3dd_scene::identity::derived_id(&[user_copy()], base_crate());
    let value = open
        .crate_of(&resolution, target, &mut Handles::default())?
        .ok_or("a crate")?;
    assert_eq!(value.label, "base");
    Ok(())
}

#[test]
fn an_override_of_a_field_the_type_lacks_is_orphaned_and_kept() -> Outcome {
    let mut open = Open::new()?;
    open.open(BASE)?;
    let user = USER.replace("field = \"label\"", "field = \"colour\"");
    open.open(&user)?;
    let resolution = open.resolve(USER_KEY)?;
    let states: Vec<OverrideState> = resolution.overrides().map(|view| view.state).collect();
    assert_eq!(
        states,
        vec![OverrideState::Orphaned(OrphanReason::FieldMissing)]
    );
    Ok(())
}

#[test]
fn components_are_added_and_removed_and_objects_removed() -> Outcome {
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let user = r#"format = "t3dd.scene.v1"
id = "1111000000000000-0000000000000001"

[[object]]
id = "1111000000000000-0000000000000010"
name = "Bare board"
order = "a0"
instance_of = { document = "aaaa000000000000-0000000000000001" }

[[object.override]]
target = "aaaa000000000000-0000000000000010"
component = "test.placement@1"
remove = true

[[object.override]]
target = "aaaa000000000000-0000000000000011"
remove = true

[[object.override]]
target = "aaaa000000000000-0000000000000011"
component = "test.crate@2"
field = "label"
value = "gone"

[[object.override]]
target = "aaaa000000000000-0000000000000010"
component = "test.speed@1"
add = 3.5
"#;
    let key = open.open(user)?;
    let resolution = open.resolve(key)?;
    let instance = id(0x1111_0000_0000_0000, 0x10);
    let derived_board = t3dd_scene::identity::derived_id(&[instance], board());
    let derived_nail = t3dd_scene::identity::derived_id(&[instance], nail());
    assert!(resolution.find(derived_board).is_some());
    assert!(resolution.find(derived_nail).is_none(), "the nail removed");
    let index = resolution.find(derived_board).ok_or("the board")?;
    let mut keys = Vec::new();
    resolution.each_component(index, &open, &mut ValueScratch::new(), &mut |key| {
        keys.push(key)
    })?;
    assert_eq!(keys, vec![open.key::<Crate>()?], "the placement removed");
    let mut placement = Placement::default();
    assert!(!resolution.write_component(
        index,
        open.key::<Placement>()?,
        &open,
        &mut ValueScratch::new(),
        &mut placement,
        &mut Handles::default(),
    )?);
    let by_kind = |kind| {
        resolution
            .overrides()
            .filter(move |view| view.kind == kind)
            .map(|view| view.state)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        by_kind(OverrideKind::RemoveComponent),
        vec![OverrideState::Applied]
    );
    assert_eq!(
        by_kind(OverrideKind::RemoveObject),
        vec![OverrideState::Applied]
    );
    assert_eq!(
        by_kind(OverrideKind::Field),
        vec![OverrideState::Orphaned(OrphanReason::TargetRemoved)]
    );
    // A component of a type the tests do not declare cannot be added: kept, unread.
    assert_eq!(
        by_kind(OverrideKind::AddComponent),
        vec![OverrideState::Unreadable]
    );
    Ok(())
}

#[test]
fn a_component_added_then_set_takes_both() -> Outcome {
    let mut open = Open::new()?;
    open.open(BASE)?;
    let user = r#"format = "t3dd.scene.v1"
id = "2222000000000000-0000000000000001"

[[object]]
id = "2222000000000000-0000000000000010"
order = "a0"
instance_of = { document = "eeee000000000000-0000000000000001" }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.placement@1"
add = { position = [1.0, 2.0, 3.0], rotation = [0.0, 0.0, 0.0, 1.0], scale = [1.0, 1.0, 1.0] }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.placement@1"
field = "scale"
value = [2.0, 2.0, 2.0]
"#;
    let key = open.open(user)?;
    let resolution = open.resolve(key)?;
    let target = t3dd_scene::identity::derived_id(&[id(0x2222_0000_0000_0000, 0x10)], base_crate());
    let index = resolution.find(target).ok_or("the crate")?;
    let mut placement = Placement::default();
    assert!(resolution.write_component(
        index,
        open.key::<Placement>()?,
        &open,
        &mut ValueScratch::new(),
        &mut placement,
        &mut Handles::default(),
    )?);
    assert_eq!(placement.position, [1.0, 2.0, 3.0]);
    assert_eq!(placement.scale, [2.0, 2.0, 2.0]);
    Ok(())
}

#[test]
fn a_missing_source_leaves_its_instance_empty_and_said() -> Outcome {
    let mut open = Open::new()?;
    open.open(USER)?;
    let resolution = open.resolve(USER_KEY)?;
    assert_eq!(resolution.len(), 1, "the instance alone, at its place");
    let missing: Vec<_> = resolution.missing().collect();
    assert_eq!(missing.len(), 1);
    let first = missing.first().ok_or("a source missing")?;
    assert_eq!(first.document, BASE_KEY);
    assert_eq!(first.kind, LinkKind::Instance);
    assert_eq!(first.instance, Some(user_copy()));
    assert_eq!(
        resolution
            .overrides()
            .map(|view| view.state)
            .collect::<Vec<_>>(),
        vec![OverrideState::SourceMissing],
        "kept until the source opens"
    );
    assert_eq!(
        resolution
            .remarks()
            .of(index_codes::DOCUMENT_NOT_FOUND)
            .count(),
        1
    );
    Ok(())
}

#[test]
fn a_variant_unknown_is_said_and_the_instance_resolved() -> Outcome {
    let mut open = three_levels()?;
    open.close(ROOM_KEY);
    open.open(&ROOM.replace("variant = \"loaded\"", "variant = \"empty\""))?;
    let resolution = open.resolve(ROOM_KEY)?;
    assert_eq!(resolution.len(), 4);
    let said: Vec<&str> = resolution
        .remarks()
        .of(codes::VARIANT_UNKNOWN)
        .map(|remark| resolution.remarks().subject(remark))
        .collect();
    assert_eq!(said, vec!["empty"], "said once for the instance");
    let derived_board = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], board());
    let value = open
        .crate_of(&resolution, derived_board, &mut Handles::default())?
        .ok_or("a crate")?;
    assert_eq!(value.mass, 1.0, "no variant weighs it");
    assert_eq!(value.label, "room");
    Ok(())
}

// ---- inclusions ----

#[test]
fn inclusions_keep_their_identities_and_their_settings_are_ignored() -> Outcome {
    let mut open = Open::new()?;
    let terrain = r#"format = "t3dd.scene.v1"
id = "3333000000000000-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 30

[[object]]
id = "3333000000000000-0000000000000010"
name = "Ground"
order = "a0"
"#;
    let level = r#"format = "t3dd.scene.v1"
id = "4444000000000000-0000000000000001"

[[include]]
document = "3333000000000000-0000000000000001"
path = "scenes/terrain.scene.toml"

[[include]]
document = "3333000000000000-0000000000000001"

[[object]]
id = "4444000000000000-0000000000000010"
name = "Sky"
order = "a0"
"#;
    open.open(terrain)?;
    let key = open.open(level)?;
    let resolution = open.resolve(key)?;
    let ids: Vec<StableId> = resolution.objects().map(|object| object.id()).collect();
    assert_eq!(
        ids,
        vec![
            id(0x4444_0000_0000_0000, 0x10),
            id(0x3333_0000_0000_0000, 0x10)
        ],
        "the roots of the document, then those included, once, under their own identities"
    );
    assert!(resolution.objects().all(|object| object.parent().is_none()));
    assert_eq!(resolution.remarks().of(codes::SETTINGS_IGNORED).count(), 1);
    // The links of the level: its inclusions.
    let mut links = Vec::new();
    each_link(open.document(key).ok_or("the level")?, &mut |link| {
        links.push((link.kind, link.document, link.hint.map(str::to_owned)));
    });
    assert_eq!(links.len(), 2);
    assert_eq!(
        links.first(),
        Some(&(
            LinkKind::Include,
            DocumentKey(id(0x3333_0000_0000_0000, 1)),
            Some("scenes/terrain.scene.toml".to_owned())
        ))
    );
    Ok(())
}

// ---- cycles and depth ----

/// A document of key `key` with one instance of `source`.
fn instancing(key: u64, source: u64) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"{key:016x}-0000000000000001\"\n\n[[object]]\nid = \"{key:016x}-0000000000000010\"\norder = \"a0\"\ninstance_of = {{ document = \"{source:016x}-0000000000000001\" }}\n"
    )
}

fn key_of(session: u64) -> DocumentKey {
    DocumentKey(id(session, 1))
}

#[test]
fn a_composition_that_contains_itself_is_refused_with_its_chain() -> Outcome {
    let mut open = Open::new()?;
    open.open(&instancing(0x5555, 0x6666))?;
    open.open(&instancing(0x6666, 0x7777))?;
    open.open(&instancing(0x7777, 0x5555))?;
    // At the opening: the graph of the links.
    let mut graph = CompositionGraph::new();
    for document in &open.documents {
        graph.add_links_of(document);
    }
    let refused = graph.check(key_of(0x5555), MAX_DEPTH);
    assert_eq!(
        refused,
        Err(ComposeError::Cycle {
            document: key_of(0x5555),
            length: 4
        })
    );
    assert_eq!(
        graph.chain(),
        &[
            key_of(0x5555),
            key_of(0x6666),
            key_of(0x7777),
            key_of(0x5555)
        ]
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::COMPOSITION_CYCLE)
    );
    // The resolution refuses it the same way.
    let mut resolver = Resolver::new();
    let refused = open.resolve_with(
        key_of(0x6666),
        MAX_DEPTH,
        &[],
        &mut resolver,
        &mut Resolution::new(),
    );
    assert!(matches!(
        refused,
        Err(ComposeError::Cycle { length: 4, .. })
    ));
    assert_eq!(
        resolver.chain(),
        &[
            key_of(0x6666),
            key_of(0x7777),
            key_of(0x5555),
            key_of(0x6666)
        ]
    );
    // A document that includes itself.
    let mut open = Open::new()?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"8888000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"8888000000000000-0000000000000001\"\n",
    )?;
    let own = DocumentKey(id(0x8888_0000_0000_0000, 1));
    assert!(matches!(
        open.resolve(own),
        Err(ComposeError::Cycle { length: 2, .. })
    ));
    Ok(())
}

#[test]
fn a_nesting_deeper_than_the_bound_is_refused() -> Outcome {
    let mut open = Open::new()?;
    open.open(&instancing(0x1, 0x2))?;
    open.open(&instancing(0x2, 0x3))?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"0000000000000003-0000000000000001\"\n\n[[object]]\nid = \"0000000000000003-0000000000000010\"\norder = \"a0\"\n",
    )?;
    let mut graph = CompositionGraph::new();
    for document in &open.documents {
        graph.add_links_of(document);
    }
    assert_eq!(
        graph.check(key_of(0x1), 2).map(|report| report.depth),
        Ok(2)
    );
    assert_eq!(
        graph.check(key_of(0x1), 1),
        Err(ComposeError::DepthExceeded {
            document: key_of(0x3),
            max_depth: 1
        })
    );
    assert_eq!(graph.chain(), &[key_of(0x1), key_of(0x2), key_of(0x3)]);
    let mut out = Resolution::new();
    let mut resolver = Resolver::new();
    open.resolve_with(key_of(0x1), 2, &[], &mut resolver, &mut out)?;
    assert_eq!(out.len(), 3);
    let refused = open.resolve_with(key_of(0x1), 1, &[], &mut resolver, &mut out);
    assert_eq!(
        refused,
        Err(ComposeError::DepthExceeded {
            document: key_of(0x3),
            max_depth: 1
        })
    );
    assert_eq!(resolver.chain(), &[key_of(0x1), key_of(0x2), key_of(0x3)]);
    Ok(())
}

// ---- the catalog ----

#[test]
fn catalog_grows_past_capacity() -> Outcome {
    let limits = CatalogLimits {
        capacity: 16,
        limit: 40,
    };
    // The catalog of the state of the module, its room reserved when it is switched on.
    let mut state = SceneCatalog::new(limits);
    assert_eq!(state.documents.capacity(), 16);
    let catalog: &mut DocumentCatalog = &mut state.documents;
    // Within its room, an opening allocates nothing.
    let mut opened = Vec::with_capacity(64);
    let mut result = Ok(());
    let counted = allocation_counter::measure(|| {
        for rank in 0..16 {
            match catalog.open(key_of(0x9000 + rank)) {
                Ok(found) => opened.push(found),
                Err(error) => result = Err(error),
            }
        }
    })
    .count_total;
    result?;
    assert_eq!(counted, 0);
    assert!(
        opened
            .iter()
            .all(|found| found.new && found.grown.is_none())
    );
    // Past it, the table doubles, said once.
    let seventeenth = catalog.open(key_of(0x9100))?;
    assert_eq!(seventeenth.grown, Some(32));
    assert_eq!(catalog.capacity(), 32);
    for rank in 1..16 {
        assert_eq!(catalog.open(key_of(0x9100 + rank))?.grown, None);
    }
    assert_eq!(catalog.open(key_of(0x9200))?.grown, Some(64));
    // A source opened again is shared: one entry, one user more.
    let again = catalog.open(key_of(0x9000))?;
    assert!(!again.new);
    assert_eq!(Some(again.id), opened.first().map(|found| found.id));
    assert_eq!(catalog.users(again.id), 2);
    assert_eq!(catalog.len(), 33);
    // Past the bound: refused, nothing opened half.
    for rank in 1..8 {
        catalog.open(key_of(0x9200 + rank))?;
    }
    assert_eq!(catalog.len(), 40);
    let refused = catalog.open(key_of(0x9300));
    assert_eq!(
        refused,
        Err(ComposeError::TooManyDocuments {
            count: 40,
            limit: 40
        })
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::TOO_MANY_DOCUMENTS)
    );
    assert_eq!(catalog.len(), 40);
    assert_eq!(catalog.find(key_of(0x9300)), None);
    // Closed by its last user, a document leaves; its handle is stale.
    assert!(!catalog.close(again.id));
    assert!(catalog.close(again.id));
    assert_eq!(catalog.key(again.id), None);
    assert_eq!(catalog.len(), 39);
    let back = catalog.open(key_of(0x9000))?;
    assert!(back.new);
    assert_ne!(back.id, again.id, "a new generation");
    Ok(())
}

// ---- deferred ----

#[test]
fn deferred_subtree_not_projected_until_added() -> Outcome {
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let level = r#"format = "t3dd.scene.v1"
id = "abab000000000000-0000000000000001"

[[object]]
id = "abab000000000000-0000000000000010"
name = "Far wing"
order = "a0"
load = "deferred"

[[object]]
id = "abab000000000000-0000000000000011"
name = "Far board"
parent = "abab000000000000-0000000000000010"
order = "a0"
instance_of = { document = "aaaa000000000000-0000000000000001" }

[[object]]
id = "abab000000000000-0000000000000012"
name = "Near"
order = "a1"
"#;
    let key = open.open(level)?;
    // The deferred subtree names no source to open.
    let mut links = Vec::new();
    each_link(open.document(key).ok_or("the level")?, &mut |link| {
        links.push(link.document);
    });
    assert!(links.is_empty(), "{links:?}");
    // Without its source, nothing is missing: it is not projected.
    open.close(BOARD_KEY);
    let resolution = open.resolve(key)?;
    let ids: Vec<StableId> = resolution.objects().map(|object| object.id()).collect();
    assert_eq!(ids, vec![id(0xabab_0000_0000_0000, 0x12)]);
    assert_eq!(resolution.deferred(), &[id(0xabab_0000_0000_0000, 0x10)]);
    assert_eq!(resolution.missing().count(), 0);
    assert_eq!(resolution.documents(), &[key]);
    // Projected on demand: the source is needed now.
    let wing = [id(0xabab_0000_0000_0000, 0x10)];
    let mut out = Resolution::new();
    open.resolve_with(key, MAX_DEPTH, &wing, &mut Resolver::new(), &mut out)?;
    assert_eq!(
        out.missing()
            .map(|missing| missing.document)
            .collect::<Vec<_>>(),
        vec![BOARD_KEY]
    );
    open.open(BOARD)?;
    open.resolve_with(key, MAX_DEPTH, &wing, &mut Resolver::new(), &mut out)?;
    assert_eq!(
        out.len(),
        5,
        "the wing, its board, the board's two objects, the near one"
    );
    assert!(out.deferred().is_empty());
    Ok(())
}

// ---- the resolved form ----

#[test]
fn the_resolved_form_has_a_stable_fingerprint_per_object_and_its_types() -> Outcome {
    let mut open = three_levels()?;
    let hashes = |open: &Open| -> Result<
        Vec<(StableId, t3dd_collections::ContentHash)>,
        Box<dyn std::error::Error>,
    > {
        let resolution = open.resolve(ROOM_KEY)?;
        let mut scratch = ValueScratch::new();
        let mut all = Vec::new();
        for (index, object) in resolution.objects().enumerate() {
            let index = u32::try_from(index)?;
            all.push((
                object.id(),
                resolution.content_hash(index, open, &open.types, &mut scratch)?,
            ));
        }
        Ok(all)
    };
    let first = hashes(&open)?;
    assert_eq!(
        first,
        hashes(&open)?,
        "the same content, the same fingerprints"
    );
    let distinct: std::collections::BTreeSet<_> = first.iter().map(|(_, hash)| *hash).collect();
    assert_eq!(distinct.len(), first.len());
    // The room relabels the board: its fingerprint changes, the nail's does not.
    open.close(ROOM_KEY);
    open.open(&ROOM.replace("value = \"room\"", "value = \"hall\""))?;
    let second = hashes(&open)?;
    let derived_board = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], board());
    let derived_nail = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], nail());
    let of = |all: &[(StableId, t3dd_collections::ContentHash)], id: StableId| {
        all.iter()
            .find(|(found, _)| *found == id)
            .map(|(_, hash)| *hash)
    };
    assert_ne!(of(&first, derived_board), of(&second, derived_board));
    assert_eq!(of(&first, derived_nail), of(&second, derived_nail));
    // The types it uses.
    let resolution = open.resolve(ROOM_KEY)?;
    let mut used = Vec::new();
    resolution.types_used(&open, &mut ValueScratch::new(), &mut used)?;
    let mut expected = vec![open.key::<Crate>()?, open.key::<Placement>()?];
    expected.sort_unstable();
    assert_eq!(used, expected);
    Ok(())
}

// ---- detachment ----

#[test]
fn a_detachment_copies_the_instance_with_its_overrides() -> Outcome {
    let open = three_levels()?;
    let resolution = open.resolve(ROOM_KEY)?;
    let mut ids = IdSource::new(SessionSeed(0x0123_4567), 1)?;
    let mut plan = DetachPlan::new();
    plan.plan(&resolution, &open, room_shelf(), &mut ids)?;
    assert_eq!(plan.instance(), Some(room_shelf()));
    let entries = plan.entries();
    assert_eq!(entries.len(), 3, "the shelf's board, the board, the nail");
    assert!(
        entries.iter().all(|entry| !entry.id.is_derived()),
        "drawn, not derived"
    );
    let first = entries.first().ok_or("a copy")?;
    assert_eq!(
        first.parent, None,
        "a root of the composition goes under the instance"
    );
    let board_copy = entries.get(1).ok_or("the board")?;
    assert_eq!(board_copy.parent, Some(first.id));
    let nail_copy = entries.get(2).ok_or("the nail")?;
    assert_eq!(nail_copy.parent, Some(board_copy.id));
    // The values of the copies: overrides applied, references to the copies.
    let mut handles = Handles::default();
    let mut value = Crate::default();
    {
        let mut copies = plan.ids(&mut handles);
        resolution.write_component(
            board_copy.object,
            open.key::<Crate>()?,
            &open,
            &mut ValueScratch::new(),
            &mut value,
            &mut copies,
        )?;
    }
    assert_eq!(value.label, "room");
    assert_eq!(value.mass, 9.0);
    assert_eq!(handles.id(value.target), Some(nail_copy.id));
    assert_eq!(plan.kept(), 0);
    // An object that is no instance of the document resolved is refused.
    let derived_board = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], board());
    assert_eq!(
        plan.plan(&resolution, &open, derived_board, &mut ids),
        Err(ComposeError::NotAnInstance(derived_board))
    );
    Ok(())
}

// ---- the keys of composition, read and written by the document ----

#[test]
fn the_document_reads_and_writes_the_keys_of_composition() -> Outcome {
    let mut open = three_levels()?;
    let mut room = open.take(ROOM_KEY).ok_or("the room")?;
    let before = written(&room)?;
    let shelf = room.find(room_shelf()).ok_or("the shelf")?;
    // Read.
    assert_eq!(
        room.instance_of(shelf),
        Some(InstanceLink {
            document: SHELF_KEY,
            hint: Some("scenes/shelf.scene.toml")
        })
    );
    assert_eq!(room.variant(shelf), Some("loaded"));
    assert_eq!(room.load(shelf), LoadMode::Eager);
    let targets: Vec<Option<&str>> = room
        .overrides(shelf)
        .map(|table| table.text("target"))
        .collect();
    assert_eq!(
        targets,
        vec![Some(
            "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010"
        )]
    );
    assert_eq!(room.instances().collect::<Vec<_>>(), vec![shelf]);
    // Another source, no variant: written, then given back to the same bytes.
    let mut replaced = KeysReplaced::default();
    room.set_instance(
        shelf,
        Some(InstanceLink {
            document: BOARD_KEY,
            hint: Some("scenes/board.scene.toml"),
        }),
        None,
        &mut replaced,
    )?;
    assert_eq!(replaced.variant(), Some("loaded"));
    assert_eq!(
        replaced.instance_of().map(|link| link.document),
        Some(SHELF_KEY)
    );
    assert_eq!(replaced.override_count(), 1);
    let changed = written(&room)?;
    assert!(changed.contains(
        "instance_of = { document = \"aaaa000000000000-0000000000000001\", path = \"scenes/board.scene.toml\" }"
    ));
    assert!(!changed.contains("variant ="));
    assert_eq!(room.overrides(shelf).count(), 1, "its overrides stay");
    // What it wrote reads back as it is.
    assert_eq!(written(&reread(&open, &changed)?)?, changed);
    room.restore_keys(shelf, &replaced)?;
    assert_eq!(written(&room)?, before);
    // An override set, then set again in its place, then removed.
    room.set_override(
        shelf,
        "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
        Some("test.crate@2"),
        Some("label"),
        OverrideChange::Value("\"bent\""),
        &mut replaced,
    )?;
    let mut again = KeysReplaced::default();
    room.set_override(
        shelf,
        "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
        Some("test.crate@2"),
        Some("label"),
        OverrideChange::Value("\"straight\""),
        &mut again,
    )?;
    assert_eq!(room.overrides(shelf).count(), 2, "set again in its place");
    let set = written(&room)?;
    assert!(set.contains("value = \"straight\"") && !set.contains("\"bent\""));
    assert_eq!(written(&reread(&open, &set)?)?, set);
    open.documents.push(reread(&open, &set)?);
    let nail_seen = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], nail());
    let value = open
        .crate_of(&open.resolve(ROOM_KEY)?, nail_seen, &mut Handles::default())?
        .ok_or("a crate")?;
    assert_eq!(value.label, "straight");
    open.close(ROOM_KEY);
    let mut removed = KeysReplaced::default();
    room.remove_override(
        shelf,
        OverrideSelector::Matching {
            target: "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
            component: None,
            field: None,
        },
        &mut removed,
    )?;
    assert_eq!(removed.removed(), 1);
    room.remove_override(shelf, OverrideSelector::All, &mut removed)?;
    assert_eq!(removed.removed(), 1);
    assert_eq!(room.overrides(shelf).count(), 0);
    room.restore_keys(shelf, &replaced)?;
    assert_eq!(written(&room)?, before, "given back whole, the first keys");
    // A component removed by an override, and the object removed.
    room.set_override(
        shelf,
        "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
        None,
        None,
        OverrideChange::Remove,
        &mut replaced,
    )?;
    assert!(written(&room)?.contains("remove = true"));
    room.restore_keys(shelf, &replaced)?;
    assert_eq!(written(&room)?, before);
    // A removal of nothing changes nothing, and giving it back neither.
    room.remove_override(
        shelf,
        OverrideSelector::Matching {
            target: "nothing",
            component: None,
            field: None,
        },
        &mut removed,
    )?;
    assert_eq!(removed.removed(), 0);
    room.restore_keys(shelf, &removed)?;
    assert_eq!(written(&room)?, before);
    Ok(())
}

#[test]
fn an_object_read_only_keeps_its_keys() -> Outcome {
    let mut open = Open::new()?;
    // The shelf twice: its identity twice in the document makes it read only.
    let block = ROOM.split_once("[[object]]").ok_or("an object")?.1;
    let key = open.open(&format!("{ROOM}\n[[object]]{block}"))?;
    let room = open.document_mut(key).ok_or("the room")?;
    let shelf = room.find(room_shelf()).ok_or("the shelf")?;
    assert!(room.is_read_only(shelf));
    let refused = room.set_instance(shelf, None, None, &mut KeysReplaced::default());
    assert_eq!(refused, Err(DocumentError::ReadOnly));
    Ok(())
}

#[test]
fn writing_the_keys_allocates_nothing_once_warm() -> Outcome {
    let mut open = three_levels()?;
    let mut room = open.take(ROOM_KEY).ok_or("the room")?;
    let shelf = room.find(room_shelf()).ok_or("the shelf")?;
    let mut replaced = KeysReplaced::default();
    let mut result: Result<(), DocumentError> = Ok(());
    let cycle = |room: &mut Document, replaced: &mut KeysReplaced| -> Result<(), DocumentError> {
        room.set_instance(
            shelf,
            Some(InstanceLink {
                document: BOARD_KEY,
                hint: Some("scenes/board.scene.toml"),
            }),
            Some("plain"),
            replaced,
        )?;
        room.restore_keys(shelf, replaced)?;
        room.set_override(
            shelf,
            "aaaa000000000000-0000000000000010",
            Some("test.crate@2"),
            Some("mass"),
            OverrideChange::Value("3.0"),
            replaced,
        )?;
        room.restore_keys(shelf, replaced)?;
        room.remove_override(shelf, OverrideSelector::All, replaced)?;
        room.restore_keys(shelf, replaced)
    };
    for _ in 0..64 {
        cycle(&mut room, &mut replaced)?;
    }
    let counted = allocation_counter::measure(|| {
        for _ in 0..64 {
            if let Err(error) = cycle(&mut room, &mut replaced) {
                result = Err(error);
            }
        }
    })
    .count_total;
    result?;
    assert_eq!(counted, 0);
    assert_eq!(written(&room)?, ROOM);
    Ok(())
}

/// Reads `text` with the types of `open`, as a document of its own.
fn reread(open: &Open, text: &str) -> Result<Document, Box<dyn std::error::Error>> {
    let context = DocumentRead {
        types: &open.types,
        migrations: &open.migrations,
        limits: LIMITS,
    };
    let mut document = Document::new();
    document.read(
        text,
        &context,
        &mut RecordReader::new(),
        &mut ReadReport::new(),
    )?;
    Ok(document)
}

// ---- an object added under an object of a composition ----

/// The room, with a lamp of its own under the shelf and a bracket added under the board two
/// levels down: its parent is the identity the board has in the room.
fn room_with_additions() -> String {
    let board_seen = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], board());
    format!(
        "{ROOM}\n[[object]]\nid = \"cccc000000000000-0000000000000040\"\nname = \"Lamp\"\nparent = \"cccc000000000000-0000000000000030\"\norder = \"a0\"\n\n[[object]]\nid = \"cccc000000000000-0000000000000041\"\nname = \"Bracket\"\nparent = \"{board_seen}\"\norder = \"a0\"\n\n[object.\"test.crate@2\"]\nlabel = \"bracket\"\nmass = 0.5\n"
    )
}

#[test]
fn an_object_added_under_a_composition_object_goes_under_it() -> Outcome {
    let mut open = three_levels()?;
    open.close(ROOM_KEY);
    open.open(&room_with_additions())?;
    let resolution = open.resolve(ROOM_KEY)?;
    let board_seen = t3dd_scene::identity::derived_id(&[room_shelf(), shelf_board()], board());
    let lamp = id(0xcccc_0000_0000_0000, 0x40);
    let bracket = id(0xcccc_0000_0000_0000, 0x41);
    let ids: Vec<StableId> = resolution.objects().map(|object| object.id()).collect();
    // The composition first under the instance, then its own child; the bracket, a root of
    // its document met after them, under the board it names.
    let at = |wanted: StableId| ids.iter().position(|&found| found == wanted);
    assert!(at(board_seen) < at(bracket));
    assert!(at(board_seen) < at(lamp) && at(lamp) < at(bracket));
    let object = resolution
        .object(resolution.find(bracket).ok_or("the bracket")?)
        .ok_or("an object")?;
    assert_eq!(object.parent(), Some(board_seen));
    assert_eq!(resolution.added().len(), 1);
    // A parent that never comes leaves it a root, as the document does.
    open.close(BOARD_KEY);
    let resolution = open.resolve(ROOM_KEY)?;
    let object = resolution
        .object(resolution.find(bracket).ok_or("the bracket")?)
        .ok_or("an object")?;
    assert_eq!(object.parent(), None);
    assert!(resolution.added().is_empty());
    Ok(())
}

// ---- the detachment, applied and undone ----

#[test]
fn a_detachment_is_undone_byte_for_byte() -> Outcome {
    let mut open = three_levels()?;
    open.close(ROOM_KEY);
    open.open(&room_with_additions())?;
    let resolution = open.resolve(ROOM_KEY)?;
    let mut room = open.take(ROOM_KEY).ok_or("the room")?;
    let before = written(&room)?;
    let mut ids = IdSource::new(SessionSeed(0x0123_4567), 1)?;
    let mut plan = DetachPlan::new();
    plan.plan(&resolution, &open, room_shelf(), &mut ids)?;
    let from = DetachSources {
        resolution: &resolution,
        sources: &open,
        types: &open.types,
    };
    let mut undo = Detached::new();
    let mut scratch = ValueScratch::new();
    plan.apply(&from, &mut room, &mut scratch, &mut undo)?;
    let shelf = room.find(room_shelf()).ok_or("the shelf")?;
    assert_eq!(room.instance_of(shelf), None, "the link is cut");
    assert_eq!(room.variant(shelf), None);
    assert_eq!(room.overrides(shelf).count(), 0);
    let entries = plan.entries();
    let copy_of = |rank: usize| entries.get(rank).map(|entry| entry.id).ok_or("a copy");
    let (shelf_board_copy, board_copy, nail_copy) = (copy_of(0)?, copy_of(1)?, copy_of(2)?);
    assert_eq!(undo.tops(), &[shelf_board_copy]);
    // The composition's roots first under the instance, then its own child.
    let children: Vec<StableId> = room
        .children(Some(shelf))
        .filter_map(|child| room.id(child))
        .collect();
    assert_eq!(
        children,
        vec![shelf_board_copy, id(0xcccc_0000_0000_0000, 0x40)]
    );
    // The copies hold their values, overrides applied, references to the copies.
    let board_slot = room.find(board_copy).ok_or("the board copy")?;
    let crate_key = open.key::<Crate>()?;
    let value = room
        .component(board_slot, crate_key)
        .and_then(|value| t3dd_reflect::value_as::<Crate>(value))
        .ok_or("the crate of the board")?;
    assert_eq!(value.label, "room");
    assert_eq!(value.mass, 9.0);
    assert_eq!(
        value.target.and_then(|handle| room.referenced(handle)),
        Some(nail_copy)
    );
    assert_eq!(room.name(board_slot), Some("Board"));
    // The bracket moved under the copy of the board.
    let bracket = room
        .find(id(0xcccc_0000_0000_0000, 0x41))
        .ok_or("the bracket")?;
    assert_eq!(room.parent(bracket), Some(board_slot));
    let detached = written(&room)?;
    assert!(!detached.contains("instance_of"));
    assert_eq!(
        written(&reread(&open, &detached)?)?,
        detached,
        "a document like any other"
    );
    // Undone: the same bytes.
    undo.revert(&mut room, &open.types)?;
    assert_eq!(written(&room)?, before);
    assert!(room.find(board_copy).is_none());
    // Done again, undone again: the buffers kept.
    plan.apply(&from, &mut room, &mut scratch, &mut undo)?;
    undo.revert(&mut room, &open.types)?;
    assert_eq!(written(&room)?, before);
    Ok(())
}

#[test]
fn a_detachment_that_would_lose_kept_blocks_is_refused() -> Outcome {
    let mut open = Open::new()?;
    open.open(&BASE.replace(
        "[object.\"test.crate@2\"]",
        "[object.\"absent.thing@1\"]\nlevel = 1\n\n[object.\"test.crate@2\"]",
    ))?;
    open.open(USER)?;
    let resolution = open.resolve(USER_KEY)?;
    let mut user = open.take(USER_KEY).ok_or("the user")?;
    let before = written(&user)?;
    let mut plan = DetachPlan::new();
    plan.plan(
        &resolution,
        &open,
        user_copy(),
        &mut IdSource::new(SessionSeed(7), 1)?,
    )?;
    assert_eq!(plan.kept(), 1);
    let from = DetachSources {
        resolution: &resolution,
        sources: &open,
        types: &open.types,
    };
    let refused = plan.apply(
        &from,
        &mut user,
        &mut ValueScratch::new(),
        &mut Detached::new(),
    );
    assert_eq!(refused, Err(ComposeError::DetachWouldLose(1)));
    assert_eq!(written(&user)?, before, "nothing changed");
    Ok(())
}

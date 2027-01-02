//! The tests of the compositions (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.9, §3.10, §3.17, §3.20, §12; lot
//! scene-L3): instances and their overrides at any depth, variants, inclusions; a value an
//! instance pinned keeps it when its source changes; an override whose target leaves its
//! source is orphaned, kept, and applies again when the target comes back; a composition that
//! contains itself, or nested too deep, is refused with its chain; the catalog grows past its
//! room, said, and refuses past its bound; a deferred subtree opens no source until it is
//! projected; a detachment copies an instance, overrides applied, under new identities; a
//! link finds its document by identity when the file is renamed or moved.

#![cfg(feature = "engine")]

#[path = "common/placement.rs"]
mod placement;
#[path = "common/written.rs"]
mod written;

use t3dd_base::test_support::{Outcome, allocations_of, handle_at};

use placement::Placement;
use t3dd_base::{HasErrorCode, IdSource, RawHandle, SessionSeed, StableId};
use t3dd_ecs::test_support::types_of;
use t3dd_ecs::{Component, ComponentDecl, ComponentKey, ComponentSet, EcsError, FrozenTypes, Role};
use t3dd_scene::compose::{
    CatalogLimits, ComposeError, CompositionGraph, CompositionSources, DetachPlan, DetachSources,
    Detached, DocumentCatalog, LinkKind, OrphanReason, OverrideKind, OverrideState, Resolution,
    ResolveContext, ResolveLimits, Resolver, ValueScratch, codes, each_link,
};
use t3dd_scene::document::{
    Document, DocumentError, DocumentKey, InstanceLink, KeysReplaced, OverrideAddress,
    OverrideEdit, Removed, Replaced,
};
use t3dd_scene::format::syntax::{LoadMode, SceneText};
use t3dd_scene::format::{EntityIds, SceneError};
use t3dd_scene::identity::derived_id;
use t3dd_scene::index::DocumentIndex;
use t3dd_scene::index::codes as index_codes;
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::settings::SceneDocumentsSettings;
use t3dd_scene::state::SceneCatalog;

use t3dd_scene::test_support::MemoryFiles;
use t3dd_scene::test_support::open_document;
use written::written;

/// A crate: a label, a mass, a count, and a reference to another object.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.crate", version = 2)]
struct Crate {
    label: String,
    mass: f32,
    count: u64,
    target: Option<RawHandle>,
}

impl Component for Crate {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Crate>().with_role(Role::Authored);
}

/// A pin, inside a hinge.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.pin")]
struct Pin {
    length: f32,
}

/// A hinge, whose pin a step renamed twice.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.hinge", version = 3)]
struct Hinge {
    pin: Pin,
}

impl Component for Hinge {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Hinge>().with_role(Role::Authored);
}

/// A link to another object, in a component of its own.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.link")]
struct Link {
    to: Option<RawHandle>,
}

impl Component for Link {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Link>().with_role(Role::Authored);
}

/// A reference in a tuple of one field: the format writes it as that field alone.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.held")]
struct Held(Option<RawHandle>);

/// A reference held in a tuple, in a component of its own.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.held_link")]
struct HeldLink {
    held: Held,
}

impl Component for HeldLink {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<HeldLink>().with_role(Role::Authored);
}

/// Two references, by rank; a default of its own, for a reference has none.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "test.ends")]
struct Ends(RawHandle, RawHandle);

impl Default for Ends {
    fn default() -> Self {
        let none = handle_at(0);
        Self(none, none)
    }
}

/// Two references in a tuple, in a component of its own.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.ends_link")]
struct EndsLink {
    ends: Ends,
}

impl Component for EndsLink {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<EndsLink>().with_role(Role::Authored);
}

/// A reference in a tuple of one field a step renamed: `hold` at version 1, `held` since
/// version 2.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.held_twin", version = 2)]
struct HeldTwin {
    held: Held,
}

impl Component for HeldTwin {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<HeldTwin>().with_role(Role::Authored);
}

/// A reference beside a pair whose empty optional reference the format cannot write in a
/// list: a value of its default cannot be written.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.loose_link")]
struct LooseLink {
    to: Option<RawHandle>,
    spare: Pair,
}

impl Component for LooseLink {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<LooseLink>().with_role(Role::Authored);
}

/// A pair a step renamed: `couple` at version 1, `pair` since version 2.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.twin_link", version = 2)]
struct TwinLink {
    pair: Pair,
}

impl Component for TwinLink {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<TwinLink>().with_role(Role::Authored);
}

/// A reference and a count, by rank: the format writes them as a list.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.pair")]
struct Pair(Option<RawHandle>, u32);

/// A reference held in a tuple of two fields, in a component of its own.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.pair_link")]
struct PairLink {
    pair: Pair,
}

impl Component for PairLink {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<PairLink>().with_role(Role::Authored);
}

static TEST_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[
        Crate::DECL,
        Placement::DECL,
        Hinge::DECL,
        Link::DECL,
        HeldLink::DECL,
        PairLink::DECL,
        EndsLink::DECL,
        TwinLink::DECL,
        HeldTwin::DECL,
        LooseLink::DECL,
    ],
};

/// A type of a module that starts before the one of the tests.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "early.thing")]
struct EarlyThing {
    level: u32,
}

impl Component for EarlyThing {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<EarlyThing>().with_role(Role::Authored);
}

/// A module started first, of one type, in place of the hinge: with the module after it, as
/// many types as the tests, under other keys.
static EARLY_TYPES: ComponentSet = ComponentSet {
    module: "early",
    components: &[EarlyThing::DECL],
};

/// The crate, the placement and the links, in the module that starts after it.
static LATE_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[
        Crate::DECL,
        Placement::DECL,
        Link::DECL,
        HeldLink::DECL,
        PairLink::DECL,
        EndsLink::DECL,
        TwinLink::DECL,
        HeldTwin::DECL,
        LooseLink::DECL,
    ],
};

/// The component types of the tests, frozen.
fn types() -> Result<FrozenTypes, EcsError> {
    types_of(&[&TEST_TYPES])
}

/// Other types, as many as those of the tests: the early thing in place of the hinge, in a
/// module started first; the key of the crate is another.
fn reversed_types() -> Result<FrozenTypes, EcsError> {
    types_of(&[&EARLY_TYPES, &LATE_TYPES])
}

/// The default of `scene.composition.max_depth`.
fn max_depth() -> u32 {
    ResolveLimits::default().max_depth()
}

/// The identity `<session>-<rank>` of the tests.
fn id(session: u64, rank: u64) -> StableId {
    StableId::from_parts(session, rank)
}

/// The documents of a test, open, and what reads them.
struct Open {
    types: FrozenTypes,
    migrations: MigrationRegistry,
    documents: Vec<Document>,
    /// `scene.composition.decoded_keep_ratio`.
    keep_ratio: u32,
}

impl Open {
    fn new() -> Outcome<Self> {
        Ok(Self {
            types: types()?,
            migrations: MigrationRegistry::new(),
            documents: Vec::new(),
            keep_ratio: ResolveLimits::default().decoded_keep_ratio(),
        })
    }

    /// Opens `text`; its key.
    fn open(&mut self, text: &str) -> Outcome<DocumentKey> {
        let document = reread(self, text)?;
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
            // A bound the setting refuses is said as a depth refused for this document: the
            // tests ask depths within the range.
            limits: ResolveLimits::new(max_depth, self.keep_ratio).map_err(|_| {
                ComposeError::DepthExceeded {
                    document: root,
                    max_depth,
                }
            })?,
            expanded,
            delta: None,
        };
        resolver.resolve(root, &context, out)
    }

    fn resolve(&self, root: DocumentKey) -> Result<Resolution, ComposeError> {
        let mut out = Resolution::new();
        self.resolve_with(root, max_depth(), &[], &mut Resolver::new(), &mut out)?;
        Ok(out)
    }

    fn key<T: t3dd_ecs::Component>(&self) -> Outcome<ComponentKey> {
        Ok(self.types.key_of::<T>().ok_or("a type of the tests")?)
    }

    /// The crate of the object `object` of `resolution`, its references given by `ids`.
    fn crate_of(
        &self,
        resolution: &Resolution,
        object: StableId,
        ids: &mut dyn EntityIds,
    ) -> Outcome<Option<Crate>> {
        let index = resolution
            .find(object)
            .ok_or("an object of the resolution")?;
        let mut value = Crate::default();
        let found = resolution.write_component(
            (index, self.key::<Crate>()?),
            &self.types,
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

/// Plans in `plan` the detachment of `instance`, an object of `document` resolved into
/// `resolution` with the sources of `open`.
fn plan_in(
    plan: &mut DetachPlan,
    (open, resolution, document): (&Open, &Resolution, &Document),
    instance: StableId,
    ids: &mut IdSource,
) -> Result<(), ComposeError> {
    let from = DetachSources {
        resolution,
        sources: open,
        types: &open.types,
    };
    plan.plan(&from, document, instance, ids, &mut ValueScratch::new())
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
        Some(handle_at(u32::try_from(at).ok()?))
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        self.0.get(handle.index() as usize).copied()
    }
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
target = "aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "mass"
value = 5.0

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

fn three_levels() -> Outcome<Open> {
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
    let derived_board = derived_id(&[room_shelf(), shelf_board()], board());
    let derived_nail = derived_id(&[room_shelf(), shelf_board()], nail());
    let ids: Vec<StableId> = resolution.objects().map(|object| object.id()).collect();
    assert_eq!(
        ids,
        vec![
            room_shelf(),
            derived_id(&[room_shelf()], shelf_board()),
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
    // shelf's own override on the board is weaker than both: the label, set by all three, is
    // the room's; the mass, set by the variant and by the shelf only, the variant's.
    let mut handles = Handles::default();
    let value = open
        .crate_of(&resolution, derived_board, &mut handles)?
        .ok_or("the board has its crate")?;
    assert_eq!(value.label, "room");
    assert_eq!(
        value.mass, 9.0,
        "the variant chosen by the room, over the shelf's 5"
    );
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
    assert_eq!(resolution.overrides().count(), 6);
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
    let target = derived_id(&[user_copy()], base_crate());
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
    let target = derived_id(&[user_copy()], base_crate());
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
    let derived_board = derived_id(&[instance], board());
    let derived_nail = derived_id(&[instance], nail());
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
        (index, open.key::<Placement>()?),
        &open.types,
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
    let target = derived_id(&[id(0x2222_0000_0000_0000, 0x10)], base_crate());
    let index = resolution.find(target).ok_or("the crate")?;
    let mut placement = Placement::default();
    assert!(resolution.write_component(
        (index, open.key::<Placement>()?),
        &open.types,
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
    let derived_board = derived_id(&[room_shelf(), shelf_board()], board());
    let value = open
        .crate_of(&resolution, derived_board, &mut Handles::default())?
        .ok_or("a crate")?;
    assert_eq!(
        value.mass, 5.0,
        "no variant weighs it: the shelf's own mass"
    );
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

// ---- links held by identity: a file renamed or moved breaks none ----

/// A level that includes the terrain and holds an instance of the crate, both named by their
/// identity, with the paths their files had when the level was written.
const LINKED_LEVEL: &str = r#"format = "t3dd.scene.v1"
id = "5555000000000000-0000000000000001"

[[include]]
document = "3333000000000000-0000000000000001"
path = "scenes/terrain.scene.toml"

[[object]]
id = "5555000000000000-0000000000000010"
name = "Copy"
order = "a0"
instance_of = { document = "eeee000000000000-0000000000000001", path = "scenes/props/crate.scene.toml" }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.crate@2"
field = "label"
value = "kept"
"#;

/// The terrain the level includes.
const LINKED_TERRAIN: &str = r#"format = "t3dd.scene.v1"
id = "3333000000000000-0000000000000001"

[[object]]
id = "3333000000000000-0000000000000010"
name = "Ground"
order = "a0"
"#;

/// The source of the instance, once its crate is renamed and moved under a new pallet.
const CRATE_RENAMED_AND_MOVED: &str = r#"format = "t3dd.scene.v1"
id = "eeee000000000000-0000000000000001"

[[object]]
id = "eeee000000000000-0000000000000020"
name = "Pallet"
order = "a0"

[[object]]
id = "eeee000000000000-0000000000000010"
name = "Box"
parent = "eeee000000000000-0000000000000020"
order = "a0"

[object."test.crate@2"]
label = "base"
mass = 1.0
"#;

/// Another document, written later at the path the crate's file had: the hint of the level
/// now names it.
const AT_THE_OLD_PATH: &str = r#"format = "t3dd.scene.v1"
id = "6666000000000000-0000000000000001"

[[object]]
id = "6666000000000000-0000000000000010"
name = "Crate"
order = "a0"

[object."test.crate@2"]
label = "another"
mass = 7.0
"#;

/// Opens the level of `files` and its links, through an index built now (`open_links_of`).
fn open_linked_level(files: &mut MemoryFiles) -> Outcome<(Open, DocumentKey, Vec<String>)> {
    let mut index = DocumentIndex::new();
    let report = index.build(&["scenes"], files);
    assert!(report.unreadable.is_empty(), "{:?}", report.unreadable);
    open_links_of(LEVEL_PATH, &mut index, files)
}

/// Opens the document at `path`, then each of its links through `index`, and checks that the
/// document opened carries the identity the link names: the documents open, the key of the
/// first, and the path found for each link.
fn open_links_of(
    path: &str,
    index: &mut DocumentIndex,
    files: &mut MemoryFiles,
) -> Outcome<(Open, DocumentKey, Vec<String>)> {
    let mut open = Open::new()?;
    let level = open.open(files.text(path).ok_or("the level")?)?;
    let mut links = Vec::new();
    each_link(open.document(level).ok_or("the level")?, &mut |link| {
        links.push((link.document, link.hint.map(str::to_owned)));
    });
    let mut found = Vec::new();
    for (document, hint) in links {
        let mut text = SceneText::default();
        let path = index
            .open(document, hint.as_deref(), files, &mut text)?
            .to_owned();
        assert_eq!(open.open(&text.text)?, document, "{path}");
        found.push(path);
    }
    Ok((open, level, found))
}

/// The path of the level, which does not move.
const LEVEL_PATH: &str = "scenes/levels/level.scene.toml";

/// The index is built once, when the session begins. A level is open; the files it links to are
/// renamed and moved, another document written at an old path; another level linked to them is
/// then opened: each of its links opens the file of its identity at its new place, and a file
/// removed is not found, whatever lies at its old path.
#[test]
fn rename_during_session_keeps_links() -> Outcome {
    const OTHER_PATH: &str = "scenes/levels/other.scene.toml";
    let other = LINKED_LEVEL.replace("5555000000000000", "6666000000000000");
    let mut files = MemoryFiles::new(&[
        (LEVEL_PATH, LINKED_LEVEL),
        (OTHER_PATH, &other),
        ("scenes/terrain.scene.toml", LINKED_TERRAIN),
        ("scenes/props/crate.scene.toml", BASE),
    ]);
    let mut index = DocumentIndex::new();
    index.build(&["scenes"], &mut files);
    let (_, _, found) = open_links_of(LEVEL_PATH, &mut index, &mut files)?;
    assert_eq!(
        found,
        ["scenes/terrain.scene.toml", "scenes/props/crate.scene.toml"]
    );
    let mut files = MemoryFiles::new(&[
        (LEVEL_PATH, LINKED_LEVEL),
        (OTHER_PATH, &other),
        ("scenes/ground/terrain v2.scene.toml", LINKED_TERRAIN),
        ("scenes/archive/old crate.scene.toml", BASE),
        ("scenes/props/crate.scene.toml", AT_THE_OLD_PATH),
    ]);
    let (open, level, found) = open_links_of(OTHER_PATH, &mut index, &mut files)?;
    assert_eq!(
        found,
        [
            "scenes/ground/terrain v2.scene.toml",
            "scenes/archive/old crate.scene.toml"
        ]
    );
    assert_eq!(open.resolve(level)?.missing().count(), 0);
    // The crate removed: its link is said broken, never answered by the file at its old path.
    let mut files = MemoryFiles::new(&[
        (OTHER_PATH, &other),
        ("scenes/ground/terrain v2.scene.toml", LINKED_TERRAIN),
        ("scenes/props/crate.scene.toml", AT_THE_OLD_PATH),
    ]);
    assert!(open_links_of(OTHER_PATH, &mut index, &mut files).is_err());
    Ok(())
}

#[test]
fn rename_keeps_links() -> Outcome {
    let copy = id(0x5555_0000_0000_0000, 0x10);
    let crate_of_copy = derived_id(&[copy], base_crate());
    // Before: each file at the path the level names.
    let mut before = MemoryFiles::new(&[
        (LEVEL_PATH, LINKED_LEVEL),
        ("scenes/terrain.scene.toml", LINKED_TERRAIN),
        ("scenes/props/crate.scene.toml", BASE),
    ]);
    let (open, level, found) = open_linked_level(&mut before)?;
    assert_eq!(
        found,
        vec!["scenes/terrain.scene.toml", "scenes/props/crate.scene.toml"]
    );
    let resolution = open.resolve(level)?;
    let crate_before = open
        .crate_of(&resolution, crate_of_copy, &mut Handles::default())?
        .ok_or("the crate of the copy")?;
    assert_eq!(crate_before.label, "kept");
    // After: both files renamed and moved, the crate renamed and moved inside its file, and
    // another document written at the crate's old path. The level is not touched.
    let mut after = MemoryFiles::new(&[
        (LEVEL_PATH, LINKED_LEVEL),
        ("scenes/ground/terrain v2.scene.toml", LINKED_TERRAIN),
        (
            "scenes/archive/old crate.scene.toml",
            CRATE_RENAMED_AND_MOVED,
        ),
        ("scenes/props/crate.scene.toml", AT_THE_OLD_PATH),
    ]);
    let (open, level, found) = open_linked_level(&mut after)?;
    assert_eq!(
        found,
        vec![
            "scenes/ground/terrain v2.scene.toml",
            "scenes/archive/old crate.scene.toml"
        ],
        "each link finds the file of its identity, not the file at its old path"
    );
    let resolution = open.resolve(level)?;
    assert_eq!(resolution.missing().count(), 0);
    assert!(
        resolution.find(id(0x3333_0000_0000_0000, 0x10)).is_some(),
        "the ground of the terrain moved is included"
    );
    // The override aims at the crate by its identity: renamed and moved under a pallet, the
    // crate is the same object, and the instance gives it the same identity and value.
    let states: Vec<OverrideState> = resolution.overrides().map(|view| view.state).collect();
    assert_eq!(states, vec![OverrideState::Applied]);
    let crate_after = open
        .crate_of(&resolution, crate_of_copy, &mut Handles::default())?
        .ok_or("the crate of the copy, after the renaming")?;
    assert_eq!(crate_after, crate_before);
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
    let refused = graph.check(key_of(0x5555), max_depth());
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
        max_depth(),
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
    // The least bound the setting admits: a catalog made by hand is held to it.
    const LIMIT: u32 = *SceneDocumentsSettings::LIMIT_RANGE.start();
    let limits = CatalogLimits::new(16, LIMIT)?;
    // The catalog of the state of the module, its room reserved when it is switched on.
    let mut state = SceneCatalog::new(limits)?;
    assert_eq!(state.documents.capacity(), 16);
    let catalog: &mut DocumentCatalog = &mut state.documents;
    // Within its room, an opening allocates nothing.
    let mut opened = Vec::with_capacity(64);
    let mut result = Ok(());
    let counted = allocations_of!(|| {
        for rank in 0..16 {
            match catalog.open(key_of(0x9000 + rank)) {
                Ok(found) => opened.push(found),
                Err(error) => result = Err(error),
            }
        }
    });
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
    for rank in 1..=u64::from(LIMIT) - 33 {
        catalog.open(key_of(0x10_0000 + rank))?;
    }
    assert_eq!(catalog.len(), LIMIT as usize);
    let refused = catalog.open(key_of(0x9300));
    assert_eq!(
        refused,
        Err(ComposeError::TooManyDocuments {
            count: LIMIT,
            limit: LIMIT
        })
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::TOO_MANY_DOCUMENTS)
    );
    assert_eq!(catalog.len(), LIMIT as usize);
    assert_eq!(catalog.find(key_of(0x9300)), None);
    // Closed by its last user, a document leaves; its handle is stale.
    assert!(!catalog.close(again.id));
    assert!(catalog.close(again.id));
    assert_eq!(catalog.key(again.id), None);
    assert_eq!(catalog.len(), LIMIT as usize - 1);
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
    open.resolve_with(key, max_depth(), &wing, &mut Resolver::new(), &mut out)?;
    assert_eq!(
        out.missing()
            .map(|missing| missing.document)
            .collect::<Vec<_>>(),
        vec![BOARD_KEY]
    );
    open.open(BOARD)?;
    open.resolve_with(key, max_depth(), &wing, &mut Resolver::new(), &mut out)?;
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
    let hashes = |open: &Open| -> Outcome<Vec<(StableId, t3dd_collections::ContentHash)>> {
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
    let derived_board = derived_id(&[room_shelf(), shelf_board()], board());
    let derived_nail = derived_id(&[room_shelf(), shelf_board()], nail());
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
    let room = open.document(ROOM_KEY).ok_or("the room")?;
    plan_in(
        &mut plan,
        (&open, &resolution, room),
        room_shelf(),
        &mut ids,
    )?;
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
            (board_copy.object, open.key::<Crate>()?),
            &open.types,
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
    let derived_board = derived_id(&[room_shelf(), shelf_board()], board());
    assert_eq!(
        plan_in(
            &mut plan,
            (&open, &resolution, room),
            derived_board,
            &mut ids
        ),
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
    assert_eq!(
        room.instance_of(shelf).and_then(|link| link.hint),
        Some("scenes/board.scene.toml"),
        "the hint read where it is written"
    );
    // What it wrote reads back as it is.
    assert_eq!(written(&reread(&open, &changed)?)?, changed);
    room.restore_keys(shelf, &replaced)?;
    assert_eq!(written(&room)?, before);
    // A hint written with an escape reads back as it was given.
    room.set_instance(
        shelf,
        Some(InstanceLink {
            document: BOARD_KEY,
            hint: Some("scenes/\"odd\".scene.toml"),
        }),
        None,
        &mut replaced,
    )?;
    assert_eq!(
        room.instance_of(shelf).and_then(|link| link.hint),
        Some("scenes/\"odd\".scene.toml")
    );
    room.restore_keys(shelf, &replaced)?;
    assert_eq!(written(&room)?, before);
    // An override set, then set again in its place, then removed.
    room.set_override(
        shelf,
        "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
        Some("test.crate@2"),
        Some("label"),
        OverrideEdit::Value("\"bent\""),
        &mut replaced,
    )?;
    let mut again = KeysReplaced::default();
    room.set_override(
        shelf,
        "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
        Some("test.crate@2"),
        Some("label"),
        OverrideEdit::Value("\"straight\""),
        &mut again,
    )?;
    assert_eq!(room.overrides(shelf).count(), 2, "set again in its place");
    let set = written(&room)?;
    assert!(set.contains("value = \"straight\"") && !set.contains("\"bent\""));
    let set_read = reread(&open, &set)?;
    assert_eq!(written(&set_read)?, set);
    open.documents.push(set_read);
    let nail_seen = derived_id(&[room_shelf(), shelf_board()], nail());
    let value = open
        .crate_of(&open.resolve(ROOM_KEY)?, nail_seen, &mut Handles::default())?
        .ok_or("a crate")?;
    assert_eq!(value.label, "straight");
    open.close(ROOM_KEY);
    let mut removed = KeysReplaced::default();
    room.remove_override(
        shelf,
        OverrideAddress::Matching {
            target: "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
            component: None,
            field: None,
        },
        &mut removed,
    )?;
    assert_eq!(removed.removed(), 1);
    room.remove_override(shelf, OverrideAddress::All, &mut removed)?;
    assert_eq!(removed.removed(), 1);
    assert_eq!(room.overrides(shelf).count(), 0);
    room.restore_keys(shelf, &replaced)?;
    assert_eq!(written(&room)?, before, "given back whole, the first keys");
    // A component removed by an override.
    room.set_override(
        shelf,
        "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
        Some("test.crate@2"),
        None,
        OverrideEdit::Remove,
        &mut replaced,
    )?;
    let set = written(&room)?;
    assert!(set.contains(
        "target = \"bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011\"\ncomponent = \"test.crate@2\"\nremove = true"
    ));
    assert_eq!(written(&reread(&open, &set)?)?, set);
    room.restore_keys(shelf, &replaced)?;
    assert_eq!(written(&room)?, before);
    // The object removed.
    room.set_override(
        shelf,
        "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
        None,
        None,
        OverrideEdit::Remove,
        &mut replaced,
    )?;
    assert!(written(&room)?.contains("remove = true"));
    // A new parent of the same target lives beside its removal, neither taking the other's
    // place; given again, each replaces its own kind only.
    let mut parent = KeysReplaced::default();
    for _ in 0..2 {
        room.set_override(
            shelf,
            "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011",
            None,
            None,
            OverrideEdit::Parent("bbbb000000000000-0000000000000020"),
            &mut parent,
        )?;
    }
    let both = written(&room)?;
    assert!(
        both.contains("remove = true") && both.contains("parent = "),
        "{both}"
    );
    assert_eq!(
        both.matches("[[object.override]]").count(),
        before.matches("[[object.override]]").count() + 2,
        "{both}"
    );
    room.restore_keys(shelf, &replaced)?;
    assert_eq!(written(&room)?, before);
    // A removal of nothing changes nothing, and giving it back neither.
    room.remove_override(
        shelf,
        OverrideAddress::Matching {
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
            OverrideEdit::Value("3.0"),
            replaced,
        )?;
        room.restore_keys(shelf, replaced)?;
        room.remove_override(shelf, OverrideAddress::All, replaced)?;
        room.restore_keys(shelf, replaced)
    };
    for _ in 0..64 {
        cycle(&mut room, &mut replaced)?;
    }
    let counted = allocations_of!(|| {
        for _ in 0..64 {
            if let Err(error) = cycle(&mut room, &mut replaced) {
                result = Err(error);
            }
        }
    });
    result?;
    assert_eq!(counted, 0);
    assert_eq!(written(&room)?, ROOM);
    Ok(())
}

/// Reads `text` with the types of `open`, as a document of its own.
fn reread(open: &Open, text: &str) -> Result<Document, SceneError> {
    Ok(open_document(text, &open.types, &open.migrations)?.0)
}

// ---- an object added under an object of a composition ----

/// The room, with a lamp of its own under the shelf, and a bracket and a shim added under the
/// board two levels down, side by side among the roots: their parent is the identity the
/// board has in the room.
fn room_with_additions() -> String {
    let board_seen = derived_id(&[room_shelf(), shelf_board()], board());
    format!(
        "{ROOM}\n[[object]]\nid = \"cccc000000000000-0000000000000040\"\nname = \"Lamp\"\nparent = \"cccc000000000000-0000000000000030\"\norder = \"a0\"\n\n[[object]]\nid = \"cccc000000000000-0000000000000041\"\nname = \"Bracket\"\nparent = \"{board_seen}\"\norder = \"a0\"\n\n[object.\"test.crate@2\"]\nlabel = \"bracket\"\nmass = 0.5\n\n[[object]]\nid = \"cccc000000000000-0000000000000042\"\nname = \"Shim\"\nparent = \"{board_seen}\"\norder = \"a1\"\n"
    )
}

fn bracket() -> StableId {
    id(0xcccc_0000_0000_0000, 0x41)
}

fn shim() -> StableId {
    id(0xcccc_0000_0000_0000, 0x42)
}

#[test]
fn an_object_added_under_a_composition_object_goes_under_it() -> Outcome {
    let mut open = three_levels()?;
    open.close(ROOM_KEY);
    open.open(&room_with_additions())?;
    let resolution = open.resolve(ROOM_KEY)?;
    let board_seen = derived_id(&[room_shelf(), shelf_board()], board());
    let nail_seen = derived_id(&[room_shelf(), shelf_board()], nail());
    let ids: Vec<StableId> = resolution.objects().map(|object| object.id()).collect();
    // Parents first: the board, its own child, then the objects added under it, in their
    // order.
    let at = |wanted: StableId| ids.iter().position(|&found| found == wanted);
    assert!(at(board_seen) < at(nail_seen));
    assert!(at(nail_seen) < at(bracket()) && at(bracket()) < at(shim()));
    for added in [bracket(), shim()] {
        let object = resolution
            .object(resolution.find(added).ok_or("an object added")?)
            .ok_or("an object")?;
        assert_eq!(object.parent(), Some(board_seen));
    }
    assert_eq!(resolution.added().len(), 2);
    // A parent that never comes leaves it a root, as the document does.
    open.close(BOARD_KEY);
    let resolution = open.resolve(ROOM_KEY)?;
    let object = resolution
        .object(resolution.find(bracket()).ok_or("the bracket")?)
        .ok_or("an object")?;
    assert_eq!(object.parent(), None);
    assert_eq!(resolution.added().len(), 0);
    assert!(resolution.held().is_empty(), "no parent left out: none");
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
    plan_in(
        &mut plan,
        (&open, &resolution, &room),
        room_shelf(),
        &mut ids,
    )?;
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
    assert_eq!(entries.len(), 3);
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
    // The nail's copy: the count the shelf set on it.
    let nail_slot = room.find(nail_copy).ok_or("the nail copy")?;
    let nail_value = room
        .component(nail_slot, crate_key)
        .and_then(|value| t3dd_reflect::value_as::<Crate>(value))
        .ok_or("the crate of the nail")?;
    assert_eq!((nail_value.label.as_str(), nail_value.count), ("nail", 4));
    // The bracket and the shim moved under the copy of the board, after its copied child,
    // in their order.
    let under_board: Vec<StableId> = room
        .children(Some(board_slot))
        .filter_map(|child| room.id(child))
        .collect();
    assert_eq!(under_board, vec![nail_copy, bracket(), shim()]);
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
    plan_in(
        &mut plan,
        (&open, &resolution, &user),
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

// ---- the first review of L3 ----

/// A document of key `<session>-1` with an instance of the board, `<session>-10`, named
/// "Holder", then `rest`: objects written after it.
fn holding_a_board(session: u64, rest: &str) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"{session:016x}-0000000000000001\"\n\n[[object]]\nid = \"{session:016x}-0000000000000010\"\nname = \"Holder\"\norder = \"a0\"\ninstance_of = {{ document = \"aaaa000000000000-0000000000000001\" }}\n{rest}"
    )
}

/// The board, its nail deferred.
fn board_nail_deferred() -> String {
    BOARD.replace(
        "name = \"Nail\"\nparent = \"aaaa000000000000-0000000000000010\"\norder = \"a0\"",
        "name = \"Nail\"\nparent = \"aaaa000000000000-0000000000000010\"\norder = \"a0\"\nload = \"deferred\"",
    )
}

/// An instance of a composition added under an object of an instance of the same
/// composition is no cycle (`004-identites-compositions-et-documents.md` A15.1): written before the instance, it waits for
/// its parent and is walked while the composition is open.
#[test]
fn an_instance_added_under_an_instance_of_its_own_source_is_no_cycle() -> Outcome {
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let stand = id(0x9e9e, 0x10);
    let board_seen = derived_id(&[stand], board());
    let key = open.open(&holding_a_board(
        0x9e9e,
        &format!(
            "\n[[object]]\nid = \"0000000000009e9e-0000000000000011\"\nname = \"Second\"\nparent = \"{board_seen}\"\norder = \"0\"\ninstance_of = {{ document = \"aaaa000000000000-0000000000000001\" }}\n"
        ),
    ))?;
    let resolution = open.resolve(key)?;
    let second = id(0x9e9e, 0x11);
    let object = resolution
        .object(resolution.find(second).ok_or("the second board")?)
        .ok_or("an object")?;
    assert_eq!(object.parent(), Some(board_seen));
    let inner = resolution
        .object(
            resolution
                .find(derived_id(&[second], board()))
                .ok_or("its own composition")?,
        )
        .ok_or("an object")?;
    assert_eq!(inner.parent(), Some(second));
    assert_eq!(resolution.len(), 6);
    Ok(())
}

/// A composition that contains itself is a cycle, said before the depth.
#[test]
fn a_cycle_is_said_before_the_depth() -> Outcome {
    let mut open = Open::new()?;
    open.open(&instancing(0x5555, 0x6666))?;
    open.open(&instancing(0x6666, 0x5555))?;
    let mut resolver = Resolver::new();
    let refused = open.resolve_with(
        key_of(0x5555),
        1,
        &[],
        &mut resolver,
        &mut Resolution::new(),
    );
    assert_eq!(
        refused,
        Err(ComposeError::Cycle {
            document: key_of(0x5555),
            length: 3
        })
    );
    assert_eq!(
        resolver.chain(),
        &[key_of(0x5555), key_of(0x6666), key_of(0x5555)]
    );
    Ok(())
}

/// A shelf between the room and the board, whose override points the board at a peg of its
/// own.
const MID: &str = r#"format = "t3dd.scene.v1"
id = "9f9f000000000000-0000000000000001"

[[object]]
id = "9f9f000000000000-0000000000000020"
name = "Mid board"
order = "a0"
instance_of = { document = "aaaa000000000000-0000000000000001" }

[[object.override]]
target = "aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "target"
value = "9f9f000000000000-0000000000000021"

[[object]]
id = "9f9f000000000000-0000000000000021"
name = "Peg"
order = "a1"
"#;

/// A reference an override sets in a composition between two others names, seen from above,
/// the object of that composition in the same instance (`004-identites-compositions-et-documents.md` A15.2).
#[test]
fn a_reference_set_by_an_override_in_a_middle_composition_follows_its_instance() -> Outcome {
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let mid = open.open(MID)?;
    let peg = id(0x9f9f_0000_0000_0000, 0x21);
    let mid_board = id(0x9f9f_0000_0000_0000, 0x20);
    // Alone, the peg is itself.
    let mut handles = Handles::default();
    let value = open
        .crate_of(
            &open.resolve(mid)?,
            derived_id(&[mid_board], board()),
            &mut handles,
        )?
        .ok_or("a crate")?;
    assert_eq!(handles.id(value.target), Some(peg));
    // Instanced, the peg of the same instance.
    let top = open.open(&format!(
        "format = \"t3dd.scene.v1\"\nid = \"9090000000000000-0000000000000001\"\n\n[[object]]\nid = \"9090000000000000-0000000000000010\"\norder = \"a0\"\ninstance_of = {{ document = \"{}\" }}\n",
        mid.0
    ))?;
    let outer = id(0x9090_0000_0000_0000, 0x10);
    let resolution = open.resolve(top)?;
    let mut handles = Handles::default();
    let value = open
        .crate_of(
            &resolution,
            derived_id(&[outer, mid_board], board()),
            &mut handles,
        )?
        .ok_or("a crate")?;
    let peg_seen = derived_id(&[outer], peg);
    assert!(resolution.find(peg_seen).is_some());
    assert_eq!(handles.id(value.target), Some(peg_seen));
    Ok(())
}

/// Under an instance, a reference between a document and one it includes names the object
/// included as the instance sees it (`004-identites-compositions-et-documents.md` A15.2).
#[test]
fn a_reference_to_an_object_included_follows_the_instance() -> Outcome {
    let mut open = Open::new()?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9191000000000000-0000000000000001\"\n\n[[object]]\nid = \"9191000000000000-0000000000000010\"\nname = \"Part\"\norder = \"a0\"\n",
    )?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9292000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"9191000000000000-0000000000000001\"\n\n[[object]]\nid = \"9292000000000000-0000000000000010\"\nname = \"User\"\norder = \"a0\"\n\n[object.\"test.crate@2\"]\nlabel = \"user\"\nmass = 1.0\ntarget = \"9191000000000000-0000000000000010\"\n",
    )?;
    let top = open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9393000000000000-0000000000000001\"\n\n[[object]]\nid = \"9393000000000000-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"9292000000000000-0000000000000001\" }\n",
    )?;
    let instance = id(0x9393_0000_0000_0000, 0x10);
    let part_seen = derived_id(&[instance], id(0x9191_0000_0000_0000, 0x10));
    let resolution = open.resolve(top)?;
    assert!(resolution.find(part_seen).is_some(), "included under it");
    let mut handles = Handles::default();
    let value = open
        .crate_of(
            &resolution,
            derived_id(&[instance], id(0x9292_0000_0000_0000, 0x10)),
            &mut handles,
        )?
        .ok_or("a crate")?;
    assert_eq!(handles.id(value.target), Some(part_seen));
    Ok(())
}

/// An override aimed at a deferred object, or at an object under it, waits: neither applied
/// nor orphaned, and not said orphaned (`004-identites-compositions-et-documents.md` A15.3).
#[test]
fn an_override_of_a_deferred_object_waits() -> Outcome {
    let mut open = Open::new()?;
    let board_deferred = BOARD.replace(
        "name = \"Board\"\norder = \"a0\"",
        "name = \"Board\"\norder = \"a0\"\nload = \"deferred\"",
    );
    let source = open.open(&board_deferred)?;
    {
        let document = open.document(source).ok_or("the board")?;
        let slot = document.find(board()).ok_or("the board object")?;
        assert_eq!(document.load(slot), LoadMode::Deferred);
    }
    let key = open.open(&holding_a_board(
        0x9494,
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"label\"\nvalue = \"kept\"\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000011\"\ncomponent = \"test.crate@2\"\nfield = \"count\"\nvalue = 3\n",
    ))?;
    let resolution = open.resolve(key)?;
    let states: Vec<OverrideState> = resolution.overrides().map(|view| view.state).collect();
    assert_eq!(
        states,
        vec![OverrideState::Deferred, OverrideState::Deferred]
    );
    assert_eq!(resolution.orphaned().count(), 0);
    assert_eq!(
        resolution.remarks().of(codes::OVERRIDES_ORPHANED).count(),
        0
    );
    // Projected, they apply.
    let holder = id(0x9494, 0x10);
    let mut out = Resolution::new();
    open.resolve_with(
        key,
        max_depth(),
        &[derived_id(&[holder], board())],
        &mut Resolver::new(),
        &mut out,
    )?;
    assert!(
        out.overrides()
            .all(|view| view.state == OverrideState::Applied)
    );
    Ok(())
}

/// An object added under an object an override removes, or under a deferred one, follows
/// it: neither projected nor a root (`004-identites-compositions-et-documents.md` A15.3); the overrides of what is under a
/// removed object are said removed with it.
#[test]
fn an_object_added_under_a_removed_or_deferred_object_follows_it() -> Outcome {
    let holder = id(0x9595, 0x10);
    let nail_seen = derived_id(&[holder], nail());
    let added = format!(
        "\n[[object]]\nid = \"0000000000009595-0000000000000011\"\nname = \"Tag\"\nparent = \"{nail_seen}\"\norder = \"a1\"\n"
    );
    let tag = id(0x9595, 0x11);
    // Under the nail an override removes.
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let removes = format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\nremove = true\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000011\"\ncomponent = \"test.crate@2\"\nfield = \"count\"\nvalue = 3\n{added}"
    );
    let key = open.open(&holding_a_board(0x9595, &removes))?;
    let resolution = open.resolve(key)?;
    assert_eq!(resolution.find(tag), None, "not a root");
    assert_eq!(resolution.held(), &[tag]);
    assert_eq!(resolution.len(), 1, "the holder alone");
    let states: Vec<OverrideState> = resolution.overrides().map(|view| view.state).collect();
    assert_eq!(
        states,
        vec![
            OverrideState::Applied,
            OverrideState::Orphaned(OrphanReason::TargetRemoved)
        ]
    );
    // Under the nail deferred.
    let mut open = Open::new()?;
    open.open(&board_nail_deferred())?;
    let key = open.open(&holding_a_board(0x9595, &added))?;
    let resolution = open.resolve(key)?;
    assert_eq!(resolution.find(tag), None);
    assert_eq!(resolution.held(), &[tag]);
    // Projected, the nail takes it.
    let mut out = Resolution::new();
    open.resolve_with(
        key,
        max_depth(),
        &[nail_seen],
        &mut Resolver::new(),
        &mut out,
    )?;
    let object = out
        .object(out.find(tag).ok_or("the tag")?)
        .ok_or("an object")?;
    assert_eq!(object.parent(), Some(nail_seen));
    assert!(out.held().is_empty());
    Ok(())
}

/// A shelf that adds a wedge under the board of its own instance.
const WEDGED: &str = r#"format = "t3dd.scene.v1"
id = "9696000000000000-0000000000000001"

[[object]]
id = "9696000000000000-0000000000000020"
name = "Shelf board"
order = "a0"
instance_of = { document = "aaaa000000000000-0000000000000001" }
"#;

/// An object added under an object of a composition nested in its document keeps its place
/// when that document is itself instanced (`004-identites-compositions-et-documents.md` A15.3); it is that document's, not
/// the outer one's, to move.
#[test]
fn an_object_added_in_a_composition_keeps_its_place_when_instanced() -> Outcome {
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let inner = id(0x9696_0000_0000_0000, 0x20);
    let wedge = id(0x9696_0000_0000_0000, 0x21);
    let wedged = format!(
        "{WEDGED}\n[[object]]\nid = \"9696000000000000-0000000000000021\"\nname = \"Wedge\"\nparent = \"{}\"\norder = \"a1\"\n",
        derived_id(&[inner], board())
    );
    let shelf = open.open(&wedged)?;
    let alone = open.resolve(shelf)?;
    let object = alone
        .object(alone.find(wedge).ok_or("the wedge")?)
        .ok_or("an object")?;
    assert_eq!(object.parent(), Some(derived_id(&[inner], board())));
    assert_eq!(alone.added().len(), 1);
    let top = open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9797000000000000-0000000000000001\"\n\n[[object]]\nid = \"9797000000000000-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"9696000000000000-0000000000000001\" }\n",
    )?;
    let outer = id(0x9797_0000_0000_0000, 0x10);
    let resolution = open.resolve(top)?;
    let object = resolution
        .object(
            resolution
                .find(derived_id(&[outer], wedge))
                .ok_or("the wedge seen")?,
        )
        .ok_or("an object")?;
    assert_eq!(object.parent(), Some(derived_id(&[outer, inner], board())));
    assert_eq!(resolution.added().len(), 0, "the shelf's, not the top's");
    Ok(())
}

/// An object of a document under an object of a document it includes is no object added
/// under a composition.
#[test]
fn an_object_under_an_object_included_is_not_listed_added() -> Outcome {
    let mut open = Open::new()?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9898000000000000-0000000000000001\"\n\n[[object]]\nid = \"9898000000000000-0000000000000010\"\nname = \"Ground\"\norder = \"a0\"\n",
    )?;
    let key = open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9999000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"9898000000000000-0000000000000001\"\n\n[[object]]\nid = \"9999000000000000-0000000000000010\"\nname = \"Tree\"\nparent = \"9898000000000000-0000000000000010\"\norder = \"a0\"\n",
    )?;
    let resolution = open.resolve(key)?;
    let tree = resolution
        .object(
            resolution
                .find(id(0x9999_0000_0000_0000, 0x10))
                .ok_or("the tree")?,
        )
        .ok_or("an object")?;
    assert_eq!(tree.parent(), Some(id(0x9898_0000_0000_0000, 0x10)));
    assert_eq!(resolution.added().len(), 0);
    Ok(())
}

/// A field an override sets is replaced by a stronger addition or removal of its component:
/// no longer said applied (`004-identites-compositions-et-documents.md` A15.7); an override of a component the object
/// lacks is orphaned for that.
#[test]
fn a_field_replaced_by_its_component_is_not_applied() -> Outcome {
    // The room removes the crate of the board: the fields the shelf and its variant set on
    // it, weaker, are replaced.
    let mut open = three_levels()?;
    open.close(ROOM_KEY);
    open.open(&ROOM.replace("field = \"label\"\nvalue = \"room\"", "remove = true"))?;
    let resolution = open.resolve(ROOM_KEY)?;
    let board_seen = derived_id(&[room_shelf(), shelf_board()], board());
    let object = resolution
        .object(resolution.find(board_seen).ok_or("the board")?)
        .ok_or("an object")?;
    let states: Vec<(OverrideKind, bool, OverrideState)> = object
        .overrides()
        .map(|view| (view.kind, view.from_variant, view.state))
        .collect();
    assert_eq!(
        states,
        vec![
            (OverrideKind::Field, false, OverrideState::Superseded),
            (OverrideKind::Field, false, OverrideState::Superseded),
            (OverrideKind::Field, true, OverrideState::Superseded),
            (OverrideKind::Field, true, OverrideState::Superseded),
            (OverrideKind::RemoveComponent, false, OverrideState::Applied),
        ]
    );
    assert!(
        open.crate_of(&resolution, board_seen, &mut Handles::default())?
            .is_none()
    );
    // A field of a component the object does not have.
    let mut open = Open::new()?;
    open.open(BASE)?;
    let key = open.open(
        r#"format = "t3dd.scene.v1"
id = "9a00000000000000-0000000000000001"

[[object]]
id = "9a00000000000000-0000000000000010"
order = "a0"
instance_of = { document = "eeee000000000000-0000000000000001" }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.placement@1"
field = "scale"
value = [2.0, 2.0, 2.0]
"#,
    )?;
    let resolution = open.resolve(key)?;
    let states: Vec<OverrideState> = resolution.overrides().map(|view| view.state).collect();
    assert_eq!(
        states,
        vec![OverrideState::Orphaned(OrphanReason::ComponentMissing)]
    );
    Ok(())
}

/// Overrides kept without applying — a new parent that closes a cycle, a component of a type
/// this build lacks —
/// are said, once for their instance (`004-identites-compositions-et-documents.md` A15.7).
#[test]
fn overrides_not_applied_are_said() -> Outcome {
    let mut open = Open::new()?;
    open.open(BASE)?;
    let user = USER.replace(
        "value = \"base\"\n",
        "value = \"base\"\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\nparent = \"eeee000000000000-0000000000000010\"\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.speed@1\"\nadd = 3.5\n",
    );
    open.open(&user)?;
    let resolution = open.resolve(USER_KEY)?;
    let mut states: Vec<(OverrideKind, OverrideState)> = resolution
        .overrides()
        .map(|view| (view.kind, view.state))
        .collect();
    states.sort_by_key(|(kind, _)| format!("{kind:?}"));
    assert_eq!(
        states,
        vec![
            (OverrideKind::AddComponent, OverrideState::Unreadable),
            (OverrideKind::Field, OverrideState::Applied),
            (OverrideKind::Parent, OverrideState::Cycle),
        ]
    );
    let said: Vec<&str> = resolution
        .remarks()
        .of(codes::OVERRIDES_NOT_APPLIED)
        .map(|remark| resolution.remarks().subject(remark))
        .collect();
    assert_eq!(said.len(), 1, "once for the instance");
    assert!(
        said.iter().all(|subject| subject.ends_with(": 2")),
        "{said:?}"
    );
    Ok(())
}

/// The value of an override written with an older version of its type is brought up by the
/// migration steps of the build, as a block of a file is.
#[test]
fn an_override_of_an_older_version_is_migrated() -> Outcome {
    static STEPS: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.crate": 1 => 2, "the weight is the mass, in grams",
            ops: [RenameField { from: "weight", to: "mass" }, ScaleNumber { field: "mass", factor: 1000.0 }],
            fixture: ("weight = 1.0", "mass = 1000.0");
    };
    let mut open = Open::new()?;
    open.migrations.declare(STEPS)?;
    open.open(BASE)?;
    let key = open.open(
        r#"format = "t3dd.scene.v1"
id = "9b00000000000000-0000000000000001"

[[object]]
id = "9b00000000000000-0000000000000010"
order = "a0"
instance_of = { document = "eeee000000000000-0000000000000001" }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.crate@1"
add = { label = "old", weight = 2.0 }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.crate@1"
field = "label"
value = "older"
"#,
    )?;
    let resolution = open.resolve(key)?;
    assert!(
        resolution
            .overrides()
            .all(|view| view.state == OverrideState::Applied),
        "{:?}",
        resolution.overrides().collect::<Vec<_>>()
    );
    let value = open
        .crate_of(
            &resolution,
            derived_id(&[id(0x9b00_0000_0000_0000, 0x10)], base_crate()),
            &mut Handles::default(),
        )?
        .ok_or("a crate")?;
    assert_eq!(value.label, "older");
    assert_eq!(value.mass, 2000.0, "renamed and scaled by the steps");
    Ok(())
}

/// An `[[include]]` whose identity is not one is refused at its place (`004-identites-compositions-et-documents.md` A15.7).
#[test]
fn an_include_without_an_identity_is_refused_at_its_place() -> Outcome {
    let open = Open::new()?;
    let refused = reread(
        &open,
        "format = \"t3dd.scene.v1\"\nid = \"9c00000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"nonsense\"\n",
    );
    let error = refused.err().ok_or("refused")?;
    assert_eq!(error.code(), t3dd_scene::format::codes::PARSE_FAILED);
    let SceneError::ParseFailed(spot, _) = error else {
        return Err("a text refused".into());
    };
    assert_eq!(spot.line, 4, "the place of the inclusion");
    Ok(())
}

/// The codes and the messages of the errors of the compositions (`004-identites-compositions-et-documents.md` A15.5
/// and 7).
#[test]
fn the_errors_say_their_own_code_once() {
    let wrapped = ComposeError::Document(DocumentError::ReadOnly);
    let text = wrapped.to_string();
    let code = wrapped.code().to_string();
    assert_eq!(text.matches(code.as_str()).count(), 1, "{text}");
    assert_eq!(
        ComposeError::NotAnInstance(board()).code(),
        codes::NOT_AN_INSTANCE
    );
    assert_eq!(
        ComposeError::DetachDeferred(board()).code(),
        codes::DETACH_DEFERRED
    );
    let failed = ComposeError::DetachRevertFailed {
        first: t3dd_scene::document::codes::OBJECT_STALE,
        revert: t3dd_scene::identity::codes::OBJECT_NOT_FOUND,
    };
    assert_eq!(failed.code(), codes::DETACH_REVERT_FAILED);
    let text = failed.to_string();
    assert!(text.contains("scene.object_stale") && text.contains("scene.object_not_found"));
    assert_eq!(
        ComposeError::NotPlanned.code(),
        t3dd_command::codes::UNAVAILABLE
    );
}

/// A graph emptied forgets the chain of its last refusal.
#[test]
fn an_empty_graph_has_no_chain() -> Outcome {
    let mut open = Open::new()?;
    open.open(&instancing(0x5555, 0x6666))?;
    open.open(&instancing(0x6666, 0x5555))?;
    let mut graph = CompositionGraph::new();
    for document in &open.documents {
        graph.add_links_of(document);
    }
    assert!(graph.check(key_of(0x5555), max_depth()).is_err());
    assert!(!graph.chain().is_empty());
    graph.clear();
    assert!(graph.chain().is_empty());
    Ok(())
}

/// Resolves `key` of `open` a few times with `resolver` and `out`, then once more: the
/// allocations of that last one.
fn warm_allocations(
    open: &Open,
    key: DocumentKey,
    resolver: &mut Resolver,
    out: &mut Resolution,
) -> Outcome<u64> {
    for _ in 0..4 {
        open.resolve_with(key, max_depth(), &[], resolver, out)?;
    }
    let mut result = Ok(());
    let counted = allocations_of!(|| {
        result = open.resolve_with(key, max_depth(), &[], resolver, out);
    });
    result?;
    Ok(counted)
}

/// A resolution made again with warm buffers allocates nothing: the room, whose overrides are
/// decoded once and kept; and a document where an object added waits under an object removed, whose
/// subtree is walked.
#[test]
fn a_warm_resolution_allocates_nothing() -> Outcome {
    let open = three_levels()?;
    let mut resolver = Resolver::new();
    let mut out = Resolution::new();
    assert_eq!(
        warm_allocations(&open, ROOM_KEY, &mut resolver, &mut out)?,
        0
    );
    assert_eq!(out.len(), 4);
    let board_seen = derived_id(&[room_shelf(), shelf_board()], board());
    let value = open
        .crate_of(&out, board_seen, &mut Handles::default())?
        .ok_or("a crate")?;
    assert_eq!((value.label.as_str(), value.mass), ("room", 9.0));
    // An object added under an object removed: held, after a walk of what is left out.
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let nail_seen = derived_id(&[id(0x7777, 0x10)], nail());
    let key = open.open(&holding_a_board(
        0x7777,
        &format!(
            "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000011\"\nremove = true\n\n[[object]]\nid = \"0000000000007777-0000000000000011\"\nname = \"Tag\"\nparent = \"{nail_seen}\"\norder = \"a1\"\n"
        ),
    ))?;
    assert_eq!(warm_allocations(&open, key, &mut resolver, &mut out)?, 0);
    assert_eq!(out.held(), &[id(0x7777, 0x11)]);
    // Overrides waiting for their target — of a type that holds a reference, of one that
    // holds none, of one the build lacks — and a rank of a tuple of two fields: decoded
    // once, or kept as « nothing to keep », then found among the values kept (`004-identites-compositions-et-documents.md` A16.15 and 17).
    let mut open = Open::new()?;
    open.open(BOARD)?;
    open.open(SHELF)?;
    let nail_seen = derived_id(&[id(0x9e10, 0x10), shelf_board()], nail());
    let key = open.open(&format!(
        "{}\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000099\"\ncomponent = \"test.link@1\"\nadd = {{ to = \"{nail_seen}\" }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000099\"\ncomponent = \"test.placement@1\"\nadd = {{ position = [1.0, 2.0, 3.0], rotation = [0.0, 0.0, 0.0, 1.0], scale = [1.0, 1.0, 1.0] }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000099\"\ncomponent = \"test.nowhere@1\"\nfield = \"to\"\nvalue = \"{nail_seen}\"\n",
        room_with_a_pair()
    ))?;
    assert_eq!(warm_allocations(&open, key, &mut resolver, &mut out)?, 0);
    let states: Vec<OverrideState> = out
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(
        states,
        vec![
            OverrideState::Applied,
            OverrideState::Applied,
            OverrideState::Orphaned(OrphanReason::TargetMissing),
            OverrideState::Orphaned(OrphanReason::TargetMissing),
            OverrideState::Orphaned(OrphanReason::TargetMissing)
        ]
    );
    // The `parent` overrides (`004-identites-compositions-et-documents.md` A21): a move under an object already placed, one that
    // waits for its new parent, a cycle, a new parent of an inclusion, one in another
    // instance, and one missing.
    let extras = "format = \"t3dd.scene.v1\"\nid = \"5d5d000000000000-0000000000000001\"\n\n[[object]]\nid = \"5d5d000000000000-0000000000000010\"\nname = \"Hook\"\norder = \"a0\"\n";
    let furniture = FURNITURE.replacen(
        "id = \"5a5a000000000000-0000000000000001\"\n",
        "id = \"5a5a000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"5d5d000000000000-0000000000000001\"\n",
        1,
    );
    let moves = [
        (moved(0x12, &furniture_chain(0x10)), OverrideState::Applied),
        (moved(0x11, &furniture_chain(0x12)), OverrideState::Applied),
        (moved(0x10, &furniture_chain(0x11)), OverrideState::Cycle),
        (
            moved(0x11, "5d5d000000000000-0000000000000010"),
            OverrideState::Applied,
        ),
        (
            moved(0x11, "5c5c000000000000-0000000000000031"),
            OverrideState::Orphaned(OrphanReason::ParentOutside),
        ),
        (
            moved(0x11, &furniture_chain(0x99)),
            OverrideState::Orphaned(OrphanReason::ParentMissing),
        ),
    ];
    for (overrides, state) in moves {
        let mut open = Open::new()?;
        open.open(extras)?;
        open.open(&furniture)?;
        open.open(RACK)?;
        open.open(&format!("{}{RACK_IN_ROOM}", furnished(&overrides)))?;
        assert_eq!(
            warm_allocations(&open, FURNISHED_KEY, &mut resolver, &mut out)?,
            0,
            "{overrides}"
        );
        let states: Vec<OverrideState> = parent_states(&out)
            .into_iter()
            .map(|(_, state)| state)
            .collect();
        assert_eq!(states, vec![state], "{overrides}");
    }
    Ok(())
}

/// A value whose text breaks the reading of the others leaves only its own override
/// unreadable: the others apply, and nothing is read again at the next resolution.
#[test]
fn a_value_that_cannot_be_read_spoils_no_other_override() -> Outcome {
    let mut open = three_levels()?;
    let board_seen = derived_id(&[room_shelf(), shelf_board()], board());
    let target = "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010";
    {
        let room = open.document_mut(ROOM_KEY).ok_or("the room")?;
        let shelf = room.find(room_shelf()).ok_or("the shelf")?;
        room.set_override(
            shelf,
            target,
            Some("test.crate@2"),
            Some("label"),
            OverrideEdit::Value("\"hall\""),
            &mut KeysReplaced::default(),
        )?;
        // Not a value: written as given, it would break the text of all the values.
        room.set_override(
            shelf,
            target,
            Some("test.crate@2"),
            Some("count"),
            OverrideEdit::Value("1, ] } ]"),
            &mut KeysReplaced::default(),
        )?;
    }
    let mut resolver = Resolver::new();
    let mut out = Resolution::new();
    open.resolve_with(ROOM_KEY, max_depth(), &[], &mut resolver, &mut out)?;
    let label = open
        .crate_of(&out, board_seen, &mut Handles::default())?
        .ok_or("a crate")?
        .label;
    assert_eq!(label, "hall", "the other override applies");
    assert!(
        out.overrides()
            .any(|view| view.state == OverrideState::Unreadable),
        "the value at fault unreadable"
    );
    let reads = out.decoded_reads();
    open.resolve_with(ROOM_KEY, max_depth(), &[], &mut resolver, &mut out)?;
    assert_eq!(out.decoded_reads(), reads, "kept, not read again");
    Ok(())
}

/// The decoded values kept from one resolution to the next follow the texts: an override
/// whose value changed is read again; the others are kept (`004-identites-compositions-et-documents.md` A15.10).
#[test]
fn an_override_changed_is_decoded_again() -> Outcome {
    let mut open = three_levels()?;
    let mut resolver = Resolver::new();
    let mut out = Resolution::new();
    open.resolve_with(ROOM_KEY, max_depth(), &[], &mut resolver, &mut out)?;
    let board_seen = derived_id(&[room_shelf(), shelf_board()], board());
    let nail_seen = derived_id(&[room_shelf(), shelf_board()], nail());
    let label = |open: &Open, out: &Resolution| -> Outcome<String> {
        Ok(open
            .crate_of(out, board_seen, &mut Handles::default())?
            .ok_or("a crate")?
            .label)
    };
    assert_eq!(label(&open, &out)?, "room");
    {
        let room = open.document_mut(ROOM_KEY).ok_or("the room")?;
        let shelf = room.find(room_shelf()).ok_or("the shelf")?;
        room.set_override(
            shelf,
            "bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010",
            Some("test.crate@2"),
            Some("label"),
            OverrideEdit::Value("\"hall\""),
            &mut KeysReplaced::default(),
        )?;
    }
    open.resolve_with(ROOM_KEY, max_depth(), &[], &mut resolver, &mut out)?;
    assert_eq!(label(&open, &out)?, "hall", "read again");
    let nail = open
        .crate_of(&out, nail_seen, &mut Handles::default())?
        .ok_or("a crate")?;
    assert_eq!(nail.count, 4, "the others kept");
    // Back to the first text: the value kept for it.
    open.close(ROOM_KEY);
    open.open(ROOM)?;
    open.resolve_with(ROOM_KEY, max_depth(), &[], &mut resolver, &mut out)?;
    assert_eq!(label(&open, &out)?, "room");
    // Resolved again: every value kept, nothing read.
    let reads = out.decoded_reads();
    open.resolve_with(ROOM_KEY, max_depth(), &[], &mut resolver, &mut out)?;
    assert_eq!(out.decoded_reads(), reads, "kept, not read again");
    // The same types frozen again in another order, in the same place: other keys, as many
    // types. Every value read again (`004-identites-compositions-et-documents.md` A16.1, the review's point 17).
    let texts: Vec<String> = open
        .documents
        .iter()
        .map(written)
        .collect::<Result<_, _>>()?;
    let crate_before = open.key::<Crate>()?;
    open.types = reversed_types()?;
    assert_ne!(open.key::<Crate>()?, crate_before, "another key");
    assert_eq!(open.types.len(), types()?.len(), "as many types");
    open.documents.clear();
    for text in &texts {
        let document = reread(&open, text)?;
        open.documents.push(document);
    }
    open.resolve_with(ROOM_KEY, max_depth(), &[], &mut resolver, &mut out)?;
    assert!(out.decoded_reads() > reads, "read again");
    assert_eq!(label(&open, &out)?, "room");
    let nail = open
        .crate_of(&out, nail_seen, &mut Handles::default())?
        .ok_or("a crate")?;
    assert_eq!(nail.count, 4);
    Ok(())
}

/// A field an override writes with an older version of its type, renamed since by a step, is
/// found under its new name (`004-identites-compositions-et-documents.md` A15.9).
#[test]
fn an_override_of_a_field_renamed_by_a_step_still_applies() -> Outcome {
    static STEPS: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.crate": 1 => 2, "the weight is the mass, in grams",
            ops: [RenameField { from: "weight", to: "mass" }, ScaleNumber { field: "mass", factor: 1000.0 }],
            fixture: ("weight = 1.0", "mass = 1000.0");
    };
    let mut open = Open::new()?;
    open.migrations.declare(STEPS)?;
    open.open(BASE)?;
    let key = open.open(
        r#"format = "t3dd.scene.v1"
id = "9b10000000000000-0000000000000001"

[[object]]
id = "9b10000000000000-0000000000000010"
order = "a0"
instance_of = { document = "eeee000000000000-0000000000000001" }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.crate@1"
field = "weight"
value = 2.5
"#,
    )?;
    let resolution = open.resolve(key)?;
    let states: Vec<OverrideState> = resolution.overrides().map(|view| view.state).collect();
    assert_eq!(states, vec![OverrideState::Applied]);
    let value = open
        .crate_of(
            &resolution,
            derived_id(&[id(0x9b10_0000_0000_0000, 0x10)], base_crate()),
            &mut Handles::default(),
        )?
        .ok_or("a crate")?;
    assert_eq!(value.mass, 2500.0, "renamed and scaled by the steps");
    assert_eq!(value.label, "base", "the rest from the source");
    Ok(())
}

/// A detachment is refused, nothing changed, when an object added waits under an object of
/// the composition removed: it would come back as a root (`004-identites-compositions-et-documents.md` A15.9).
#[test]
fn a_detachment_over_an_object_held_is_refused() -> Outcome {
    let holder = id(0x9f60, 0x10);
    let nail_seen = derived_id(&[holder], nail());
    let tag = id(0x9f60, 0x11);
    let user = holding_a_board(
        0x9f60,
        &format!(
            "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000011\"\nremove = true\n\n[[object]]\nid = \"0000000000009f60-0000000000000011\"\nname = \"Tag\"\nparent = \"{nail_seen}\"\norder = \"a1\"\n"
        ),
    );
    let detaching = Detaching::new(&[BOARD], &user, &[])?;
    assert_eq!(detaching.resolution.held(), &[tag]);
    let refused = detaching.plan(holder).map(drop);
    assert_eq!(refused, Err(ComposeError::DetachHeld(tag)));
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::DETACH_HELD)
    );
    let text = ComposeError::DetachHeld(tag).to_string();
    let head = format!(
        "{}{}",
        t3dd_scene::compose::codes::DETACH_HELD,
        t3dd_base::CODE_SEPARATOR
    );
    assert!(text.starts_with(&head) && text.contains("root"));
    Ok(())
}

/// `instances` lists the instances of a document after changes that leave entries behind.
#[test]
fn the_instances_after_changes_that_leave_entries_behind() -> Outcome {
    let mut open = three_levels()?;
    let types = types()?;
    let mut room = open.take(ROOM_KEY).ok_or("the room")?;
    let shelf = room.find(room_shelf()).ok_or("the shelf")?;
    let mut replaced = KeysReplaced::default();
    for _ in 0..3 {
        room.set_instance(
            shelf,
            Some(InstanceLink {
                document: BOARD_KEY,
                hint: None,
            }),
            None,
            &mut replaced,
        )?;
        room.restore_keys(shelf, &replaced)?;
    }
    assert_eq!(room.instances().collect::<Vec<_>>(), vec![shelf]);
    let mut removed = Removed::default();
    room.remove_subtree(shelf, &types, &mut removed)?;
    assert_eq!(room.instances().count(), 0);
    let back = room.restore_subtree(&removed, None, &types)?;
    assert_eq!(room.instances().collect::<Vec<_>>(), vec![back]);
    room.clear_composition(back, &mut replaced)?;
    assert_eq!(room.instances().count(), 0);
    Ok(())
}

// ---- the detachment, after the first review of L3 ----

/// A composition of two roots.
const PAIR: &str = r#"format = "t3dd.scene.v1"
id = "9d00000000000000-0000000000000001"

[[object]]
id = "9d00000000000000-0000000000000010"
name = "Left"
order = "a0"

[[object]]
id = "9d00000000000000-0000000000000011"
name = "Right"
order = "a1"
"#;

/// The objects of a test of a detachment: what was open, the document detached in, out of
/// the others.
struct Detaching {
    open: Open,
    resolution: Resolution,
    document: Document,
}

impl Detaching {
    /// Opens `sources` and `text`, resolves it with `expanded` projected, and takes it out.
    fn new(sources: &[&str], text: &str, expanded: &[StableId]) -> Outcome<Self> {
        let mut open = Open::new()?;
        for source in sources {
            open.open(source)?;
        }
        let key = open.open(text)?;
        let mut resolution = Resolution::new();
        open.resolve_with(
            key,
            max_depth(),
            expanded,
            &mut Resolver::new(),
            &mut resolution,
        )?;
        let document = open.take(key).ok_or("the document")?;
        Ok(Self {
            open,
            resolution,
            document,
        })
    }

    fn plan(&self, instance: StableId) -> Result<DetachPlan, ComposeError> {
        let mut plan = DetachPlan::new();
        let mut ids =
            IdSource::new(SessionSeed(0x0bad_cafe), 1).map_err(|_| ComposeError::NotPlanned)?;
        plan_in(
            &mut plan,
            (&self.open, &self.resolution, &self.document),
            instance,
            &mut ids,
        )?;
        Ok(plan)
    }

    fn apply(&mut self, plan: &DetachPlan, undo: &mut Detached) -> Result<(), ComposeError> {
        let from = DetachSources {
            resolution: &self.resolution,
            sources: &self.open,
            types: &self.open.types,
        };
        plan.apply(&from, &mut self.document, &mut ValueScratch::new(), undo)
    }
}

/// An object added under an object of the composition, written before the instance, waits
/// for its parent and comes before the next root of the composition: the detachment copies
/// that root all the same (`004-identites-compositions-et-documents.md` A15.4).
#[test]
fn a_detachment_copies_what_follows_an_object_added() -> Outcome {
    let pair = id(0x9e00_0000_0000_0000, 0x10);
    let left_seen = derived_id(&[pair], id(0x9d00_0000_0000_0000, 0x10));
    let hook = id(0x9e00_0000_0000_0000, 0x05);
    let user = format!(
        "format = \"t3dd.scene.v1\"\nid = \"9e00000000000000-0000000000000001\"\n\n[[object]]\nid = \"9e00000000000000-0000000000000005\"\nname = \"Hook\"\nparent = \"{left_seen}\"\norder = \"0\"\n\n[[object]]\nid = \"9e00000000000000-0000000000000010\"\nname = \"Pair\"\norder = \"a0\"\ninstance_of = {{ document = \"9d00000000000000-0000000000000001\" }}\n"
    );
    let mut detaching = Detaching::new(&[PAIR], &user, &[])?;
    let object = detaching
        .resolution
        .object(detaching.resolution.find(hook).ok_or("the hook")?)
        .ok_or("an object")?;
    assert_eq!(object.parent(), Some(left_seen));
    let before = written(&detaching.document)?;
    let plan = detaching.plan(pair)?;
    assert_eq!(plan.entries().len(), 2, "left and right");
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let document = &detaching.document;
    let pair_slot = document.find(pair).ok_or("the pair")?;
    let names: Vec<Option<&str>> = document
        .children(Some(pair_slot))
        .map(|child| document.name(child))
        .collect();
    assert_eq!(names, vec![Some("Left"), Some("Right")]);
    let left_copy = plan.entries().first().ok_or("a copy")?.id;
    let hook_slot = document.find(hook).ok_or("the hook")?;
    assert_eq!(document.parent(hook_slot), document.find(left_copy));
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// A copy keeps what its origin holds by syntax: its metadata, its tracks, `load`, its
/// comments (`004-identites-compositions-et-documents.md` A15.4).
#[test]
fn a_copy_keeps_what_its_origin_holds_by_syntax() -> Outcome {
    let board = BOARD
        .replace(
            "[[object]]\nid = \"aaaa000000000000-0000000000000010\"",
            "# The board itself.\n[[object]]\nid = \"aaaa000000000000-0000000000000010\"",
        )
        .replace(
            "scale = [1.0, 1.0, 1.0]\n",
            "scale = [1.0, 1.0, 1.0]\n\n[[object.track]]\ncomponent = \"test.crate@2\"\nfield = \"mass\"\ncurve = { kind = \"linear\", rate = \"30000/1001\", keys = [{ t = 0, v = 0.0 }, { t = 1001, v = 1.0 }] }\n\n[object.meta]\nwood = \"oak\"\n",
        )
        .replace(
            "name = \"Nail\"\nparent = \"aaaa000000000000-0000000000000010\"\norder = \"a0\"",
            "name = \"Nail\"\nparent = \"aaaa000000000000-0000000000000010\"\norder = \"a0\"\nload = \"deferred\"",
        );
    let holder = id(0x9f00, 0x10);
    let nail_seen = derived_id(&[holder], nail());
    let mut detaching = Detaching::new(&[&board], &holding_a_board(0x9f00, ""), &[nail_seen])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(holder)?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let detached = written(&detaching.document)?;
    for kept in [
        "# The board itself.",
        "[[object.track]]",
        "[object.meta]\nwood = \"oak\"",
        "load = \"deferred\"",
    ] {
        assert!(detached.contains(kept), "{kept} in {detached}");
    }
    assert_eq!(
        written(&reread(&detaching.open, &detached)?)?,
        detached,
        "a document like any other"
    );
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// The references of the other objects of the document to objects of the instance are given
/// to the copies, and given back by the undo (`004-identites-compositions-et-documents.md` A15.4).
#[test]
fn a_detachment_gives_the_references_to_the_copies() -> Outcome {
    let holder = id(0x9f10, 0x10);
    let board_seen = derived_id(&[holder], board());
    let pointer = format!(
        "\n[[object]]\nid = \"0000000000009f10-0000000000000011\"\nname = \"Pointer\"\norder = \"a1\"\n\n[object.\"test.crate@2\"]\nlabel = \"pointer\"\nmass = 1.0\ntarget = \"{board_seen}\"\n"
    );
    let mut detaching = Detaching::new(&[BOARD], &holding_a_board(0x9f10, &pointer), &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(holder)?;
    let board_copy = plan.new_id(board_seen).ok_or("the board copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let crate_key = detaching.open.key::<Crate>()?;
    let target = |document: &Document| -> Option<StableId> {
        let slot = document.find(id(0x9f10, 0x11))?;
        let value = document.component(slot, crate_key)?;
        let value = t3dd_reflect::value_as::<Crate>(value)?;
        document.referenced(value.target?)
    };
    assert_eq!(target(&detaching.document), Some(board_copy));
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(target(&detaching.document), Some(board_seen));
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// A detachment that fails midway is given back whole: here, a value that names the board
/// lies in an object read only.
#[test]
fn a_detachment_refused_midway_changes_nothing() -> Outcome {
    let holder = id(0x9f20, 0x10);
    let board_seen = derived_id(&[holder], board());
    let pointer = format!(
        "\n[[object]]\nid = \"0000000000009f20-0000000000000011\"\nname = \"Pointer\"\norder = \"a1\"\n\n[object.\"test.crate@2\"]\nlabel = \"pointer\"\nmass = 1.0\ntarget = \"{board_seen}\"\n"
    );
    let twice = holding_a_board(0x9f20, &format!("{pointer}{pointer}"));
    let mut detaching = Detaching::new(&[BOARD], &twice, &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(holder)?;
    let refused = detaching.apply(&plan, &mut Detached::new());
    assert_eq!(
        refused,
        Err(ComposeError::Document(DocumentError::ReadOnly))
    );
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// A detachment that would lose something is refused, nothing changed: a source missing
/// under the instance, an object of the composition deferred, overrides kept without
/// applying (`004-identites-compositions-et-documents.md` A15.5).
#[test]
fn a_detachment_that_would_lose_something_is_refused() -> Outcome {
    // A nested source missing.
    let mut open = three_levels()?;
    open.close(BOARD_KEY);
    let resolution = open.resolve(ROOM_KEY)?;
    let mut plan = DetachPlan::new();
    let mut ids = IdSource::new(SessionSeed(9), 1)?;
    let room = open.document(ROOM_KEY).ok_or("the room")?;
    assert_eq!(
        plan_in(
            &mut plan,
            (&open, &resolution, room),
            room_shelf(),
            &mut ids
        ),
        Err(ComposeError::DocumentNotFound(BOARD_KEY))
    );
    assert!(plan.entries().is_empty() && plan.instance().is_none());
    // An inclusion missing in the composition.
    let mut open = Open::new()?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9f30000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"9f31000000000000-0000000000000001\"\n\n[[object]]\nid = \"9f30000000000000-0000000000000010\"\norder = \"a0\"\n",
    )?;
    let key = open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9f32000000000000-0000000000000001\"\n\n[[object]]\nid = \"9f32000000000000-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"9f30000000000000-0000000000000001\" }\n",
    )?;
    let resolution = open.resolve(key)?;
    let document = open.document(key).ok_or("the document")?;
    assert_eq!(
        plan_in(
            &mut plan,
            (&open, &resolution, document),
            id(0x9f32_0000_0000_0000, 0x10),
            &mut ids
        ),
        Err(ComposeError::DocumentNotFound(DocumentKey(id(
            0x9f31_0000_0000_0000,
            1
        ))))
    );
    // An object of the composition deferred.
    let holder = id(0x9f40, 0x10);
    let detaching = Detaching::new(&[&board_nail_deferred()], &holding_a_board(0x9f40, ""), &[])?;
    let refused = detaching.plan(holder).map(drop);
    assert_eq!(
        refused,
        Err(ComposeError::DetachDeferred(derived_id(&[holder], nail())))
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::DETACH_DEFERRED)
    );
    // Overrides kept without applying: a type this build lacks. A new parent that closes a
    // cycle is dropped and said, not kept (`004-identites-compositions-et-documents.md` A21.8 (e)).
    let user = USER.replace(
        "value = \"base\"\n",
        "value = \"base\"\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\nparent = \"eeee000000000000-0000000000000010\"\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.speed@1\"\nadd = 3.5\n",
    );
    let mut detaching = Detaching::new(&[BASE], &user, &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(user_copy())?;
    assert_eq!(plan.kept(), 1);
    assert_eq!(plan.dropped_overrides().len(), 1);
    assert_eq!(
        detaching.apply(&plan, &mut Detached::new()),
        Err(ComposeError::DetachWouldLose(1))
    );
    assert_eq!(written(&detaching.document)?, before);
    // Without a plan: said so.
    assert_eq!(
        detaching.apply(&DetachPlan::new(), &mut Detached::new()),
        Err(ComposeError::NotPlanned)
    );
    Ok(())
}

/// A frame and its strut, placed: values that hold nothing on the heap.
const FRAME: &str = r#"format = "t3dd.scene.v1"
id = "9f50000000000000-0000000000000001"

[[object]]
id = "9f50000000000000-0000000000000010"
name = "Frame"
order = "a0"

[object."test.placement@1"]
position = [0.0, 1.0, 0.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object]]
id = "9f50000000000000-0000000000000011"
name = "Strut"
parent = "9f50000000000000-0000000000000010"
order = "a0"

[object."test.placement@1"]
position = [0.0, 2.0, 0.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]
"#;

/// An object added keeps its slot: moved under its copy and back, not taken away and put back;
/// (`004-identites-compositions-et-documents.md` A15.6); a detachment undone and done again allocates nothing once warm,
/// but what the values of the copies hold (none here: placements).
#[test]
fn a_detachment_moves_the_objects_added_and_allocates_nothing_once_warm() -> Outcome {
    let holder = id(0x9f51_0000_0000_0000, 0x10);
    let frame_seen = derived_id(&[holder], id(0x9f50_0000_0000_0000, 0x10));
    let user = format!(
        "format = \"t3dd.scene.v1\"\nid = \"9f51000000000000-0000000000000001\"\n\n[[object]]\nid = \"9f51000000000000-0000000000000010\"\nname = \"Holder\"\norder = \"a0\"\ninstance_of = {{ document = \"9f50000000000000-0000000000000001\" }}\n\n[[object.override]]\ntarget = \"9f50000000000000-0000000000000011\"\ncomponent = \"test.placement@1\"\nfield = \"scale\"\nvalue = [2.0, 2.0, 2.0]\n\n[[object]]\nid = \"9f51000000000000-0000000000000011\"\nname = \"Brace\"\nparent = \"{frame_seen}\"\norder = \"a1\"\n\n[[object]]\nid = \"9f51000000000000-0000000000000012\"\nname = \"Pin\"\nparent = \"{frame_seen}\"\norder = \"a2\"\n"
    );
    let brace = id(0x9f51_0000_0000_0000, 0x11);
    let mut detaching = Detaching::new(&[FRAME], &user, &[])?;
    let before = written(&detaching.document)?;
    let slot = detaching.document.find(brace).ok_or("the brace")?;
    let plan = detaching.plan(holder)?;
    let mut undo = Detached::new();
    let mut scratch = ValueScratch::new();
    let Detaching {
        open,
        resolution,
        document,
    } = &mut detaching;
    let from = DetachSources {
        resolution,
        sources: &*open,
        types: &open.types,
    };
    plan.apply(&from, document, &mut scratch, &mut undo)?;
    assert_eq!(document.find(brace), Some(slot), "moved, the same slot");
    undo.revert(document, &open.types)?;
    assert_eq!(document.find(brace), Some(slot));
    assert_eq!(written(document)?, before);
    for _ in 0..8 {
        plan.apply(&from, document, &mut scratch, &mut undo)?;
        undo.revert(document, &open.types)?;
    }
    let mut result = Ok(());
    let counted = allocations_of!(|| {
        result = plan
            .apply(&from, document, &mut scratch, &mut undo)
            .and_then(|()| undo.revert(document, &open.types));
    });
    result?;
    assert_eq!(counted, 0);
    assert_eq!(written(document)?, before);
    Ok(())
}

// ---- the second review of L3 (`004-identites-compositions-et-documents.md` A16) ----

/// The types and the migration steps are known by their stamps: two freezes never share one,
/// a registry changes its own at each declaration; a registry put in place of another, of as
/// many steps, reads every value again (`004-identites-compositions-et-documents.md` A16.1).
#[test]
fn the_decoded_values_follow_the_stamps_of_the_types_and_the_steps() -> Outcome {
    // A step of the crate from version 1: the weight is the mass.
    static CRATE_WEIGHT_IS_MASS: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.crate": 1 => 2, "the weight is the mass",
            ops: [RenameField { from: "weight", to: "mass" }],
            fixture: ("weight = 1.0", "mass = 1.0");
    };
    // A step of another type.
    static OTHER_STEP: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.other": 1 => 2, "a count renamed",
            ops: [RenameField { from: "n", to: "count" }],
            fixture: ("n = 1", "count = 1");
    };
    let first = types()?;
    let second = types()?;
    assert_ne!(first.stamp(), second.stamp(), "two freezes, two stamps");
    assert_eq!(first.clone().stamp(), first.stamp(), "a copy shares it");
    let mut registry = MigrationRegistry::new();
    let before = registry.stamp();
    registry.declare(OTHER_STEP)?;
    assert_ne!(registry.stamp(), before);
    assert_ne!(
        MigrationRegistry::new().stamp(),
        MigrationRegistry::new().stamp()
    );
    // An override written at version 1 of the crate: no step brings it up, then one does.
    let mut open = Open::new()?;
    open.migrations.declare(OTHER_STEP)?;
    open.open(BASE)?;
    let key = open.open(
        r#"format = "t3dd.scene.v1"
id = "9c10000000000000-0000000000000001"

[[object]]
id = "9c10000000000000-0000000000000010"
order = "a0"
instance_of = { document = "eeee000000000000-0000000000000001" }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.crate@1"
field = "weight"
value = 4.0
"#,
    )?;
    let mut resolver = Resolver::new();
    let mut out = Resolution::new();
    open.resolve_with(key, max_depth(), &[], &mut resolver, &mut out)?;
    let state = |out: &Resolution| out.overrides().map(|view| view.state).collect::<Vec<_>>();
    assert_eq!(
        state(&out),
        vec![OverrideState::Unreadable],
        "no step for the crate"
    );
    assert_eq!(out.decoded_kept(), 1, "kept, unreadable");
    let reads = out.decoded_reads();
    // Another registry, in the same place, of as many steps.
    open.migrations = MigrationRegistry::new();
    open.migrations.declare(CRATE_WEIGHT_IS_MASS)?;
    open.resolve_with(key, max_depth(), &[], &mut resolver, &mut out)?;
    assert_eq!(out.decoded_reads(), reads + 1, "read again");
    assert_eq!(state(&out), vec![OverrideState::Applied]);
    let value = open
        .crate_of(
            &out,
            derived_id(&[id(0x9c10_0000_0000_0000, 0x10)], base_crate()),
            &mut Handles::default(),
        )?
        .ok_or("a crate")?;
    assert_eq!(value.mass, 4.0);
    Ok(())
}

/// A user of the base with five overrides that stay — two of them name an object — and one
/// that changes at each turn: the object the crate targets.
fn user_changing(target: StableId) -> String {
    let steady = id(0x9c21_0000_0000_0000, 0x10);
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"9c20000000000000-0000000000000001\"\n\n[[object]]\nid = \"9c20000000000000-0000000000000010\"\norder = \"a0\"\ninstance_of = {{ document = \"eeee000000000000-0000000000000001\" }}\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"count\"\nvalue = 7\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"label\"\nvalue = \"steady\"\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"mass\"\nvalue = 3.0\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{target}\"\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.link@1\"\nadd = {{ to = \"{steady}\" }}\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.placement@1\"\nadd = {{ position = [1.0, 2.0, 3.0], rotation = [0.0, 0.0, 0.0, 1.0], scale = [1.0, 1.0, 1.0] }}\n"
    )
}

/// A text that changes at every resolution keeps the decoded values bounded: compacted by
/// the ratio of the setting, the values used copied apart, their references numbered again,
/// no text read again but the new one; every value stays right (`004-identites-compositions-et-documents.md` A16.2, the
/// review's points F2 and T-3).
#[test]
fn the_decoded_values_stay_bounded_and_a_compaction_reads_nothing() -> Outcome {
    for ratio in [1, 3] {
        let mut open = Open::new()?;
        open.keep_ratio = ratio;
        open.open(BASE)?;
        let key = DocumentKey(id(0x9c20_0000_0000_0000, 1));
        let target = derived_id(&[id(0x9c20_0000_0000_0000, 0x10)], base_crate());
        let mut resolver = Resolver::new();
        let mut out = Resolution::new();
        // The texts that come back at every turn; and the one that changes.
        let steady = 5;
        for turn in 0..40_u64 {
            let aimed = id(0x9c22_0000_0000_0000, 0x100 + turn);
            open.close(key);
            open.open(&user_changing(aimed))?;
            open.resolve_with(key, max_depth(), &[], &mut resolver, &mut out)?;
            assert_eq!(
                out.decoded_reads(),
                steady + 1 + turn,
                "one text read per turn: the new one"
            );
            let bound = usize::try_from(steady)? * (usize::try_from(ratio)? + 1) + 1;
            assert!(
                out.decoded_kept() <= bound,
                "{} > {bound}",
                out.decoded_kept()
            );
            let mut handles = Handles::default();
            let value = open
                .crate_of(&out, target, &mut handles)?
                .ok_or("a crate")?;
            assert_eq!(handles.id(value.target), Some(aimed), "turn {turn}");
            assert_eq!(value.label, "steady");
            assert_eq!((value.count, value.mass), (7, 3.0));
            let index = out.find(target).ok_or("the crate")?;
            let mut link = Link::default();
            assert!(out.write_component(
                (index, open.key::<Link>()?),
                &open.types,
                &open,
                &mut ValueScratch::new(),
                &mut link,
                &mut handles,
            )?);
            assert_eq!(
                handles.id(link.to),
                Some(id(0x9c21_0000_0000_0000, 0x10)),
                "the reference kept, numbered again, turn {turn}"
            );
            let mut placement = Placement::default();
            assert!(out.write_component(
                (index, open.key::<Placement>()?),
                &open.types,
                &open,
                &mut ValueScratch::new(),
                &mut placement,
                &mut Handles::default(),
            )?);
            assert_eq!(placement.position, [1.0, 2.0, 3.0]);
        }
    }
    Ok(())
}

/// A middle composition whose door names the nail of its own board, by a value of its own and
/// by an override: the nail of the same instance, alone and instanced (`004-identites-compositions-et-documents.md` A16.3).
const MID_DOOR: &str = r#"format = "t3dd.scene.v1"
id = "9d10000000000000-0000000000000001"

[[object]]
id = "9d10000000000000-0000000000000020"
name = "Mid board"
order = "a0"
instance_of = { document = "aaaa000000000000-0000000000000001" }

[[object.override]]
target = "aaaa000000000000-0000000000000010"
component = "test.crate@2"
field = "target"
value = "@NAIL@"

[[object]]
id = "9d10000000000000-0000000000000021"
name = "Door"
order = "a1"

[object."test.crate@2"]
label = "door"
mass = 1.0
target = "@NAIL@"
"#;

#[test]
fn a_reference_to_an_object_of_a_nested_instance_follows_its_instance() -> Outcome {
    let mid_board = id(0x9d10_0000_0000_0000, 0x20);
    let door = id(0x9d10_0000_0000_0000, 0x21);
    let nail_in_mid = derived_id(&[mid_board], nail());
    let mut open = Open::new()?;
    open.open(BOARD)?;
    let mid = open.open(&MID_DOOR.replace("@NAIL@", &nail_in_mid.to_string()))?;
    // The door and the board of the middle composition, looked up by the identities `door` and
    // `board` it has there: what each one's reference names.
    let targets = |open: &Open,
                   out: &Resolution,
                   door: StableId,
                   board: StableId|
     -> Outcome<(Option<StableId>, Option<StableId>)> {
        let mut handles = Handles::default();
        let door_crate = open.crate_of(out, door, &mut handles)?.ok_or("the door")?;
        let board_crate = open
            .crate_of(out, board, &mut handles)?
            .ok_or("the board")?;
        Ok((
            handles.id(door_crate.target),
            handles.id(board_crate.target),
        ))
    };
    // Alone, the door of the middle composition keeps its own identity; its board is derived
    // from the instance that holds it.
    let alone = open.resolve(mid)?;
    assert_eq!(
        targets(&open, &alone, door, derived_id(&[mid_board], board()))?,
        (Some(nail_in_mid), Some(nail_in_mid))
    );
    let top = open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9d11000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d11000000000000-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"9d10000000000000-0000000000000001\" }\n",
    )?;
    let outer = id(0x9d11_0000_0000_0000, 0x10);
    let resolution = open.resolve(top)?;
    let nail_seen = derived_id(&[outer, mid_board], nail());
    assert!(resolution.find(nail_seen).is_some());
    // Instanced once more, the door is derived from the outer instance, the board from both.
    assert_eq!(
        targets(
            &open,
            &resolution,
            derived_id(&[outer], door),
            derived_id(&[outer, mid_board], board())
        )?,
        (Some(nail_seen), Some(nail_seen))
    );
    Ok(())
}

/// A shelf that holds a board and includes an accessory document that adds a wedge under that
/// board: instanced, the wedge keeps its place (`004-identites-compositions-et-documents.md` A16.3).
#[test]
fn an_object_an_inclusion_adds_in_a_composition_keeps_its_place_when_instanced() -> Outcome {
    let inner = id(0x9d20_0000_0000_0000, 0x20);
    let wedge = id(0x9d21_0000_0000_0000, 0x10);
    let mut open = Open::new()?;
    open.open(BOARD)?;
    open.open(&format!(
        "format = \"t3dd.scene.v1\"\nid = \"9d21000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d21000000000000-0000000000000010\"\nname = \"Wedge\"\nparent = \"{}\"\norder = \"a0\"\n",
        derived_id(&[inner], board())
    ))?;
    let shelf = open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9d20000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"9d21000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d20000000000000-0000000000000020\"\nname = \"Shelf board\"\norder = \"a0\"\ninstance_of = { document = \"aaaa000000000000-0000000000000001\" }\n",
    )?;
    let alone = open.resolve(shelf)?;
    let parent_of = |resolution: &Resolution, id: StableId| {
        resolution
            .find(id)
            .and_then(|at| resolution.object(at))
            .map(|object| object.parent())
    };
    assert_eq!(
        parent_of(&alone, wedge),
        Some(Some(derived_id(&[inner], board())))
    );
    let top = open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9d22000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d22000000000000-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"9d20000000000000-0000000000000001\" }\n",
    )?;
    let outer = id(0x9d22_0000_0000_0000, 0x10);
    let resolution = open.resolve(top)?;
    assert_eq!(
        parent_of(&resolution, derived_id(&[outer], wedge)),
        Some(Some(derived_id(&[outer, inner], board())))
    );
    Ok(())
}

/// A shelf that adds a shim under the nail of its board.
fn shelf_with_a_shim() -> String {
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"9d30000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d30000000000000-0000000000000020\"\nname = \"Shelf board\"\norder = \"a0\"\ninstance_of = {{ document = \"aaaa000000000000-0000000000000001\" }}\n\n[[object]]\nid = \"9d30000000000000-0000000000000021\"\nname = \"Shim\"\nparent = \"{}\"\norder = \"a1\"\n",
        derived_id(&[id(0x9d30_0000_0000_0000, 0x20)], nail())
    )
}

/// A room that holds the shelf, removes the nail of its board, then `rest`.
fn room_without_the_nail(rest: &str) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"9d31000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d31000000000000-0000000000000010\"\nname = \"Shelf\"\norder = \"a0\"\ninstance_of = {{ document = \"9d30000000000000-0000000000000001\" }}\n\n[[object.override]]\ntarget = \"9d30000000000000-0000000000000020/aaaa000000000000-0000000000000011\"\nremove = true\n{rest}"
    )
}

/// What waits under an object held is held with it: never a root (`004-identites-compositions-et-documents.md` A16.4). A
/// detachment is refused over the object of the room that waits; the shim of the shelf follows
/// its nail and refuses nothing.
#[test]
fn what_waits_under_an_object_held_is_held_too() -> Outcome {
    let shelf = id(0x9d31_0000_0000_0000, 0x10);
    let shim_seen = derived_id(&[shelf], id(0x9d30_0000_0000_0000, 0x21));
    let washer = id(0x9d31_0000_0000_0000, 0x11);
    let with_washer = room_without_the_nail(&format!(
        "\n[[object]]\nid = \"9d31000000000000-0000000000000011\"\nname = \"Washer\"\nparent = \"{shim_seen}\"\norder = \"a1\"\n"
    ));
    let detaching = Detaching::new(&[BOARD, &shelf_with_a_shim()], &with_washer, &[])?;
    let resolution = &detaching.resolution;
    assert_eq!(resolution.find(washer), None, "not a root");
    let mut held = resolution.held().to_vec();
    held.sort_unstable();
    let mut expected = vec![shim_seen, washer];
    expected.sort_unstable();
    assert_eq!(held, expected);
    assert_eq!(
        detaching.plan(shelf).map(drop),
        Err(ComposeError::DetachHeld(washer))
    );
    // The shim alone, held in the composition: it follows its nail.
    let detaching = Detaching::new(
        &[BOARD, &shelf_with_a_shim()],
        &room_without_the_nail(""),
        &[],
    )?;
    assert_eq!(detaching.resolution.held(), &[shim_seen]);
    let mut detaching = detaching;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    // Neither the nail nor its shim is copied: the shim follows its nail out.
    let detached = written(&detaching.document)?;
    assert!(!detached.contains("Shim") && !detached.contains("Nail"));
    assert!(detached.contains("Board"));
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// An object a document included adds under an object of an instance: the detachment of that
/// instance is refused (`004-identites-compositions-et-documents.md` A16.6).
#[test]
fn a_detachment_over_a_child_an_inclusion_adds_is_refused() -> Outcome {
    let holder = id(0x9d40, 0x10);
    let lamp = id(0x9d41_0000_0000_0000, 0x10);
    let layer = format!(
        "format = \"t3dd.scene.v1\"\nid = \"9d41000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d41000000000000-0000000000000010\"\nname = \"Lamp\"\nparent = \"{}\"\norder = \"a0\"\n",
        derived_id(&[holder], board())
    );
    // The inclusion goes in the header, before the objects.
    let room = holding_a_board(0x9d40, "").replacen(
        "\n[[object]]",
        "\n[[include]]\ndocument = \"9d41000000000000-0000000000000001\"\n\n[[object]]",
        1,
    );
    let detaching = Detaching::new(&[BOARD, &layer], &room, &[])?;
    let object = detaching
        .resolution
        .object(detaching.resolution.find(lamp).ok_or("the lamp")?)
        .ok_or("an object")?;
    assert_eq!(object.parent(), Some(derived_id(&[holder], board())));
    let refused = detaching.plan(holder).map(drop);
    assert_eq!(refused, Err(ComposeError::DetachForeignChild(lamp)));
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::DETACH_FOREIGN_CHILD)
    );
    Ok(())
}

/// An object the document adds under an object of the composition, deferred itself, is the
/// document's: moved without being loaded (`004-identites-compositions-et-documents.md` A16.6).
#[test]
fn an_object_added_deferred_is_moved_without_loading() -> Outcome {
    let holder = id(0x9d50, 0x10);
    let lamp = id(0x9d50, 0x11);
    let room = holding_a_board(
        0x9d50,
        &format!(
            "\n[[object]]\nid = \"0000000000009d50-0000000000000011\"\nname = \"Lamp\"\nparent = \"{}\"\norder = \"a1\"\nload = \"deferred\"\n",
            derived_id(&[holder], board())
        ),
    );
    let mut detaching = Detaching::new(&[BOARD], &room, &[])?;
    assert_eq!(detaching.resolution.deferred(), &[lamp]);
    assert_eq!(detaching.resolution.added().collect::<Vec<_>>(), vec![lamp]);
    let before = written(&detaching.document)?;
    let plan = detaching.plan(holder)?;
    let board_copy = plan
        .new_id(derived_id(&[holder], board()))
        .ok_or("the board copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let document = &detaching.document;
    let lamp_slot = document.find(lamp).ok_or("the lamp")?;
    assert_eq!(document.parent(lamp_slot), document.find(board_copy));
    assert_eq!(document.load(lamp_slot), LoadMode::Deferred, "not loaded");
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// The orphaned overrides of the instance go with its link, said by the plan, given back by
/// the undo (`004-identites-compositions-et-documents.md` A16.7).
#[test]
fn a_detachment_says_the_orphans_it_drops() -> Outcome {
    let user = USER.replace(
        "value = \"base\"\n",
        "value = \"base\"\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000099\"\ncomponent = \"test.crate@2\"\nfield = \"label\"\nvalue = \"gone\"\n",
    );
    let mut detaching = Detaching::new(&[BASE], &user, &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(user_copy())?;
    assert_eq!(plan.dropped_overrides().len(), 1);
    let mut dropped = Vec::new();
    for &rank in plan.dropped_overrides() {
        let view = detaching
            .resolution
            .override_at(rank)
            .ok_or("a rank that leads to an override")?;
        dropped.push(view.target);
    }
    assert_eq!(dropped, vec!["eeee000000000000-0000000000000099"]);
    assert!(
        codes::ALL.contains(&&codes::DETACH_DROPPED_OVERRIDES),
        "declared for the command to say"
    );
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    assert!(!written(&detaching.document)?.contains("0000000000000099"));
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before, "given back");
    Ok(())
}

/// The override of another instance whose value names an object of the instance detached
/// names its copy, and again the object when undone (`004-identites-compositions-et-documents.md` A16.5).
#[test]
fn a_detachment_gives_the_overrides_of_other_instances_to_the_copies() -> Outcome {
    let shelf = id(0x9d60, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let room = format!(
        "format = \"t3dd.scene.v1\"\nid = \"0000000000009d60-0000000000000001\"\n\n[[object]]\nid = \"0000000000009d60-0000000000000010\"\nname = \"Shelf\"\norder = \"a0\"\ninstance_of = {{ document = \"bbbb000000000000-0000000000000001\" }}\n\n[[object]]\nid = \"0000000000009d60-0000000000000011\"\nname = \"Door\"\norder = \"a1\"\ninstance_of = {{ document = \"aaaa000000000000-0000000000000001\" }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{nail_seen}\"\n"
    );
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let value_of = |document: &Document| -> Option<String> {
        let door = document.find(id(0x9d60, 0x11))?;
        let table = document.overrides(door).next()?;
        table.value("value").map(str::to_owned)
    };
    assert_eq!(
        value_of(&detaching.document),
        Some(format!("\"{nail_copy}\""))
    );
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(
        value_of(&detaching.document),
        Some(format!("\"{nail_seen}\""))
    );
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// An object added whose order key the file wrote badly is put back by the undo all the same,
/// with that key (`004-identites-compositions-et-documents.md` A16.8).
#[test]
fn an_undo_puts_back_an_order_key_written_badly() -> Outcome {
    let holder = id(0x9d70, 0x10);
    let room = holding_a_board(
        0x9d70,
        &format!(
            "\n[[object]]\nid = \"0000000000009d70-0000000000000011\"\nname = \"Tag\"\nparent = \"{}\"\norder = \"a b\"\n",
            derived_id(&[holder], board())
        ),
    );
    let mut detaching = Detaching::new(&[BOARD], &room, &[])?;
    let before = written(&detaching.document)?;
    assert!(before.contains("order = \"a b\""));
    let plan = detaching.plan(holder)?;
    let board_copy = plan
        .new_id(derived_id(&[holder], board()))
        .ok_or("the board copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let document = &detaching.document;
    let tag = document.find(id(0x9d70, 0x11)).ok_or("the tag")?;
    assert_eq!(document.parent(tag), document.find(board_copy), "moved");
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// `set_written_parent` says its own refusals (`008-api-publique.md` A16.10).
#[test]
fn a_parent_written_is_refused_with_its_own_errors() -> Outcome {
    let mut open = Open::new()?;
    let key = open.open(BOARD)?;
    let board_doc = open.document_mut(key).ok_or("the board")?;
    let nail_slot = board_doc.find(nail()).ok_or("the nail")?;
    let board_slot = board_doc.find(board()).ok_or("the board object")?;
    assert_eq!(
        board_doc.set_written_parent(nail_slot, id(0x77, 1)),
        Err(DocumentError::Stale),
        "no longer a root"
    );
    let refused = board_doc.set_written_parent(board_slot, nail());
    assert_eq!(refused, Err(DocumentError::ParentHeldByDocument(nail())));
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(t3dd_scene::document::codes::PARENT_HELD_BY_DOCUMENT)
    );
    Ok(())
}

/// Two overrides of the same text, written in two documents at two depths, each name what
/// their own document sees: one decoding, two readings (the review's guarantees).
#[test]
fn one_text_in_two_documents_names_what_each_sees() -> Outcome {
    let peg = id(0x9d80_0000_0000_0000, 0x21);
    let mid_board = id(0x9d80_0000_0000_0000, 0x20);
    let peg_text = peg.to_string();
    let mut open = Open::new()?;
    open.open(BOARD)?;
    open.open(&format!(
        "format = \"t3dd.scene.v1\"\nid = \"9d80000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d80000000000000-0000000000000020\"\nname = \"Mid board\"\norder = \"a0\"\ninstance_of = {{ document = \"aaaa000000000000-0000000000000001\" }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{peg_text}\"\n\n[[object]]\nid = \"9d80000000000000-0000000000000021\"\nname = \"Peg\"\norder = \"a1\"\n"
    ))?;
    // The top includes the middle, which holds the peg itself, and instances it twice over:
    // directly, and through a board of its own whose override names the peg as written.
    let top = open.open(&format!(
        "format = \"t3dd.scene.v1\"\nid = \"9d81000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"9d80000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d81000000000000-0000000000000010\"\nname = \"Mid\"\norder = \"a0\"\ninstance_of = {{ document = \"9d80000000000000-0000000000000001\" }}\n\n[[object]]\nid = \"9d81000000000000-0000000000000011\"\nname = \"Own board\"\norder = \"a1\"\ninstance_of = {{ document = \"aaaa000000000000-0000000000000001\" }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{peg_text}\"\n"
    ))?;
    let resolution = open.resolve(top)?;
    let mid = id(0x9d81_0000_0000_0000, 0x10);
    let own = id(0x9d81_0000_0000_0000, 0x11);
    let target_of = |board_seen: StableId| -> Outcome<Option<StableId>> {
        let mut handles = Handles::default();
        let value = open
            .crate_of(&resolution, board_seen, &mut handles)?
            .ok_or("a crate")?;
        Ok(handles.id(value.target))
    };
    // Written in the middle, seen through the instance: its own peg there.
    assert_eq!(
        target_of(derived_id(&[mid, mid_board], board()))?,
        Some(derived_id(&[mid], peg))
    );
    // Written in the top: the peg the top includes.
    assert_eq!(target_of(derived_id(&[own], board()))?, Some(peg));
    // The middle included: its board's override names the peg as it is.
    assert_eq!(target_of(derived_id(&[mid_board], board()))?, Some(peg));
    assert_eq!(resolution.decoded_kept(), 1, "one text, decoded once");
    Ok(())
}

/// The field of an override followed through steps: nested, over two steps; and a field a step
/// takes away is orphaned (the review's guarantees).
#[test]
fn a_field_is_followed_through_nested_names_and_several_steps() -> Outcome {
    static HINGE_STEPS: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.hinge": 1 => 2, "the peg is a pivot",
            ops: [RenameField { from: "peg", to: "pivot" }],
            fixture: ("peg = { length = 1.0 }", "pivot = { length = 1.0 }");
        "test.hinge": 2 => 3, "the pivot is a pin",
            ops: [RenameField { from: "pivot", to: "pin" }],
            fixture: ("pivot = { length = 1.0 }", "pin = { length = 1.0 }");
    };
    // A step takes away a field the type has again today: the count of version 1 is not the
    // count of version 2.
    static CRATE_LOSES_COUNT: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.crate": 1 => 2, "the count of before is gone",
            ops: [RemoveField { name: "count", keep: false }],
            fixture: ("count = 1", "");
    };
    let mut open = Open::new()?;
    open.migrations.declare(HINGE_STEPS)?;
    open.migrations.declare(CRATE_LOSES_COUNT)?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9d90000000000000-0000000000000001\"\n\n[[object]]\nid = \"9d90000000000000-0000000000000010\"\nname = \"Door\"\norder = \"a0\"\n\n[object.\"test.hinge@3\"]\npin = { length = 1.0 }\n\n[object.\"test.crate@2\"]\nlabel = \"door\"\nmass = 1.0\n",
    )?;
    let key = open.open(
        r#"format = "t3dd.scene.v1"
id = "9d91000000000000-0000000000000001"

[[object]]
id = "9d91000000000000-0000000000000010"
order = "a0"
instance_of = { document = "9d90000000000000-0000000000000001" }

[[object.override]]
target = "9d90000000000000-0000000000000010"
component = "test.hinge@1"
field = "peg.length"
value = 2.5

[[object.override]]
target = "9d90000000000000-0000000000000010"
component = "test.crate@1"
field = "count"
value = 4
"#,
    )?;
    let resolution = open.resolve(key)?;
    let mut states: Vec<(String, OverrideState)> = resolution
        .overrides()
        .map(|view| (view.field.to_owned(), view.state))
        .collect();
    states.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        states,
        vec![
            (
                "count".to_owned(),
                OverrideState::Orphaned(OrphanReason::FieldMissing)
            ),
            ("peg.length".to_owned(), OverrideState::Applied),
        ]
    );
    let index = resolution
        .find(derived_id(
            &[id(0x9d91_0000_0000_0000, 0x10)],
            id(0x9d90_0000_0000_0000, 0x10),
        ))
        .ok_or("the door")?;
    let mut hinge = Hinge::default();
    assert!(resolution.write_component(
        (index, open.key::<Hinge>()?),
        &open.types,
        &open,
        &mut ValueScratch::new(),
        &mut hinge,
        &mut Handles::default(),
    )?);
    assert_eq!(hinge.pin.length, 2.5);
    Ok(())
}

// ---- the third review of L3 (`004-identites-compositions-et-documents.md` A16.12) ----

/// Types frozen again with other ranks: the columns of the decoded values of the old types
/// go, and a type that takes the rank of another decodes into a column of its own (the
/// review's point M1).
#[test]
fn other_types_never_decode_into_a_column_of_an_old_type() -> Outcome {
    let mut open = Open::new()?;
    open.open(BASE)?;
    let key = open.open(
        r#"format = "t3dd.scene.v1"
id = "9e00000000000000-0000000000000001"

[[object]]
id = "9e00000000000000-0000000000000010"
order = "a0"
instance_of = { document = "eeee000000000000-0000000000000001" }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "early.thing@1"
add = { level = 3 }

[[object.override]]
target = "eeee000000000000-0000000000000010"
component = "test.crate@2"
field = "label"
value = "kept"
"#,
    )?;
    let mut resolver = Resolver::new();
    let mut out = Resolution::new();
    open.resolve_with(key, max_depth(), &[], &mut resolver, &mut out)?;
    let crate_before = open.key::<Crate>()?;
    // The early thing takes the rank the crate had, whose column holds a crate.
    let texts: Vec<String> = open
        .documents
        .iter()
        .map(written)
        .collect::<Result<_, _>>()?;
    open.types = reversed_types()?;
    assert_eq!(open.key::<EarlyThing>()?, crate_before);
    open.documents.clear();
    for text in &texts {
        let document = reread(&open, text)?;
        open.documents.push(document);
    }
    open.resolve_with(key, max_depth(), &[], &mut resolver, &mut out)?;
    let states: Vec<OverrideState> = out.overrides().map(|view| view.state).collect();
    assert_eq!(states, vec![OverrideState::Applied, OverrideState::Applied]);
    let index = out
        .find(derived_id(&[id(0x9e00_0000_0000_0000, 0x10)], base_crate()))
        .ok_or("the crate")?;
    let mut thing = EarlyThing::default();
    assert!(out.write_component(
        (index, open.key::<EarlyThing>()?),
        &open.types,
        &open,
        &mut ValueScratch::new(),
        &mut thing,
        &mut Handles::default(),
    )?);
    assert_eq!(thing.level, 3);
    Ok(())
}

/// A room that holds a shelf and a door whose overrides are `door_overrides`.
fn room_with_a_door(door_overrides: &str) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"0000000000009e10-0000000000000001\"\n\n[[object]]\nid = \"0000000000009e10-0000000000000010\"\nname = \"Shelf\"\norder = \"a0\"\ninstance_of = {{ document = \"bbbb000000000000-0000000000000001\" }}\n\n[[object]]\nid = \"0000000000009e10-0000000000000011\"\nname = \"Door\"\norder = \"a1\"\ninstance_of = {{ document = \"aaaa000000000000-0000000000000001\" }}\n{door_overrides}"
    )
}

/// The overrides of the door, as the document writes them now.
fn door_overrides(document: &Document) -> Outcome<Vec<(String, String)>> {
    overrides_of(document, id(0x9e10, 0x11))
}

/// The overrides of the instance `instance`, as the document writes them now: each field,
/// and its value or the table it adds.
fn overrides_of(document: &Document, instance: StableId) -> Outcome<Vec<(String, String)>> {
    let slot = document.find(instance).ok_or("the instance")?;
    Ok(document
        .overrides(slot)
        .map(|table| {
            let field = table.text("field").unwrap_or_default().to_owned();
            let value = table
                .value("value")
                .or_else(|| table.value("add"))
                .unwrap_or_default()
                .to_owned();
            (field, value)
        })
        .collect())
}

/// An override is written again from its decoded value, not from its text: a reference
/// written as a literal string follows the copy, and a label whose text is that of an
/// identity copied stays a label (`004-identites-compositions-et-documents.md` A16.12, the review's M2 and its theoretical
/// case).
#[test]
fn an_override_is_written_again_from_its_decoded_value() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let room = room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = '{nail_seen}'\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000011\"\ncomponent = \"test.crate@2\"\nadd = {{ label = \"{nail_seen}\", mass = 1.0, target = '{nail_seen}' }}\n"
    ));
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let overrides = door_overrides(&detaching.document)?;
    assert_eq!(
        overrides.first(),
        Some(&("target".to_owned(), format!("\"{nail_copy}\"")))
    );
    let added = &overrides.get(1).ok_or("the addition")?.1;
    assert!(
        added.contains(&format!("label = \"{nail_seen}\"")),
        "the label stays: {added}"
    );
    assert!(
        added.contains(&format!("target = \"{nail_copy}\"")),
        "the reference follows: {added}"
    );
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// Two overrides of one instance that name copies — one of them twice, in twin tables — are
/// written again in one go, each in its place, the twins kept two; undone, the same bytes
/// (the review's points F7, F8 and T-10).
#[test]
fn the_overrides_of_one_instance_are_written_again_in_their_places() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let room = room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"label\"\nvalue = \"door\"\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{nail_seen}\"\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{board_seen}\"\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.link@1\"\nadd = {{ to = \"{nail_seen}\" }}\n"
    ));
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let board_copy = plan.new_id(board_seen).ok_or("the board copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    assert_eq!(
        door_overrides(&detaching.document)?,
        vec![
            ("label".to_owned(), "\"door\"".to_owned()),
            ("target".to_owned(), format!("\"{nail_copy}\"")),
            ("target".to_owned(), format!("\"{board_copy}\"")),
            (String::new(), format!("{{ to = \"{nail_copy}\" }}")),
        ]
    );
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// A document the room includes names an object of the instance, by a value or by an
/// override: the detachment is refused (`004-identites-compositions-et-documents.md` A16.12, the review's M3).
#[test]
fn a_detachment_named_by_a_document_included_is_refused() -> Outcome {
    let holder = id(0x9e30, 0x10);
    let nail_seen = derived_id(&[holder], nail());
    let layer_key = DocumentKey(id(0x9e31_0000_0000_0000, 1));
    let room = holding_a_board(0x9e30, "").replacen(
        "\n[[object]]",
        "\n[[include]]\ndocument = \"9e31000000000000-0000000000000001\"\n\n[[object]]",
        1,
    );
    let by_value = format!(
        "format = \"t3dd.scene.v1\"\nid = \"9e31000000000000-0000000000000001\"\n\n[[object]]\nid = \"9e31000000000000-0000000000000010\"\nname = \"Door\"\norder = \"a0\"\n\n[object.\"test.crate@2\"]\nlabel = \"door\"\nmass = 1.0\ntarget = \"{nail_seen}\"\n"
    );
    let by_override = format!(
        "format = \"t3dd.scene.v1\"\nid = \"9e31000000000000-0000000000000001\"\n\n[[object]]\nid = \"9e31000000000000-0000000000000010\"\nname = \"Door\"\norder = \"a0\"\ninstance_of = {{ document = \"aaaa000000000000-0000000000000001\" }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{nail_seen}\"\n"
    );
    for layer in [by_value, by_override] {
        let detaching = Detaching::new(&[BOARD, &layer], &room, &[])?;
        let refused = detaching.plan(holder).map(drop);
        assert_eq!(
            refused,
            Err(ComposeError::DetachIncludedReference {
                document: layer_key,
                object: nail_seen
            })
        );
        assert_eq!(
            refused.map_err(|error| error.code()),
            Err(codes::DETACH_INCLUDED_REFERENCE)
        );
    }
    Ok(())
}

/// A field of the instance that a stronger addition of its component replaces is dropped
/// with the link, and said with the orphans (`004-identites-compositions-et-documents.md` A16.12, the review's F9).
#[test]
fn a_detachment_says_the_replaced_overrides_it_drops() -> Outcome {
    static CRATE_WEIGHT_IS_MASS: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.crate": 1 => 2, "the weight is the mass",
            ops: [RenameField { from: "weight", to: "mass" }],
            fixture: ("weight = 1.0", "mass = 1.0");
    };
    let user = USER.replace(
        "value = \"base\"\n",
        "value = \"base\"\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.crate@1\"\nfield = \"weight\"\nvalue = 2.0\n\n[[object.override]]\ntarget = \"eeee000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nadd = { label = \"new\", mass = 5.0 }\n",
    );
    let mut open = Open::new()?;
    open.migrations.declare(CRATE_WEIGHT_IS_MASS)?;
    open.open(BASE)?;
    let key = open.open(&user)?;
    let mut resolution = Resolution::new();
    open.resolve_with(key, max_depth(), &[], &mut Resolver::new(), &mut resolution)?;
    let mut ids = IdSource::new(SessionSeed(0x0bad_cafe), 1)?;
    let mut plan = DetachPlan::new();
    let document = open.document(key).ok_or("the user")?;
    plan_in(
        &mut plan,
        (&open, &resolution, document),
        user_copy(),
        &mut ids,
    )?;
    let mut dropped = Vec::new();
    for &rank in plan.dropped_overrides() {
        let view = resolution
            .override_at(rank)
            .ok_or("a rank that leads to an override")?;
        dropped.push((view.component, view.field, view.state));
    }
    assert_eq!(
        dropped,
        vec![("test.crate@1", "weight", OverrideState::Superseded)]
    );
    assert!(codes::ALL.contains(&&codes::DETACH_DROPPED_OVERRIDES));
    Ok(())
}

/// What a document included adds under an object the room adds, deferred, under an object
/// of the instance, moves with that object: no refusal (the review's F1).
#[test]
fn what_waits_under_an_object_added_deferred_is_not_refused() -> Outcome {
    let holder = id(0x9e40, 0x10);
    let drawer = id(0x9e40, 0x11);
    let knob = id(0x9e41_0000_0000_0000, 0x10);
    let room = holding_a_board(
        0x9e40,
        &format!(
            "\n[[object]]\nid = \"0000000000009e40-0000000000000011\"\nname = \"Drawer\"\nparent = \"{}\"\norder = \"a1\"\nload = \"deferred\"\n",
            derived_id(&[holder], board())
        ),
    )
    .replacen(
        "\n[[object]]",
        "\n[[include]]\ndocument = \"9e41000000000000-0000000000000001\"\n\n[[object]]",
        1,
    );
    let layer = format!(
        "format = \"t3dd.scene.v1\"\nid = \"9e41000000000000-0000000000000001\"\n\n[[object]]\nid = \"9e41000000000000-0000000000000010\"\nname = \"Knob\"\nparent = \"{drawer}\"\norder = \"a0\"\n"
    );
    let mut detaching = Detaching::new(&[BOARD, &layer], &room, &[])?;
    assert_eq!(detaching.resolution.held(), &[knob]);
    let before = written(&detaching.document)?;
    let plan = detaching.plan(holder)?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let document = &detaching.document;
    let drawer_slot = document.find(drawer).ok_or("the drawer")?;
    let board_copy = plan
        .new_id(derived_id(&[holder], board()))
        .ok_or("the board copied")?;
    assert_eq!(document.parent(drawer_slot), document.find(board_copy));
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// What waits under an object of a document included by a composition left out is held
/// with it (`004-identites-compositions-et-documents.md` A16.4, its second half; the review's T-4).
#[test]
fn what_waits_under_an_inclusion_of_a_composition_left_out_is_held() -> Outcome {
    let holder = id(0x9e52_0000_0000_0000, 0x11);
    let dee = id(0x9e51_0000_0000_0000, 0x10);
    let flag = id(0x9e52_0000_0000_0000, 0x12);
    let mut open = Open::new()?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9e51000000000000-0000000000000001\"\n\n[[object]]\nid = \"9e51000000000000-0000000000000010\"\nname = \"Dee\"\norder = \"a0\"\n",
    )?;
    open.open(
        "format = \"t3dd.scene.v1\"\nid = \"9e50000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"9e51000000000000-0000000000000001\"\n\n[[object]]\nid = \"9e50000000000000-0000000000000010\"\nname = \"Cee\"\norder = \"a0\"\n",
    )?;
    let key = open.open(&format!(
        "format = \"t3dd.scene.v1\"\nid = \"9e52000000000000-0000000000000001\"\n\n[[object]]\nid = \"9e52000000000000-0000000000000010\"\nname = \"Wing\"\norder = \"a0\"\nload = \"deferred\"\n\n[[object]]\nid = \"9e52000000000000-0000000000000011\"\nname = \"Holder\"\nparent = \"9e52000000000000-0000000000000010\"\norder = \"a0\"\ninstance_of = {{ document = \"9e50000000000000-0000000000000001\" }}\n\n[[object]]\nid = \"9e52000000000000-0000000000000012\"\nname = \"Flag\"\nparent = \"{}\"\norder = \"a1\"\n",
        derived_id(&[holder], dee)
    ))?;
    let resolution = open.resolve(key)?;
    assert_eq!(resolution.find(flag), None, "not a root");
    assert_eq!(resolution.held(), &[flag]);
    Ok(())
}

/// An undo stopped midway — an object it puts back is gone for a while — takes up where it
/// stopped once it is back, and gives the same bytes (the review's T-11).
#[test]
fn an_undo_stopped_midway_takes_up_where_it_stopped() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let room = format!(
        "{}\n[[object]]\nid = \"0000000000009e10-0000000000000012\"\nname = \"Bracket\"\nparent = \"{board_seen}\"\norder = \"a2\"\n",
        room_with_a_door(&format!(
            "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{nail_seen}\"\n"
        ))
    );
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let types = detaching.open.types.clone();
    // The bracket, moved under the copy of the board, taken away for a while.
    let bracket = detaching
        .document
        .find(id(0x9e10, 0x12))
        .ok_or("the bracket")?;
    let parent = detaching.document.parent(bracket);
    let mut removed = Removed::default();
    detaching
        .document
        .remove_subtree(bracket, &types, &mut removed)?;
    assert_eq!(
        undo.revert(&mut detaching.document, &types),
        Err(ComposeError::ObjectNotFound(id(0x9e10, 0x12)))
    );
    // Back where it was: the undo goes on.
    let after = parent.and_then(|parent| detaching.document.children(Some(parent)).last());
    let back = detaching
        .document
        .restore_subtree(&removed, after, &types)?;
    assert_eq!(detaching.document.parent(back), parent);
    undo.revert(&mut detaching.document, &types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// An override whose state the decoded values give — a field the type lacks — keeps the
/// right row through the resolution that compacts them: the detachment right after does not
/// take it for one that names a copy (the review's F2).
#[test]
fn no_override_keeps_a_row_moved_by_a_compaction() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let room = |turn: u32| {
        room_with_a_door(&format!(
            "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"label\"\nvalue = \"turn {turn}\"\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"nope\"\nvalue = 1\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{nail_seen}\"\n"
        ))
    };
    let key = DocumentKey(id(0x9e10, 1));
    let mut open = Open::new()?;
    open.open(BOARD)?;
    open.open(SHELF)?;
    let mut resolver = Resolver::new();
    let mut out = Resolution::new();
    let mut kept = 0;
    let mut compacted = false;
    for turn in 0..8 {
        open.close(key);
        open.open(&room(turn))?;
        open.resolve_with(key, max_depth(), &[], &mut resolver, &mut out)?;
        if out.decoded_kept() < kept {
            compacted = true;
            break;
        }
        kept = out.decoded_kept();
    }
    assert!(compacted, "a resolution compacted");
    let states: Vec<OverrideState> = out
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(
        states,
        vec![
            OverrideState::Applied,
            OverrideState::Orphaned(OrphanReason::FieldMissing),
            OverrideState::Applied
        ]
    );
    let document = open.take(key).ok_or("the room")?;
    let mut detaching = Detaching {
        open,
        resolution: out,
        document,
    };
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let overrides = door_overrides(&detaching.document)?;
    assert_eq!(
        overrides.get(1..),
        Some(
            &[
                ("nope".to_owned(), "1".to_owned()),
                ("target".to_owned(), format!("\"{nail_copy}\"")),
            ][..]
        )
    );
    Ok(())
}

/// Once warm, a compaction allocates nothing: a resolution that compacts allocates as much
/// as one that only reads its new text (the review's F6).
#[test]
fn a_warm_compaction_allocates_nothing() -> Outcome {
    let mut open = Open::new()?;
    open.open(BASE)?;
    let key = DocumentKey(id(0x9c20_0000_0000_0000, 1));
    let mut resolver = Resolver::new();
    let mut out = Resolution::new();
    let mut kept = 0;
    let mut counts = Vec::new();
    for turn in 0..160_u64 {
        open.close(key);
        open.open(&user_changing(id(0x9c22_0000_0000_0000, 0x100 + turn)))?;
        let mut result = Ok(());
        let counted = allocations_of!(|| {
            result = open.resolve_with(key, max_depth(), &[], &mut resolver, &mut out);
        });
        result?;
        let compacted = out.decoded_kept() < kept;
        kept = out.decoded_kept();
        if turn >= 96 {
            counts.push((compacted, counted));
        }
    }
    assert!(
        counts.iter().any(|&(compacted, _)| compacted),
        "it compacts"
    );
    assert!(
        counts.iter().any(|&(compacted, _)| !compacted),
        "and it does not"
    );
    let first = counts.first().map(|&(_, counted)| counted);
    assert!(
        counts.iter().all(|&(_, counted)| Some(counted) == first),
        "{counts:?}"
    );
    Ok(())
}

// ---- the conformity review of L3 (`004-identites-compositions-et-documents.md` A16.13) ----

/// A track the copies take over: one written on the room's shelf, one its shelf board holds
/// in the shelf document.
const SHELF_BOARD_TRACK: &str = "\n[[object.track]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"mass\"\ncurve = { kind = \"linear\", rate = \"30000/1001\", keys = [{ t = 0, v = 0.0 }, { t = 1001, v = 1.0 }] }\n";

/// The tracks of the instance, and those of an instance copied, that target objects of the
/// composition target the copies after a detachment, and the objects again once undone.
#[test]
fn a_detachment_gives_the_tracks_to_the_copies() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let shelf_source = format!("{SHELF}{SHELF_BOARD_TRACK}");
    let room = room_with_a_door("").replacen(
        "instance_of = { document = \"bbbb000000000000-0000000000000001\" }\n",
        "instance_of = { document = \"bbbb000000000000-0000000000000001\" }\n\n[[object.track]]\ntarget = \"bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000011\"\ncomponent = \"test.crate@2\"\nfield = \"mass\"\ncurve = { kind = \"linear\", rate = \"30000/1001\", keys = [{ t = 0, v = 0.0 }, { t = 1001, v = 1.0 }] }\n",
        1,
    );
    let mut detaching = Detaching::new(&[BOARD, &shelf_source], &room, &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let board_copy = plan.new_id(board_seen).ok_or("the board copied")?;
    let shelf_board_copy = plan
        .new_id(derived_id(&[shelf], shelf_board()))
        .ok_or("the shelf board copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let document = &detaching.document;
    let targets_of = |id: StableId| -> Outcome<Vec<String>> {
        let slot = document.find(id).ok_or("an object")?;
        let mut targets = Vec::new();
        document.track_targets(slot, &mut |target| {
            targets.push(target.unwrap_or_default().to_owned());
        });
        Ok(targets)
    };
    assert_eq!(targets_of(shelf)?, vec![nail_copy.to_string()]);
    assert_eq!(targets_of(shelf_board_copy)?, vec![board_copy.to_string()]);
    let detached = written(&detaching.document)?;
    for copy in [nail_copy, board_copy] {
        assert!(
            detached.contains(&format!("target = \"{copy}\"")),
            "{detached}"
        );
    }
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// A track of the instance whose target names no object copied refuses the detachment: the
/// plan alone says it, a dry run tells the truth (`004-identites-compositions-et-documents.md` A16.15).
#[test]
fn a_track_that_targets_nothing_copied_refuses_the_detachment() -> Outcome {
    let holder = id(0x9e60, 0x10);
    let room = holding_a_board(
        0x9e60,
        "\n[[object.track]]\ntarget = \"aaaa000000000000-0000000000000099\"\ncomponent = \"test.crate@2\"\nfield = \"mass\"\ncurve = { kind = \"linear\", rate = \"30000/1001\", keys = [{ t = 0, v = 0.0 }, { t = 1001, v = 1.0 }] }\n",
    );
    let detaching = Detaching::new(&[BOARD], &room, &[])?;
    let refused = detaching.plan(holder).map(drop);
    assert_eq!(refused, Err(ComposeError::TrackUnwritable(holder)));
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(t3dd_scene::format::codes::VALUE_UNWRITABLE)
    );
    Ok(())
}

/// An orphaned override of another instance that names an object copied is decoded for the
/// plan and names the copy after the detachment.
#[test]
fn an_orphaned_override_that_names_a_copy_follows_it() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let room = room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000099\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{nail_seen}\"\n"
    ));
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let states: Vec<OverrideState> = detaching
        .resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(
        states,
        vec![OverrideState::Orphaned(OrphanReason::TargetMissing)],
        "still orphaned"
    );
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    assert_eq!(
        door_overrides(&detaching.document)?,
        vec![("target".to_owned(), format!("\"{nail_copy}\""))]
    );
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// An override of a field through a tuple (`held.0`) applies, and names the copy after the
/// detachment: written again by the reflection and the one reader of values.
#[test]
fn an_override_through_a_tuple_follows_the_copy() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let room = room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.held_link@1\"\nadd = {{ held = \"{board_seen}\" }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.held_link@1\"\nfield = \"held.0\"\nvalue = \"{nail_seen}\"\n"
    ));
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let states: Vec<OverrideState> = detaching
        .resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(states, vec![OverrideState::Applied; 2]);
    let door_board = derived_id(&[id(0x9e10, 0x11)], board());
    let mut handles = Handles::default();
    let index = detaching.resolution.find(door_board).ok_or("the board")?;
    let mut link = HeldLink::default();
    assert!(detaching.resolution.write_component(
        (index, detaching.open.key::<HeldLink>()?),
        &detaching.open.types,
        &detaching.open,
        &mut ValueScratch::new(),
        &mut link,
        &mut handles,
    )?);
    assert_eq!(handles.id(link.held.0), Some(nail_seen), "applied");
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let board_copy = plan.new_id(board_seen).ok_or("the board copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    assert_eq!(
        door_overrides(&detaching.document)?,
        vec![
            (String::new(), format!("{{ held = \"{board_copy}\" }}")),
            ("held.0".to_owned(), format!("\"{nail_copy}\"")),
        ]
    );
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// A plan is applied only with the resolution it was made from: another refuses it, stale.
#[test]
fn a_plan_of_another_resolution_is_refused() -> Outcome {
    let holder = id(0x9e70, 0x10);
    let mut detaching = Detaching::new(&[BOARD], &holding_a_board(0x9e70, ""), &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(holder)?;
    detaching.resolution = detaching.open.resolve(BOARD_KEY)?;
    let mut undo = Detached::new();
    assert_eq!(
        detaching.apply(&plan, &mut undo),
        Err(ComposeError::Stale(holder))
    );
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// `rewrite_overrides` gives values, never a removal: refused, nothing changed.
#[test]
fn rewriting_an_override_into_a_removal_is_refused() -> Outcome {
    let room = room_with_a_door(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"label\"\nvalue = \"door\"\n",
    );
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let before = written(&detaching.document)?;
    let door = detaching
        .document
        .find(id(0x9e10, 0x11))
        .ok_or("the door")?;
    let refused = detaching.document.rewrite_overrides(
        door,
        &mut |_| Some(OverrideEdit::Remove),
        &mut KeysReplaced::default(),
    );
    assert_eq!(refused, Err(DocumentError::Unwritable));
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

/// A document included whose roots are all deferred, never walked, still refuses a
/// detachment when it names an object copied.
#[test]
fn an_inclusion_never_walked_still_refuses_a_detachment() -> Outcome {
    let holder = id(0x9e80, 0x10);
    let nail_seen = derived_id(&[holder], nail());
    let room = holding_a_board(0x9e80, "").replacen(
        "\n[[object]]",
        "\n[[include]]\ndocument = \"9e81000000000000-0000000000000001\"\n\n[[object]]",
        1,
    );
    let layer = format!(
        "format = \"t3dd.scene.v1\"\nid = \"9e81000000000000-0000000000000001\"\n\n[[object]]\nid = \"9e81000000000000-0000000000000010\"\nname = \"Door\"\norder = \"a0\"\nload = \"deferred\"\n\n[object.\"test.crate@2\"]\nlabel = \"door\"\nmass = 1.0\ntarget = \"{nail_seen}\"\n"
    );
    let detaching = Detaching::new(&[BOARD, &layer], &room, &[])?;
    assert_eq!(
        detaching.resolution.find(id(0x9e81_0000_0000_0000, 0x10)),
        None,
        "never walked"
    );
    assert_eq!(
        detaching.plan(holder).map(drop),
        Err(ComposeError::DetachIncludedReference {
            document: DocumentKey(id(0x9e81_0000_0000_0000, 1)),
            object: nail_seen
        })
    );
    Ok(())
}

// ---- an override through a tuple of several fields (`004-identites-compositions-et-documents.md` A16.14) ----

/// A room whose door adds a pair (a reference to the shelf's board, and 7), then sets its
/// rank 0 to the shelf's nail.
fn room_with_a_pair() -> String {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.pair_link@1\"\nadd = {{ pair = [\"{board_seen}\", 7] }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.pair_link@1\"\nfield = \"pair.0\"\nvalue = \"{nail_seen}\"\n"
    ))
}

/// An override of `pair.0`, a rank of a tuple of two fields, applies and leaves the other
/// rank as it was.
#[test]
fn an_override_through_a_tuple_of_several_fields_applies() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let detaching = Detaching::new(&[BOARD, SHELF], &room_with_a_pair(), &[])?;
    let states: Vec<OverrideState> = detaching
        .resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(states, vec![OverrideState::Applied; 2]);
    let door_board = derived_id(&[id(0x9e10, 0x11)], board());
    let index = detaching.resolution.find(door_board).ok_or("the board")?;
    let mut handles = Handles::default();
    let mut link = PairLink::default();
    assert!(detaching.resolution.write_component(
        (index, detaching.open.key::<PairLink>()?),
        &detaching.open.types,
        &detaching.open,
        &mut ValueScratch::new(),
        &mut link,
        &mut handles,
    )?);
    assert_eq!(handles.id(link.pair.0), Some(nail_seen), "rank 0 set");
    assert_eq!(link.pair.1, 7, "rank 1 untouched");
    Ok(())
}

/// An override of `pair.0` that names an object copied names its copy after the
/// detachment, and the object again once undone.
#[test]
fn an_override_through_a_tuple_of_several_fields_follows_the_copy() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room_with_a_pair(), &[])?;
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let board_copy = plan.new_id(board_seen).ok_or("the board copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    assert_eq!(
        door_overrides(&detaching.document)?,
        vec![
            (String::new(), format!("{{ pair = [\"{board_copy}\", 7] }}")),
            ("pair.0".to_owned(), format!("\"{nail_copy}\"")),
        ]
    );
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

// ---- the second conformity review of L3 (`004-identites-compositions-et-documents.md` A16.15) ----

/// The overrides of the door: an addition of two ends, both the shelf's board, then its
/// rank 0 set to the shelf's nail.
fn room_with_two_ends() -> String {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.ends_link@1\"\nadd = {{ ends = [\"{board_seen}\", \"{board_seen}\"] }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.ends_link@1\"\nfield = \"ends.0\"\nvalue = \"{nail_seen}\"\n"
    ))
}

/// A rank of a tuple whose other rank holds a reference: the override applies, the other
/// rank keeps its reference, and the detachment writes both overrides again for the copies.
#[test]
fn a_rank_beside_a_reference_applies_and_leaves_it() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room_with_two_ends(), &[])?;
    let states: Vec<OverrideState> = detaching
        .resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(states, vec![OverrideState::Applied; 2]);
    let door_board = derived_id(&[id(0x9e10, 0x11)], board());
    let index = detaching.resolution.find(door_board).ok_or("the board")?;
    let mut handles = Handles::default();
    let mut link = EndsLink::default();
    assert!(detaching.resolution.write_component(
        (index, detaching.open.key::<EndsLink>()?),
        &detaching.open.types,
        &detaching.open,
        &mut ValueScratch::new(),
        &mut link,
        &mut handles,
    )?);
    assert_eq!(handles.id(Some(link.ends.0)), Some(nail_seen), "rank 0 set");
    assert_eq!(
        handles.id(Some(link.ends.1)),
        Some(board_seen),
        "rank 1 kept"
    );
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let board_copy = plan.new_id(board_seen).ok_or("the board copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    assert_eq!(
        door_overrides(&detaching.document)?,
        vec![
            (
                String::new(),
                format!("{{ ends = [\"{board_copy}\", \"{board_copy}\"] }}")
            ),
            ("ends.0".to_owned(), format!("\"{nail_copy}\"")),
        ]
    );
    Ok(())
}

/// A field through a tuple written at an older version of its type decodes through the
/// migration steps, and applies.
#[test]
fn a_tuple_of_an_older_version_decodes_through_the_steps() -> Outcome {
    static COUPLE_IS_PAIR: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.twin_link": 1 => 2, "the couple is a pair",
            ops: [RenameField { from: "couple", to: "pair" }],
            fixture: ("couple = [\"0000000000000000-0000000000000001\", 1]", "pair = [\"0000000000000000-0000000000000001\", 1]");
    };
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let mut open = Open::new()?;
    open.migrations.declare(COUPLE_IS_PAIR)?;
    open.open(BOARD)?;
    open.open(SHELF)?;
    let key = open.open(&room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.twin_link@1\"\nadd = {{ couple = [\"{board_seen}\", 7] }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.twin_link@1\"\nfield = \"couple.0\"\nvalue = \"{nail_seen}\"\n"
    )))?;
    let resolution = open.resolve(key)?;
    let states: Vec<OverrideState> = resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(states, vec![OverrideState::Applied; 2]);
    let door_board = derived_id(&[id(0x9e10, 0x11)], board());
    let index = resolution.find(door_board).ok_or("the board")?;
    let mut handles = Handles::default();
    let mut link = TwinLink::default();
    assert!(resolution.write_component(
        (index, open.key::<TwinLink>()?),
        &open.types,
        &open,
        &mut ValueScratch::new(),
        &mut link,
        &mut handles,
    )?);
    assert_eq!(handles.id(link.pair.0), Some(nail_seen), "rank 0 set");
    assert_eq!(link.pair.1, 7, "rank 1 untouched");
    Ok(())
}

/// An override of another instance kept unread whose text names an object the detachment
/// copies refuses the plan: nothing could write it again.
#[test]
fn an_unreadable_override_naming_a_copy_refuses_the_plan() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let room = room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = {{ to = \"{nail_seen}\" }}\n"
    ));
    let detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let states: Vec<OverrideState> = detaching
        .resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(states, vec![OverrideState::Unreadable]);
    let refused = detaching.plan(shelf).map(drop);
    assert_eq!(
        refused,
        Err(ComposeError::DetachUnreadableReference {
            owner: id(0x9e10, 0x11),
            object: nail_seen
        })
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::DETACH_UNREADABLE_REFERENCE)
    );
    Ok(())
}

/// An override of another instance whose source is missing, or whose target an override
/// removed, that names an object copied follows the copy too.
#[test]
fn overrides_waiting_for_a_source_or_removed_follow_the_copy() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let crate_box = id(0x9e10, 0x12);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let room = format!(
        "{}\n[[object]]\nid = \"0000000000009e10-0000000000000012\"\nname = \"Box\"\norder = \"a2\"\ninstance_of = {{ document = \"9e9f000000000000-0000000000000001\" }}\n\n[[object.override]]\ntarget = \"9e9f000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{nail_seen}\"\n",
        room_with_a_door(&format!(
            "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000011\"\nremove = true\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000011\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = \"{nail_seen}\"\n"
        ))
    );
    let mut detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let state_of = |owner: StableId, field: &str| {
        detaching
            .resolution
            .overrides()
            .find(|view| view.owner == owner && view.field == field)
            .map(|view| view.state)
    };
    assert_eq!(
        state_of(id(0x9e10, 0x11), "target"),
        Some(OverrideState::Orphaned(OrphanReason::TargetRemoved))
    );
    assert_eq!(
        state_of(crate_box, "target"),
        Some(OverrideState::SourceMissing)
    );
    let before = written(&detaching.document)?;
    let plan = detaching.plan(shelf)?;
    let nail_copy = plan.new_id(nail_seen).ok_or("the nail copied")?;
    let mut undo = Detached::new();
    detaching.apply(&plan, &mut undo)?;
    let followed = ("target".to_owned(), format!("\"{nail_copy}\""));
    assert_eq!(door_overrides(&detaching.document)?.get(1), Some(&followed));
    assert_eq!(
        overrides_of(&detaching.document, crate_box)?,
        vec![followed.clone()]
    );
    undo.revert(&mut detaching.document, &detaching.open.types)?;
    assert_eq!(written(&detaching.document)?, before);
    Ok(())
}

// ---- the third conformity review of L3 (`004-identites-compositions-et-documents.md` A16.17) ----

/// An override waiting for its target whose type holds no reference is kept as « nothing to
/// keep »: its type is looked for by its name once, not at every resolution.
#[test]
fn a_waiting_override_without_references_is_kept_as_nothing() -> Outcome {
    let kept = |room: &str| -> Outcome<(usize, u64)> {
        let mut open = Open::new()?;
        open.open(BOARD)?;
        open.open(SHELF)?;
        let key = open.open(room)?;
        let mut resolver = Resolver::new();
        let mut out = Resolution::new();
        for _ in 0..3 {
            open.resolve_with(key, max_depth(), &[], &mut resolver, &mut out)?;
        }
        Ok((out.decoded_kept(), out.decoded_reads()))
    };
    let without = kept(&room_with_a_door(""))?;
    let with = kept(&room_with_a_door(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000099\"\ncomponent = \"test.placement@1\"\nadd = { position = [1.0, 2.0, 3.0], rotation = [0.0, 0.0, 0.0, 1.0], scale = [1.0, 1.0, 1.0] }\n",
    ))?;
    assert_eq!(with.0, without.0 + 1, "the answer kept");
    assert_eq!(with.1, without.1, "nothing read");
    Ok(())
}

/// An override waiting for its target that cannot be read and whose text names an object
/// copied refuses the plan; one that names an object not copied does not.
#[test]
fn a_waiting_override_unread_naming_a_copy_refuses_the_plan() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let waiting = |named: StableId| {
        room_with_a_door(&format!(
            "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000099\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = {{ to = \"{named}\" }}\n"
        ))
    };
    let detaching = Detaching::new(&[BOARD, SHELF], &waiting(nail_seen), &[])?;
    let states: Vec<OverrideState> = detaching
        .resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(
        states,
        vec![OverrideState::Orphaned(OrphanReason::TargetMissing)]
    );
    let refused = detaching.plan(shelf).map(drop);
    assert_eq!(
        refused,
        Err(ComposeError::DetachUnreadableReference {
            owner: id(0x9e10, 0x11),
            object: nail_seen
        })
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::DETACH_UNREADABLE_REFERENCE)
    );
    // An object of the door's own board: not copied, nothing refused.
    let door_board = derived_id(&[id(0x9e10, 0x11)], board());
    let detaching = Detaching::new(&[BOARD, SHELF], &waiting(door_board), &[])?;
    assert!(detaching.plan(shelf).is_ok());
    Ok(())
}

/// An identity glued to other digits or dashes in an unread text is found all the same.
#[test]
fn an_identity_glued_in_an_unread_text_is_found() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let room = room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.crate@2\"\nfield = \"target\"\nvalue = {{ to = \"ff{nail_seen}-1\" }}\n"
    ));
    let detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    assert_eq!(
        detaching.plan(shelf).map(drop),
        Err(ComposeError::DetachUnreadableReference {
            owner: id(0x9e10, 0x11),
            object: nail_seen
        })
    );
    Ok(())
}

/// A field through a tuple of one field, written at an older version of its type, decodes
/// through the steps and applies.
#[test]
fn a_tuple_of_one_field_of_an_older_version_decodes() -> Outcome {
    static HOLD_IS_HELD: &[t3dd_scene::migrate::MigrationStep] = t3dd_scene::scene_migrations! {
        "test.held_twin": 1 => 2, "the hold is held",
            ops: [RenameField { from: "hold", to: "held" }],
            fixture: ("hold = \"0000000000000000-0000000000000001\"", "held = \"0000000000000000-0000000000000001\"");
    };
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let mut open = Open::new()?;
    open.migrations.declare(HOLD_IS_HELD)?;
    open.open(BOARD)?;
    open.open(SHELF)?;
    let key = open.open(&room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.held_twin@1\"\nadd = {{ hold = \"{board_seen}\" }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.held_twin@1\"\nfield = \"hold.0\"\nvalue = \"{nail_seen}\"\n"
    )))?;
    let resolution = open.resolve(key)?;
    let states: Vec<OverrideState> = resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(states, vec![OverrideState::Applied; 2]);
    let door_board = derived_id(&[id(0x9e10, 0x11)], board());
    let index = resolution.find(door_board).ok_or("the board")?;
    let mut handles = Handles::default();
    let mut twin = HeldTwin::default();
    assert!(resolution.write_component(
        (index, open.key::<HeldTwin>()?),
        &open.types,
        &open,
        &mut ValueScratch::new(),
        &mut twin,
        &mut handles,
    )?);
    assert_eq!(handles.id(twin.held.0), Some(nail_seen));
    Ok(())
}

/// An override of another instance whose value cannot be written again — the default value
/// around its field, another field, holds what the format cannot write — refuses the plan,
/// before `apply`.
#[test]
fn an_override_that_cannot_be_written_again_refuses_the_plan() -> Outcome {
    let shelf = id(0x9e10, 0x10);
    let nail_seen = derived_id(&[shelf, shelf_board()], nail());
    let board_seen = derived_id(&[shelf, shelf_board()], board());
    let room = room_with_a_door(&format!(
        "\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.loose_link@1\"\nadd = {{ to = \"{board_seen}\", spare = [\"{board_seen}\", 1] }}\n\n[[object.override]]\ntarget = \"aaaa000000000000-0000000000000010\"\ncomponent = \"test.loose_link@1\"\nfield = \"to\"\nvalue = \"{nail_seen}\"\n"
    ));
    let detaching = Detaching::new(&[BOARD, SHELF], &room, &[])?;
    let states: Vec<OverrideState> = detaching
        .resolution
        .overrides()
        .filter(|view| view.owner == id(0x9e10, 0x11))
        .map(|view| view.state)
        .collect();
    assert_eq!(states, vec![OverrideState::Applied; 2]);
    let refused = detaching.plan(shelf).map(drop);
    assert_eq!(
        refused,
        Err(ComposeError::OverrideUnwritable(id(0x9e10, 0x11)))
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(t3dd_scene::format::codes::VALUE_UNWRITABLE)
    );
    Ok(())
}

/// A track added to the document after the plan, that targets no object copied: `apply`
/// refuses it too, and the document is given back byte for byte.
#[test]
fn a_track_added_after_the_plan_is_refused_by_apply() -> Outcome {
    let holder = id(0x9e60, 0x10);
    let planned = Detaching::new(&[BOARD], &holding_a_board(0x9e60, ""), &[])?;
    let plan = planned.plan(holder)?;
    let mut tracked = Detaching::new(
        &[BOARD],
        &holding_a_board(
            0x9e60,
            "\n[[object.track]]\ntarget = \"aaaa000000000000-0000000000000099\"\ncomponent = \"test.crate@2\"\nfield = \"mass\"\ncurve = { kind = \"linear\", rate = \"30000/1001\", keys = [{ t = 0, v = 0.0 }, { t = 1001, v = 1.0 }] }\n",
        ),
        &[],
    )?;
    let before = written(&tracked.document)?;
    let from = DetachSources {
        resolution: &planned.resolution,
        sources: &planned.open,
        types: &planned.open.types,
    };
    let mut undo = Detached::new();
    assert_eq!(
        plan.apply(
            &from,
            &mut tracked.document,
            &mut ValueScratch::new(),
            &mut undo
        ),
        Err(ComposeError::TrackUnwritable(holder))
    );
    assert_eq!(written(&tracked.document)?, before);
    Ok(())
}

// ---- the override of a parent (`004-identites-compositions-et-documents.md` A21) ----

/// A source: a table with a lamp on it, and a shelf.
const FURNITURE: &str = r#"format = "t3dd.scene.v1"
id = "5a5a000000000000-0000000000000001"

[[object]]
id = "5a5a000000000000-0000000000000010"
name = "Table"
order = "a0"

[[object]]
id = "5a5a000000000000-0000000000000011"
name = "Lamp"
parent = "5a5a000000000000-0000000000000010"
order = "a0"

[[object]]
id = "5a5a000000000000-0000000000000012"
name = "Shelf"
order = "a1"
"#;

const FURNISHED_KEY: DocumentKey = DocumentKey(StableId::from_parts(0x5b5b_0000_0000_0000, 1));

/// A room with an instance of the furniture, `overrides` under it, and a note of its own under
/// the instance.
fn furnished(overrides: &str) -> String {
    format!(
        r#"format = "t3dd.scene.v1"
id = "5b5b000000000000-0000000000000001"

[[object]]
id = "5b5b000000000000-0000000000000010"
name = "Furniture"
order = "a0"
instance_of = {{ document = "5a5a000000000000-0000000000000001" }}
{overrides}
[[object]]
id = "5b5b000000000000-0000000000000020"
name = "Note"
parent = "5b5b000000000000-0000000000000010"
order = "a9"
"#
    )
}

/// An override that moves the object of origin `target` under the one of origin `parent`.
fn moved(target: u64, parent: &str) -> String {
    format!(
        "\n[[object.override]]\ntarget = \"5a5a000000000000-{target:016x}\"\nparent = \"{parent}\"\n"
    )
}

/// The chain of the furniture object of origin `rank`.
fn furniture_chain(rank: u64) -> String {
    format!("5a5a000000000000-{rank:016x}")
}

/// The final identity of the furniture object of origin `rank`, seen in the room.
fn in_room(rank: u64) -> StableId {
    derived_id(
        &[id(0x5b5b_0000_0000_0000, 0x10)],
        id(0x5a5a_0000_0000_0000, rank),
    )
}

/// The furniture and a room with `overrides`, resolved.
fn furnished_room(overrides: &str) -> Outcome<(Open, Resolution)> {
    let mut open = Open::new()?;
    open.open(FURNITURE)?;
    open.open(&furnished(overrides))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    Ok((open, resolution))
}

/// The parent of `object` in `resolution`.
fn parent_in(resolution: &Resolution, object: StableId) -> Outcome<Option<StableId>> {
    let index = resolution.find(object).ok_or("the object is resolved")?;
    Ok(resolution.object(index).ok_or("the object")?.parent())
}

/// The states of the `parent` overrides of `resolution`, by the final identity of their target.
fn parent_states(resolution: &Resolution) -> Vec<(StableId, OverrideState)> {
    let mut states: Vec<(StableId, OverrideState)> = resolution
        .overrides()
        .filter(|view| view.kind == OverrideKind::Parent)
        .map(|view| (view.target_id, view.state))
        .collect();
    states.sort_by_key(|(target, _)| *target);
    states
}

/// `states` in the order `parent_states` gives: by the final identity of the target.
fn sorted(mut states: Vec<(StableId, OverrideState)>) -> Vec<(StableId, OverrideState)> {
    states.sort_by_key(|(target, _)| *target);
    states
}

/// Every parent comes before its children in a resolution.
fn parents_first(resolution: &Resolution) -> bool {
    resolution.objects().enumerate().all(|(rank, object)| {
        object
            .parent_index()
            .is_none_or(|parent| (parent as usize) < rank)
    })
}

#[test]
fn override_parent_moves_object_in_instance() -> Outcome {
    let (_, resolution) = furnished_room(&moved(0x11, &furniture_chain(0x12)))?;
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x12)));
    assert_eq!(
        parent_states(&resolution),
        vec![(in_room(0x11), OverrideState::Applied)]
    );
    assert!(
        parents_first(&resolution),
        "the shelf comes before the lamp now under it"
    );
    // Its identity does not change.
    assert!(resolution.find(in_room(0x11)).is_some());
    // An empty chain: the instance itself.
    let (_, resolution) = furnished_room(&moved(0x11, ""))?;
    assert_eq!(
        parent_in(&resolution, in_room(0x11))?,
        Some(id(0x5b5b_0000_0000_0000, 0x10))
    );
    Ok(())
}

#[test]
fn override_parent_missing_is_orphaned_then_returns() -> Outcome {
    let overrides = moved(0x11, &furniture_chain(0x99));
    let (_, resolution) = furnished_room(&overrides)?;
    assert_eq!(
        parent_states(&resolution),
        vec![(
            in_room(0x11),
            OverrideState::Orphaned(OrphanReason::ParentMissing)
        )]
    );
    assert_eq!(
        parent_in(&resolution, in_room(0x10))?,
        Some(id(0x5b5b_0000_0000_0000, 0x10))
    );
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x10)));
    assert!(resolution.orphaned().count() == 1, "listed");
    // The parent comes back to the source: the override applies again.
    let mut open = Open::new()?;
    open.open(&format!(
        "{FURNITURE}\n[[object]]\nid = \"5a5a000000000000-0000000000000099\"\nname = \"Crate\"\norder = \"a2\"\n"
    ))?;
    open.open(&furnished(&overrides))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x99)));
    assert!(parents_first(&resolution));
    Ok(())
}

#[test]
fn override_parent_deferred_waits() -> Outcome {
    let mut open = Open::new()?;
    open.open(&FURNITURE.replace(
        "name = \"Shelf\"\norder = \"a1\"\n",
        "name = \"Shelf\"\norder = \"a1\"\nload = \"deferred\"\n",
    ))?;
    open.open(&furnished(&moved(0x11, &furniture_chain(0x12))))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    // The lamp waits with its new parent: neither under the table nor a root.
    assert!(resolution.find(in_room(0x11)).is_none());
    assert!(resolution.held().contains(&in_room(0x11)));
    assert!(resolution.deferred().contains(&in_room(0x12)));
    // Its override waits with it: deferred, not orphaned.
    assert_eq!(
        parent_states(&resolution),
        vec![(in_room(0x11), OverrideState::Deferred)]
    );
    Ok(())
}

/// The furniture with a book and a vase on the shelf.
fn furniture_with_shelf_items() -> String {
    format!(
        "{FURNITURE}\n[[object]]\nid = \"5a5a000000000000-0000000000000013\"\nname = \"Book\"\nparent = \"5a5a000000000000-0000000000000012\"\norder = \"a0\"\n\n[[object]]\nid = \"5a5a000000000000-0000000000000014\"\nname = \"Vase\"\nparent = \"5a5a000000000000-0000000000000012\"\norder = \"a2\"\n"
    )
}

#[test]
fn override_parent_under_a_deferred_or_removed_object_follows_it() -> Outcome {
    let book = furniture_chain(0x13);
    // The book's shelf deferred: the lamp waits with the shelf, its override too.
    let mut open = Open::new()?;
    open.open(&furniture_with_shelf_items().replace(
        "name = \"Shelf\"\norder = \"a1\"\n",
        "name = \"Shelf\"\norder = \"a1\"\nload = \"deferred\"\n",
    ))?;
    open.open(&furnished(&moved(0x11, &book)))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert!(resolution.find(in_room(0x11)).is_none());
    assert!(resolution.held().contains(&in_room(0x11)));
    assert_eq!(
        parent_states(&resolution),
        vec![(in_room(0x11), OverrideState::Deferred)]
    );
    // The book's shelf removed: the move fails, the lamp stays on the table.
    let removal =
        "\n[[object.override]]\ntarget = \"5a5a000000000000-0000000000000012\"\nremove = true\n";
    let mut open = Open::new()?;
    open.open(&furniture_with_shelf_items())?;
    open.open(&furnished(&format!("{removal}{}", moved(0x11, &book))))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert_eq!(
        parent_states(&resolution),
        vec![(
            in_room(0x11),
            OverrideState::Orphaned(OrphanReason::ParentRemoved)
        )]
    );
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x10)));
    Ok(())
}

#[test]
fn override_parent_takes_its_place_by_its_key() -> Outcome {
    // The lamp, of key `a1`, goes between the book (`a0`) and the vase (`a2`).
    let mut open = Open::new()?;
    open.open(&furniture_with_shelf_items().replace(
        "name = \"Lamp\"\nparent = \"5a5a000000000000-0000000000000010\"\norder = \"a0\"",
        "name = \"Lamp\"\nparent = \"5a5a000000000000-0000000000000010\"\norder = \"a1\"",
    ))?;
    open.open(&furnished(&moved(0x11, &furniture_chain(0x12))))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    let shelf = Some(in_room(0x12));
    let on_shelf: Vec<StableId> = resolution
        .objects()
        .filter(|object| object.parent() == shelf)
        .map(|object| object.id())
        .collect();
    assert_eq!(on_shelf, vec![in_room(0x13), in_room(0x11), in_room(0x14)]);
    assert!(parents_first(&resolution));
    Ok(())
}

#[test]
fn override_parent_waiting_for_a_move_that_fails_is_applied() -> Outcome {
    // The shelf under the lamp, which waits for its table; the table's own new parent is
    // missing: only the table's move fails, in either order of the file.
    let shelf = moved(0x12, &furniture_chain(0x11));
    let table = moved(0x10, &furniture_chain(0x99));
    for overrides in [format!("{shelf}{table}"), format!("{table}{shelf}")] {
        let (_, resolution) = furnished_room(&overrides)?;
        assert_eq!(
            parent_states(&resolution),
            sorted(vec![
                (
                    in_room(0x10),
                    OverrideState::Orphaned(OrphanReason::ParentMissing)
                ),
                (in_room(0x12), OverrideState::Applied),
            ])
        );
        assert_eq!(parent_in(&resolution, in_room(0x12))?, Some(in_room(0x11)));
        assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x10)));
        assert!(parents_first(&resolution));
    }
    Ok(())
}

#[test]
fn override_parent_under_its_own_child_moved_away_is_no_cycle() -> Outcome {
    // The table under its lamp, the lamp under the shelf: the final hierarchy holds no cycle.
    let table = moved(0x10, &furniture_chain(0x11));
    let lamp = moved(0x11, &furniture_chain(0x12));
    for overrides in [format!("{table}{lamp}"), format!("{lamp}{table}")] {
        let (_, resolution) = furnished_room(&overrides)?;
        assert_eq!(
            parent_states(&resolution),
            sorted(vec![
                (in_room(0x10), OverrideState::Applied),
                (in_room(0x11), OverrideState::Applied),
            ])
        );
        assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x12)));
        assert_eq!(parent_in(&resolution, in_room(0x10))?, Some(in_room(0x11)));
        assert_eq!(
            resolution
                .objects()
                .filter(|object| object.id() == in_room(0x11))
                .count(),
            1
        );
        assert!(parents_first(&resolution));
    }
    Ok(())
}

#[test]
fn override_parent_cycle_refused_and_kept_unapplied() -> Outcome {
    // The table under its own lamp.
    let (_, resolution) = furnished_room(&moved(0x10, &furniture_chain(0x11)))?;
    assert_eq!(
        parent_states(&resolution),
        vec![(in_room(0x10), OverrideState::Cycle)]
    );
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x10)));
    assert!(parents_first(&resolution));
    let said = resolution
        .remarks()
        .of(codes::OVERRIDES_NOT_APPLIED)
        .count();
    assert_eq!(said, 1, "said once for the instance");
    Ok(())
}

#[test]
fn override_parent_cycle_order_is_deterministic() -> Outcome {
    // The table under the shelf, the shelf under the table: one of the two closes the cycle.
    let one = moved(0x10, &furniture_chain(0x12));
    let other = moved(0x12, &furniture_chain(0x10));
    let (_, first) = furnished_room(&format!("{one}{other}"))?;
    let (_, second) = furnished_room(&format!("{other}{one}"))?;
    let states = parent_states(&first);
    assert_eq!(
        states,
        parent_states(&second),
        "never the order of the file"
    );
    assert_eq!(
        states
            .iter()
            .filter(|(_, state)| *state == OverrideState::Cycle)
            .count(),
        1
    );
    assert_eq!(
        states
            .iter()
            .filter(|(_, state)| *state == OverrideState::Applied)
            .count(),
        1
    );
    // The last in the order of application fails: the target of greater identity.
    let last = in_room(0x10).max(in_room(0x12));
    assert!(states.contains(&(last, OverrideState::Cycle)));
    assert!(parents_first(&first) && parents_first(&second));
    // The objects themselves in the other order (the table after the shelf): the same answer.
    let mut open = Open::new()?;
    open.open(&FURNITURE.replace(
        "name = \"Table\"\norder = \"a0\"",
        "name = \"Table\"\norder = \"a2\"",
    ))?;
    open.open(&furnished(&format!("{one}{other}")))?;
    let third = open.resolve(FURNISHED_KEY)?;
    assert_eq!(parent_states(&third), states);
    assert!(parents_first(&third));
    Ok(())
}

#[test]
fn override_parent_outside_refused_and_kept_orphaned() -> Outcome {
    // Under the instance itself, by its own identity: not an object of the composition.
    let (_, resolution) = furnished_room(&moved(0x11, "5b5b000000000000-0000000000000010"))?;
    assert_eq!(
        parent_states(&resolution),
        vec![(
            in_room(0x11),
            OverrideState::Orphaned(OrphanReason::ParentOutside)
        )]
    );
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x10)));
    Ok(())
}

#[test]
fn override_parent_to_host_added_object_refused() -> Outcome {
    // The note the room added under the instance has no chain of origin.
    let (_, resolution) = furnished_room(&moved(0x11, "5b5b000000000000-0000000000000020"))?;
    assert_eq!(
        parent_states(&resolution),
        vec![(
            in_room(0x11),
            OverrideState::Orphaned(OrphanReason::ParentOutside)
        )]
    );
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x10)));
    Ok(())
}

/// A second source: a rack with a hook on it.
const RACK: &str = r#"format = "t3dd.scene.v1"
id = "5c5c000000000000-0000000000000001"

[[object]]
id = "5c5c000000000000-0000000000000030"
name = "Rack"
order = "a0"

[[object]]
id = "5c5c000000000000-0000000000000031"
name = "Hook"
parent = "5c5c000000000000-0000000000000030"
order = "a0"
"#;

/// An instance of the rack, to write after the room.
const RACK_IN_ROOM: &str = "\n[[object]]\nid = \"5b5b000000000000-0000000000000040\"\nname = \"Rack\"\norder = \"a1\"\ninstance_of = { document = \"5c5c000000000000-0000000000000001\" }\n";

/// The furniture, the rack, and a room with an instance of each, `overrides` under the
/// furniture's, resolved.
fn furnished_room_with_rack(overrides: &str) -> Outcome<(Open, Resolution)> {
    let mut open = Open::new()?;
    open.open(FURNITURE)?;
    open.open(RACK)?;
    open.open(&format!("{}{RACK_IN_ROOM}", furnished(overrides)))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    Ok((open, resolution))
}

#[test]
fn override_parent_in_another_instance_is_outside() -> Outcome {
    let hook = derived_id(
        &[id(0x5b5b_0000_0000_0000, 0x40)],
        id(0x5c5c_0000_0000_0000, 0x31),
    );
    // The hook of the rack, its chain written from the rack, then from the room through the
    // rack: an object of another instance, never a missing one.
    for parent in [
        "5c5c000000000000-0000000000000031",
        "5b5b000000000000-0000000000000040/5c5c000000000000-0000000000000031",
    ] {
        let (_, resolution) = furnished_room_with_rack(&moved(0x11, parent))?;
        assert!(resolution.find(hook).is_some(), "the hook is resolved");
        assert_eq!(
            parent_states(&resolution),
            vec![(
                in_room(0x11),
                OverrideState::Orphaned(OrphanReason::ParentOutside)
            )],
            "{parent}"
        );
        assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x10)));
    }
    // A chain that names nothing anywhere is a missing parent.
    let (_, resolution) =
        furnished_room_with_rack(&moved(0x11, "5c5c000000000000-0000000000000099"))?;
    assert_eq!(
        parent_states(&resolution),
        vec![(
            in_room(0x11),
            OverrideState::Orphaned(OrphanReason::ParentMissing)
        )]
    );
    Ok(())
}

#[test]
fn override_parent_removed_by_stronger_is_orphaned() -> Outcome {
    let removal =
        "\n[[object.override]]\ntarget = \"5a5a000000000000-0000000000000012\"\nremove = true\n";
    let (_, resolution) =
        furnished_room(&format!("{removal}{}", moved(0x11, &furniture_chain(0x12))))?;
    assert_eq!(
        parent_states(&resolution),
        vec![(
            in_room(0x11),
            OverrideState::Orphaned(OrphanReason::ParentRemoved)
        )]
    );
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x10)));
    assert!(resolution.find(in_room(0x12)).is_none());
    Ok(())
}

#[test]
fn override_parent_round_trips() -> Outcome {
    let text = furnished(&moved(0x11, &furniture_chain(0x12)));
    let mut open = Open::new()?;
    let key = open.open(&text)?;
    assert_eq!(written(open.document(key).ok_or("the room")?)?, text);
    Ok(())
}

#[test]
fn override_parent_detach_applies() -> Outcome {
    let (open, resolution) = furnished_room(&moved(0x11, &furniture_chain(0x12)))?;
    let room = open.document(FURNISHED_KEY).ok_or("the room")?;
    let mut ids = IdSource::new(SessionSeed(0x0123_4567), 1)?;
    let mut plan = DetachPlan::new();
    plan_in(
        &mut plan,
        (&open, &resolution, room),
        id(0x5b5b_0000_0000_0000, 0x10),
        &mut ids,
    )?;
    let lamp = plan.new_id(in_room(0x11)).ok_or("the lamp copied")?;
    let shelf = plan.new_id(in_room(0x12)).ok_or("the shelf copied")?;
    let entry = plan
        .entries()
        .iter()
        .find(|entry| entry.id == lamp)
        .ok_or("the copy of the lamp")?;
    assert_eq!(
        entry.parent,
        Some(shelf),
        "the copy is under the copy of its new parent"
    );
    assert!(plan.dropped_overrides().is_empty());
    Ok(())
}

#[test]
fn override_parent_detach_drops_unapplied() -> Outcome {
    let (open, resolution) = furnished_room(&moved(0x10, &furniture_chain(0x11)))?;
    let room = open.document(FURNISHED_KEY).ok_or("the room")?;
    let mut ids = IdSource::new(SessionSeed(0x0123_4567), 1)?;
    let mut plan = DetachPlan::new();
    plan_in(
        &mut plan,
        (&open, &resolution, room),
        id(0x5b5b_0000_0000_0000, 0x10),
        &mut ids,
    )?;
    // The copy shows the lamp under the table, as the source; the override in `Cycle` goes,
    // said.
    let table = plan.new_id(in_room(0x10)).ok_or("the table copied")?;
    let lamp = plan.new_id(in_room(0x11)).ok_or("the lamp copied")?;
    let entry = plan
        .entries()
        .iter()
        .find(|entry| entry.id == lamp)
        .ok_or("the copy of the lamp")?;
    assert_eq!(entry.parent, Some(table));
    assert_eq!(plan.dropped_overrides().len(), 1);
    Ok(())
}

#[test]
fn override_parent_nested_instance() -> Outcome {
    // A socket of the furniture is an instance of a lamp holder: the room moves the bulb of
    // that nested instance under the shelf of the outer composition, then, the other way, the
    // shelf under the bulb.
    let holder = "format = \"t3dd.scene.v1\"\nid = \"5c5c000000000000-0000000000000001\"\n\n[[object]]\nid = \"5c5c000000000000-0000000000000010\"\nname = \"Bulb\"\norder = \"a0\"\n";
    let furniture = format!(
        "{FURNITURE}\n[[object]]\nid = \"5a5a000000000000-0000000000000013\"\nname = \"Socket\"\nparent = \"5a5a000000000000-0000000000000010\"\norder = \"a1\"\ninstance_of = {{ document = \"5c5c000000000000-0000000000000001\" }}\n"
    );
    let bulb_chain = "5a5a000000000000-0000000000000013/5c5c000000000000-0000000000000010";
    let bulb = derived_id(
        &[
            id(0x5b5b_0000_0000_0000, 0x10),
            id(0x5a5a_0000_0000_0000, 0x13),
        ],
        id(0x5c5c_0000_0000_0000, 0x10),
    );
    let resolve = |overrides: &str| -> Outcome<Resolution> {
        let mut open = Open::new()?;
        open.open(holder)?;
        open.open(&furniture)?;
        open.open(&furnished(overrides))?;
        Ok(open.resolve(FURNISHED_KEY)?)
    };
    let resolution = resolve(&format!(
        "\n[[object.override]]\ntarget = \"{bulb_chain}\"\nparent = \"{}\"\n",
        furniture_chain(0x12)
    ))?;
    assert_eq!(parent_in(&resolution, bulb)?, Some(in_room(0x12)));
    assert_eq!(
        parent_states(&resolution),
        vec![(bulb, OverrideState::Applied)]
    );
    // The socket stays where it was, empty now.
    assert_eq!(parent_in(&resolution, in_room(0x13))?, Some(in_room(0x10)));
    assert!(parents_first(&resolution));
    let resolution = resolve(&format!(
        "\n[[object.override]]\ntarget = \"{}\"\nparent = \"{bulb_chain}\"\n",
        furniture_chain(0x12)
    ))?;
    assert_eq!(parent_in(&resolution, in_room(0x12))?, Some(bulb));
    assert!(parents_first(&resolution));
    Ok(())
}

/// The furniture with `load = "deferred"` on the object named `name`.
fn furniture_deferring(text: &str, name: &str) -> String {
    let from = format!("name = \"{name}\"\n");
    text.replacen(&from, &format!("{from}load = \"deferred\"\n"), 1)
}

#[test]
fn override_parent_walked_out_of_its_subtree_keeps_its_place_when_it_cannot_move() -> Outcome {
    // The table under its lamp, the lamp under the shelf; the lamp is deferred: it cannot be
    // walked out of the table, it waits there, under the table, and the table is kept.
    let table = moved(0x10, &furniture_chain(0x11));
    let lamp = moved(0x11, &furniture_chain(0x12));
    let mut open = Open::new()?;
    open.open(&furniture_deferring(FURNITURE, "Lamp"))?;
    open.open(&furnished(&format!("{table}{lamp}")))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert!(
        resolution.find(in_room(0x10)).is_some(),
        "the table is resolved"
    );
    assert_eq!(
        resolution
            .deferred()
            .iter()
            .filter(|&&id| id == in_room(0x11))
            .count(),
        1
    );
    assert!(resolution.find(in_room(0x11)).is_none());
    assert!(parents_first(&resolution));
    Ok(())
}

/// The parts: a screw, a root.
const PARTS: &str = r#"format = "t3dd.scene.v1"
id = "5c5c000000000000-0000000000000001"

[[object]]
id = "5c5c000000000000-0000000000000010"
name = "Screw"
order = "a0"
"#;

#[test]
fn override_parent_under_an_instance_keeps_its_place_among_its_own_children() -> Outcome {
    // The box, an instance of the parts, has a lid of its own; the lamp moves under the box:
    // it goes among the box's own children (before the lid), never among the roots of its
    // composition (the screw).
    let furniture = format!(
        "{FURNITURE}\n[[object]]\nid = \"5a5a000000000000-0000000000000013\"\nname = \"Box\"\norder = \"a2\"\ninstance_of = {{ document = \"5c5c000000000000-0000000000000001\" }}\n\n[[object]]\nid = \"5a5a000000000000-0000000000000014\"\nname = \"Lid\"\nparent = \"5a5a000000000000-0000000000000013\"\norder = \"a5\"\n"
    );
    let mut open = Open::new()?;
    open.open(PARTS)?;
    open.open(&furniture)?;
    open.open(&furnished(&moved(0x11, &furniture_chain(0x13))))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    let screw = derived_id(
        &[
            id(0x5b5b_0000_0000_0000, 0x10),
            id(0x5a5a_0000_0000_0000, 0x13),
        ],
        id(0x5c5c_0000_0000_0000, 0x10),
    );
    let in_box = Some(in_room(0x13));
    let children: Vec<StableId> = resolution
        .objects()
        .filter(|object| object.parent() == in_box)
        .map(|object| object.id())
        .collect();
    assert_eq!(children, vec![screw, in_room(0x11), in_room(0x14)]);
    assert!(parents_first(&resolution));
    Ok(())
}

#[test]
fn override_parent_into_a_cycle_of_objects_not_met_does_not_fail_the_mover() -> Outcome {
    // The table is deferred, with its lamp and a bulb that move under each other; the shelf
    // moves under the lamp: it waits with the table, deferred, the cycle broken by itself.
    let bulb = "\n[[object]]\nid = \"5a5a000000000000-0000000000000015\"\nname = \"Bulb\"\nparent = \"5a5a000000000000-0000000000000010\"\norder = \"a1\"\n";
    let mut open = Open::new()?;
    open.open(&furniture_deferring(&format!("{FURNITURE}{bulb}"), "Table"))?;
    let shelf = moved(0x12, &furniture_chain(0x11));
    let lamp = moved(0x11, &furniture_chain(0x15));
    let bulb_moved = moved(0x15, &furniture_chain(0x11));
    open.open(&furnished(&format!("{shelf}{lamp}{bulb_moved}")))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    let shelf_state = parent_states(&resolution)
        .into_iter()
        .find(|(target, _)| *target == in_room(0x12))
        .map(|(_, state)| state);
    assert_eq!(shelf_state, Some(OverrideState::Deferred));
    assert!(resolution.find(in_room(0x12)).is_none());
    assert!(resolution.held().contains(&in_room(0x12)));
    Ok(())
}

#[test]
fn override_parent_to_an_object_of_an_inclusion_is_found() -> Outcome {
    // The furniture includes the extras, whose hook is deferred: the lamp moved under the hook
    // waits with it.
    let extras = "format = \"t3dd.scene.v1\"\nid = \"5d5d000000000000-0000000000000001\"\n\n[[object]]\nid = \"5d5d000000000000-0000000000000010\"\nname = \"Hook\"\norder = \"a0\"\nload = \"deferred\"\n";
    let furniture = FURNITURE.replacen(
        "id = \"5a5a000000000000-0000000000000001\"\n",
        "id = \"5a5a000000000000-0000000000000001\"\n\n[[include]]\ndocument = \"5d5d000000000000-0000000000000001\"\n",
        1,
    );
    let mut open = Open::new()?;
    open.open(extras)?;
    open.open(&furniture)?;
    open.open(&furnished(&moved(
        0x11,
        "5d5d000000000000-0000000000000010",
    )))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert_eq!(
        parent_states(&resolution),
        vec![(in_room(0x11), OverrideState::Deferred)]
    );
    assert!(resolution.find(in_room(0x11)).is_none());
    Ok(())
}

/// The furniture with a bowl and a lamp on the table (`lamp` written in the lamp's block:
/// `load = "deferred"` or nothing), a shelf, and a chair.
fn furniture_with_a_bowl(lamp: &str) -> String {
    format!(
        r#"format = "t3dd.scene.v1"
id = "5a5a000000000000-0000000000000001"

[[object]]
id = "5a5a000000000000-0000000000000010"
name = "Table"
order = "a0"

[[object]]
id = "5a5a000000000000-0000000000000013"
name = "Bowl"
parent = "5a5a000000000000-0000000000000010"
order = "a0"

[[object]]
id = "5a5a000000000000-0000000000000011"
name = "Lamp"
parent = "5a5a000000000000-0000000000000010"
order = "a1"
{lamp}
[[object]]
id = "5a5a000000000000-0000000000000012"
name = "Shelf"
order = "a2"

[[object]]
id = "5a5a000000000000-0000000000000014"
name = "Chair"
order = "a3"
"#
    )
}

/// The state of the `parent` override of the furniture object of origin `rank`.
fn move_state(resolution: &Resolution, rank: u64) -> Option<OverrideState> {
    parent_states(resolution)
        .into_iter()
        .find(|(target, _)| *target == in_room(rank))
        .map(|(_, state)| state)
}

#[test]
fn override_parent_under_an_object_that_waits_deferred_does_not_fail_a_sound_move() -> Outcome {
    // The table moves under its lamp, deferred: the lamp stays on the table, a cycle, though
    // the lamp moves under the shelf. The chair, moved later under the bowl of the table, is
    // sound: the table's move fails, never the chair's.
    let overrides = format!(
        "{}{}{}",
        moved(0x10, &furniture_chain(0x11)),
        moved(0x11, &furniture_chain(0x12)),
        moved(0x14, &furniture_chain(0x13)),
    );
    let mut open = Open::new()?;
    open.open(&furniture_with_a_bowl("load = \"deferred\"\n"))?;
    open.open(&furnished(&overrides))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert_eq!(move_state(&resolution, 0x14), Some(OverrideState::Applied));
    assert_eq!(parent_in(&resolution, in_room(0x14))?, Some(in_room(0x13)));
    assert_eq!(move_state(&resolution, 0x10), Some(OverrideState::Cycle));
    assert!(resolution.deferred().contains(&in_room(0x11)));
    assert!(parents_first(&resolution));
    Ok(())
}

#[test]
fn override_parent_under_an_object_removed_later_fails_alone() -> Outcome {
    // The table moves under its lamp, removed, which moves under the shelf; the chair, moved
    // later under the bowl of the table: the table's move fails, the chair goes under the bowl.
    let overrides = format!(
        "{}{}{}\n[[object.override]]\ntarget = \"5a5a000000000000-0000000000000011\"\nremove = true\n",
        moved(0x10, &furniture_chain(0x11)),
        moved(0x11, &furniture_chain(0x12)),
        moved(0x14, &furniture_chain(0x13)),
    );
    let mut open = Open::new()?;
    open.open(&furniture_with_a_bowl(""))?;
    open.open(&furnished(&overrides))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert_eq!(move_state(&resolution, 0x14), Some(OverrideState::Applied));
    assert_eq!(parent_in(&resolution, in_room(0x14))?, Some(in_room(0x13)));
    assert_ne!(move_state(&resolution, 0x10), Some(OverrideState::Applied));
    assert!(resolution.find(in_room(0x10)).is_some(), "the table stays");
    assert!(
        resolution.find(in_room(0x11)).is_none(),
        "the lamp is removed"
    );
    assert!(parents_first(&resolution));
    Ok(())
}

#[test]
fn override_parent_through_an_object_walked_out_later_does_not_fail_it() -> Outcome {
    // The table moves under its lamp, the lamp under the shelf, the chair under the bowl of
    // the table, all in one settling: the lamp, queued to be walked out by the table's move,
    // is not taken for refused by the chair's; every move applies.
    let overrides = format!(
        "{}{}{}",
        moved(0x10, &furniture_chain(0x11)),
        moved(0x11, &furniture_chain(0x12)),
        moved(0x14, &furniture_chain(0x13)),
    );
    let mut open = Open::new()?;
    open.open(&furniture_with_a_bowl(""))?;
    open.open(&furnished(&overrides))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    for rank in [0x10, 0x11, 0x14] {
        assert_eq!(
            move_state(&resolution, rank),
            Some(OverrideState::Applied),
            "{rank:x}"
        );
    }
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x12)));
    assert_eq!(parent_in(&resolution, in_room(0x10))?, Some(in_room(0x11)));
    assert_eq!(parent_in(&resolution, in_room(0x14))?, Some(in_room(0x13)));
    assert!(parents_first(&resolution));
    Ok(())
}

/// A table holding a lamp, its shade (deferred) and the bulb under the shade, and a shelf.
const LAMP_WITH_A_SHADE: &str = r#"format = "t3dd.scene.v1"
id = "5a5a000000000000-0000000000000001"

[[object]]
id = "5a5a000000000000-0000000000000010"
name = "Table"
order = "a0"

[[object]]
id = "5a5a000000000000-0000000000000011"
name = "Lamp"
parent = "5a5a000000000000-0000000000000010"
order = "a0"

[[object]]
id = "5a5a000000000000-0000000000000015"
name = "Shade"
parent = "5a5a000000000000-0000000000000011"
order = "a0"
load = "deferred"

[[object]]
id = "5a5a000000000000-0000000000000016"
name = "Bulb"
parent = "5a5a000000000000-0000000000000015"
order = "a0"

[[object]]
id = "5a5a000000000000-0000000000000012"
name = "Shelf"
order = "a1"
"#;

#[test]
fn override_parent_waits_with_a_deferred_object_only_when_it_is_the_highest() -> Outcome {
    // The table moves under the bulb, under the deferred shade of its lamp; the lamp moves
    // under the shelf. The lamp, above the shade, is walked out first; the table then waits
    // with the shade, which the resolution holds.
    let overrides = format!(
        "{}{}",
        moved(0x10, &furniture_chain(0x16)),
        moved(0x11, &furniture_chain(0x12)),
    );
    let mut open = Open::new()?;
    open.open(LAMP_WITH_A_SHADE)?;
    open.open(&furnished(&overrides))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert_eq!(move_state(&resolution, 0x11), Some(OverrideState::Applied));
    assert_eq!(parent_in(&resolution, in_room(0x11))?, Some(in_room(0x12)));
    assert!(resolution.deferred().contains(&in_room(0x15)));
    assert_eq!(move_state(&resolution, 0x10), Some(OverrideState::Deferred));
    assert!(resolution.held().contains(&in_room(0x10)));
    assert!(parents_first(&resolution));
    Ok(())
}

#[test]
fn override_parent_keeps_waiting_with_a_deferred_object_under_one_never_walked_out() -> Outcome {
    // The lamp and its deferred shade lie in a deferred cupboard; the table moves under the
    // bulb of the shade, the lamp under the shelf. The lamp, inside the cupboard, is never
    // walked out: the table waits with the shade, its move never unreachable.
    let cupboard = LAMP_WITH_A_SHADE
        .replacen(
            "name = \"Lamp\"\nparent = \"5a5a000000000000-0000000000000010\"",
            "name = \"Lamp\"\nparent = \"5a5a000000000000-0000000000000017\"",
            1,
        )
        .replacen(
            "[[object]]\nid = \"5a5a000000000000-0000000000000012\"",
            "[[object]]\nid = \"5a5a000000000000-0000000000000017\"\nname = \"Cupboard\"\norder = \"a2\"\nload = \"deferred\"\n\n[[object]]\nid = \"5a5a000000000000-0000000000000012\"",
            1,
        );
    let overrides = format!(
        "{}{}",
        moved(0x10, &furniture_chain(0x16)),
        moved(0x11, &furniture_chain(0x12)),
    );
    let mut open = Open::new()?;
    open.open(&cupboard)?;
    open.open(&furnished(&overrides))?;
    let resolution = open.resolve(FURNISHED_KEY)?;
    assert!(resolution.deferred().contains(&in_room(0x17)));
    assert_eq!(move_state(&resolution, 0x10), Some(OverrideState::Deferred));
    assert!(resolution.held().contains(&in_room(0x10)));
    assert!(parents_first(&resolution));
    Ok(())
}

//! The fingerprints of the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.16, §3.17.1): a walk in reading,
//! hashed by the content hash of the engine (`ContentHash`, BLAKE3), that reads nothing of the
//! machine — no key of type, no size of chunk, no address.
//!
//! - **`layout`**: every entity in the order of its index, its generation, its archetype by
//!   the sorted stable names of its types, the rank of its row, its components sorted by
//!   stable name, each value by the reflection (floats by their bits). The same script gives
//!   the same world with two sizes of chunk and at any count of participants.
//!   The types of an entity are walked by its archetype, merged with the short list of the
//!   keyed types and of the links: never every type of the world.
//! - **`content`**: the entities that carry a `StableIdentity`, sorted by it; their components
//!   of role `authored`, sorted by stable name; each reference to an entity replaced by the
//!   identity of its target (a destroyed target and a target without identity each by a tag
//!   of their own). The targets of a link that keeps no order are written sorted, a set: the
//!   same links made in two orders give the same fingerprint. Two builds of the same game,
//!   two machines, give the same fingerprint for the same content.
//! - **by component**: for each type, its rows in the order of the identity of their entity
//!   (the index, or the stable identity), each NaN brought to one pattern and `-0.0` kept: two
//!   machines that hold the same state give the same fingerprints, even when their worlds
//!   do not have the same modules.

use core::mem;

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_reflect::{
    CELL_COORDS_TEXT_BYTES, CellCoords, FieldDesc, TypeDesc, ValueVisitor, VariantDesc,
};

use crate::entity::EntityHandle;
use crate::entity::table::Location;
use crate::entity::world::{World, WorldCells, has_type, identity_at};
use crate::registry::ComponentKey;
use crate::registry::archetype::Archetype;
use crate::registry::decl::{Role, Storage};
use crate::registry::error::{BorrowNow, EcsError};
use crate::resource::ResourceScope;

/// What a fingerprint of the whole world covers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FingerprintForm {
    /// Every entity by index, with its place: replays and invariance.
    Layout,
    /// The entities with a stable identity and their `authored` components: saving,
    /// reloading, comparing builds and machines.
    Content,
}

/// The order of the entities in a fingerprint by component.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IdentityKeys {
    /// By index, references by handle.
    Layout,
    /// By stable identity (the entities without one are left out), references by the
    /// identity of their target.
    Identity,
}

/// What `fingerprint_components` wrote.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FingerprintsWritten {
    /// The fingerprints written, at the start of the place given.
    pub written: usize,
    /// The types the filter covers in this world: more than `written` when the place given
    /// was too short.
    pub total: usize,
}

/// The types a fingerprint by component covers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ComponentFilter<'a> {
    /// Every type of the world.
    All,
    /// The types of these stable names, those the world has.
    Named(&'a [&'a str]),
}

impl ComponentFilter<'_> {
    /// Whether the type named `name` is covered.
    fn covers(&self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Named(names) => names.contains(&name),
        }
    }
}

/// Fixed (format): the pattern every NaN is brought to, the quiet NaN of `f64` without
/// payload: a fingerprint is the same whatever NaN a value holds (DEC-136).
const CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;

/// Fixed (format): the tags of what the walk writes, so that two different walks never write
/// the same bytes: changing a number changes every fingerprint, as a format would; the
/// numbers are distinct by the enumeration, and a test pins them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Tag {
    /// The start of a composite value.
    Begin = 1,
    /// The variant of an enumeration.
    Variant = 2,
    /// A field of a composite value.
    Field = 3,
    /// The end of a composite value.
    End = 4,
    /// The start of a list.
    List = 5,
    /// The end of a list.
    ListEnd = 6,
    /// An optional value, absent.
    None = 7,
    /// A boolean.
    Bool = 8,
    /// A signed integer, then its bits.
    Signed = 9,
    /// An unsigned integer, then its bits.
    Unsigned = 10,
    /// A float, then its bits.
    Float = 11,
    /// A text.
    Text = 12,
    /// An interned name.
    Name = 13,
    /// A stable identity.
    StableId = 14,
    /// A reference to an entity, by its handle.
    Entity = 15,
    /// A reference to nothing.
    EntityDangling = 16,
    /// A reference to an entity without a stable identity.
    EntityWithoutIdentity = 17,
    /// A position in the world.
    WorldPosition = 18,
    /// The identity of an asset.
    Asset = 19,
    /// A rate.
    Rate = 20,
    /// A time code.
    Timecode = 21,
    /// The key of a cell.
    CellKey = 22,
    /// A text that is a key.
    TextKey = 23,
    /// The record of one entity.
    EntityRecord = 24,
    /// A component, by its stable name.
    Component = 25,
    /// The switch of a row.
    Switch = 26,
    /// A link between two entities.
    Link = 27,
    /// A reference to an entity destroyed.
    EntityDestroyed = 28,
    /// The links of one type of link.
    LinkSet = 29,
}

/// The bits of a float, every NaN brought to one pattern, `-0.0` kept.
fn float_bits(value: f64) -> u64 {
    if value.is_nan() {
        CANONICAL_NAN_BITS
    } else {
        value.to_bits()
    }
}

/// How references to entities are written.
#[derive(Clone, Copy)]
enum References<'w> {
    /// By index and generation.
    ByHandle,
    /// By the stable identity of their target, read in the world.
    ByIdentity(&'w WorldCells),
}

/// Where a fingerprint works: the order of the identities, the targets of a link sorted, the
/// hashers of a fingerprint by component and the slot of each type.
struct FingerprintRoom<'r> {
    order: &'r mut Vec<(StableId, EntityHandle)>,
    links: &'r mut Vec<(u128, ContentHash)>,
    hashers: &'r mut Vec<(&'static str, ContentHasher)>,
    slots: &'r mut Vec<u32>,
}

/// The visitor that writes a value into a hasher.
struct HashVisitor<'h, 'w> {
    hasher: &'h mut ContentHasher,
    references: References<'w>,
}

impl HashVisitor<'_, '_> {
    fn byte(&mut self, value: u8) {
        self.hasher.update(&[value]);
    }

    fn tag(&mut self, tag: Tag) {
        self.byte(tag as u8);
    }

    fn word(&mut self, value: u64) {
        self.hasher.update(&value.to_le_bytes());
    }

    fn bytes(&mut self, value: &[u8]) {
        self.word(u64::try_from(value.len()).unwrap_or(u64::MAX));
        self.hasher.update(value);
    }

    fn stable(&mut self, value: StableId) {
        self.hasher.update(&value.to_bits().to_le_bytes());
    }

    /// Writes what a reference names, for a fingerprint of identity.
    fn named(&mut self, target: &Target) {
        match *target {
            Target::Identity(id) => {
                self.tag(Tag::StableId);
                self.stable(id);
            }
            Target::WithoutIdentity => self.tag(Tag::EntityWithoutIdentity),
            Target::Destroyed => self.tag(Tag::EntityDestroyed),
            Target::Dangling => self.tag(Tag::EntityDangling),
        }
    }
}

impl ValueVisitor for HashVisitor<'_, '_> {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {
        self.tag(Tag::Begin);
    }

    fn variant(&mut self, _variant: &'static VariantDesc, rank: usize) {
        self.tag(Tag::Variant);
        self.word(u64::try_from(rank).unwrap_or(u64::MAX));
    }

    fn field(&mut self, _field: &'static FieldDesc, rank: usize) {
        self.tag(Tag::Field);
        self.word(u64::try_from(rank).unwrap_or(u64::MAX));
    }

    fn end_composite(&mut self) {
        self.tag(Tag::End);
    }

    fn begin_list(&mut self, count: usize) {
        self.tag(Tag::List);
        self.word(u64::try_from(count).unwrap_or(u64::MAX));
    }

    fn end_list(&mut self) {
        self.tag(Tag::ListEnd);
    }

    fn none(&mut self) {
        self.tag(Tag::None);
    }

    fn bool(&mut self, value: bool) {
        self.tag(Tag::Bool);
        self.byte(u8::from(value));
    }

    fn signed(&mut self, value: i64, bits: u8) {
        self.tag(Tag::Signed);
        self.byte(bits);
        self.hasher.update(&value.to_le_bytes());
    }

    fn unsigned(&mut self, value: u64, bits: u8) {
        self.tag(Tag::Unsigned);
        self.byte(bits);
        self.word(value);
    }

    fn float(&mut self, value: f64, bits: u8) {
        self.tag(Tag::Float);
        self.byte(bits);
        self.word(float_bits(value));
    }

    fn text(&mut self, value: &str) {
        self.tag(Tag::Text);
        self.bytes(value.as_bytes());
    }

    fn name(&mut self, value: &str) {
        self.tag(Tag::Name);
        self.bytes(value.as_bytes());
    }

    fn stable_id(&mut self, value: StableId) {
        self.tag(Tag::StableId);
        self.stable(value);
    }

    fn entity(&mut self, value: RawHandle) {
        let handle = EntityHandle::from_raw(value);
        if handle == EntityHandle::DANGLING {
            self.tag(Tag::EntityDangling);
            return;
        }
        match self.references {
            References::ByHandle => {
                self.tag(Tag::Entity);
                self.word(value.to_word());
            }
            References::ByIdentity(cells) => self.named(&identity_of(cells, handle)),
        }
    }

    fn world_position(&mut self, value: [f64; t3dd_math::AXES]) {
        self.tag(Tag::WorldPosition);
        for coordinate in value {
            self.word(float_bits(coordinate));
        }
    }

    fn asset_ref(&mut self, value: AssetId) {
        self.tag(Tag::Asset);
        self.hasher.update(&value.to_bits().to_le_bytes());
    }

    fn rate(&mut self, value: Rate) {
        self.tag(Tag::Rate);
        let mut text = [0u8; t3dd_base::RATE_TEXT_BYTES];
        let len = value.write_text(&mut text);
        self.bytes(text.get(..len).unwrap_or(&[]));
    }

    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        self.tag(Tag::Timecode);
        self.hasher
            .update(&[value.hours, value.minutes, value.seconds]);
        self.word(u64::from(value.frames));
        match format {
            Some(format) => {
                self.rate(format.rate);
                self.bool(format.drop_frame);
            }
            None => self.none(),
        }
    }

    fn cell_key(&mut self, value: CellCoords) {
        self.tag(Tag::CellKey);
        let mut text = [0u8; CELL_COORDS_TEXT_BYTES];
        let len = value.write_text(&mut text);
        self.bytes(text.get(..len).unwrap_or(&[]));
    }

    fn text_key(&mut self, value: &str) {
        self.tag(Tag::TextKey);
        self.bytes(value.as_bytes());
    }
}

/// What a reference names, for a fingerprint of identity.
enum Target {
    /// A live entity with a stable identity.
    Identity(StableId),
    /// A live entity without one.
    WithoutIdentity,
    /// An entity no longer live.
    Destroyed,
    /// The dangling handle: the target of a link whose target was destroyed.
    Dangling,
}

/// What `entity` is for a fingerprint of identity: its stable identity, read in its column.
fn identity_of(cells: &WorldCells, entity: EntityHandle) -> Target {
    if entity == EntityHandle::DANGLING {
        return Target::Dangling;
    }
    let Some(location) = cells
        .entities()
        .ok()
        .and_then(|entities| entities.locate(entity).ok())
    else {
        return Target::Destroyed;
    };
    match identity_at(cells, location).ok().flatten() {
        Some(id) => Target::Identity(id),
        None => Target::WithoutIdentity,
    }
}

/// The key a target of a link is sorted by in a fingerprint of identity: its identity, then
/// the classes without one.
fn target_order(target: &Target) -> u128 {
    match *target {
        Target::Identity(id) => id.to_bits(),
        Target::WithoutIdentity => 0,
        Target::Destroyed | Target::Dangling => 1,
    }
}

/// Walks the value of the type `key` of `entity` into `visitor` (and, for a switch, its bit;
/// for a link, its targets and payloads): the entity has it (`has_type`). By identity, the
/// targets of a link that keeps no order are written sorted by their identity, each pair by
/// its own hash: a set.
fn walk_value(
    cells: &WorldCells,
    entity: EntityHandle,
    location: Location,
    key: ComponentKey,
    visitor: &mut HashVisitor<'_, '_>,
    sorted: &mut Vec<(u128, ContentHash)>,
) -> Result<(), EcsError> {
    let decl = cells.types.decl(key)?;
    if decl.relation.is_some() {
        let pairs = cells.pairs(key)?.shared()?;
        let references = visitor.references;
        match references {
            References::ByIdentity(_) if decl.ops().order_of.is_none() => {
                sorted.clear();
                pairs.targets_of(entity, &mut |target, payload| {
                    let mut hasher = ContentHasher::new();
                    let mut pair = HashVisitor {
                        hasher: &mut hasher,
                        references,
                    };
                    // Read once: what the target names gives both its bytes and its order.
                    let named = identity_of(cells, target);
                    pair.named(&named);
                    payload.visit(&mut pair);
                    sorted.push((target_order(&named), hasher.finish()));
                });
                sorted.sort_unstable();
                visitor.tag(Tag::LinkSet);
                visitor.word(u64::try_from(sorted.len()).unwrap_or(u64::MAX));
                for (_, hash) in sorted.iter() {
                    visitor.hasher.update(&hash.0);
                }
            }
            _ => {
                visitor.tag(Tag::Link);
                pairs.targets_of(entity, &mut |target, payload| {
                    visitor.entity(target.raw());
                    payload.visit(visitor);
                });
            }
        }
        return Ok(());
    }
    match decl.storage {
        Storage::Keyed => {
            let store = cells.keyed(key)?.shared()?;
            if let Some(value) = store.value(entity) {
                value.visit(visitor);
            }
        }
        Storage::Dense => {
            if cells.stores.has_store(key) {
                cells
                    .stores
                    .read(key, location.archetype, location.row, &mut |value| {
                        value.visit(visitor)
                    })?;
            }
            if decl.toggle {
                let on = cells.stores.switch(key, location.archetype, location.row)?;
                visitor.tag(Tag::Switch);
                visitor.byte(u8::from(on));
            }
        }
    }
    Ok(())
}

/// Fills `order` with the entities that hold a stable identity, sorted by it.
fn identity_order(
    cells: &WorldCells,
    order: &mut Vec<(StableId, EntityHandle)>,
) -> Result<(), EcsError> {
    order.clear();
    order.extend(cells.index()?.iter());
    order.sort_unstable_by_key(|(id, _)| *id);
    Ok(())
}

/// Writes, for each type `covered` keeps that the entity has, in the order of the stable
/// names, its name and its value: the types of its archetype merged with the keyed types and
/// the links (both lists sorted by name), never every type of the world.
fn walk_components(
    cells: &WorldCells,
    entity: EntityHandle,
    location: Location,
    archetype: &Archetype,
    visitor: &mut HashVisitor<'_, '_>,
    covered: &dyn Fn(ComponentKey) -> bool,
    links: &mut Vec<(u128, ContentHash)>,
) -> Result<(), EcsError> {
    for_each_type(cells, entity, archetype, &mut |key| {
        if !covered(key) {
            return Ok(());
        }
        visitor.tag(Tag::Component);
        visitor.bytes(cells.types.name_of(key).as_bytes());
        walk_value(cells, entity, location, key, visitor, links)
    })
}

/// Calls `f` with each type `entity` has, in the order of the stable names: the types of its
/// archetype merged with the keyed types and the links (both lists sorted by name), never
/// every type of the world.
fn for_each_type(
    cells: &WorldCells,
    entity: EntityHandle,
    archetype: &Archetype,
    f: &mut dyn FnMut(ComponentKey) -> Result<(), EcsError>,
) -> Result<(), EcsError> {
    let inside = archetype.by_name();
    let outside = &cells.outside_by_name;
    let (mut at_inside, mut at_outside) = (0, 0);
    loop {
        let next_inside = inside.get(at_inside).copied();
        let next_outside = outside.get(at_outside).copied();
        let (key, from_archetype) = match (next_inside, next_outside) {
            (None, None) => break,
            (Some(key), None) => (key, true),
            (None, Some(key)) => (key, false),
            (Some(inner), Some(outer)) => {
                if cells.types.name_of(inner) <= cells.types.name_of(outer) {
                    (inner, true)
                } else {
                    (outer, false)
                }
            }
        };
        if from_archetype {
            at_inside += 1;
        } else {
            at_outside += 1;
        }
        if from_archetype || has_type(cells, entity, archetype, key)? {
            f(key)?;
        }
    }
    Ok(())
}

/// Whether the fingerprints read the type of `key`: every type but one declared out of them
/// (`ComponentDecl::out_of_fingerprints`), read on its declaration.
fn fingerprinted(cells: &WorldCells, key: ComponentKey) -> bool {
    cells.types.decl(key).is_ok_and(|decl| decl.fingerprinted)
}

/// Fixed (format): a type a fingerprint reads, in the table `cover_table` writes.
const COVERED: u32 = 1;

/// Writes in `slots`, by key, whether the fingerprint reads each type of the world (`covers`
/// on its declaration): `COVERED`, or 0. Once per call; its room kept between two calls.
fn cover_table(
    cells: &WorldCells,
    slots: &mut Vec<u32>,
    covers: impl Fn(&crate::registry::decl::ComponentDecl) -> bool,
) {
    slots.clear();
    slots.extend(cells.types.keys().map(|key| {
        if cells.types.decl(key).is_ok_and(&covers) {
            COVERED
        } else {
            0
        }
    }));
}

/// Whether the table `slots` (`cover_table`) says the fingerprint reads the type of `key`.
fn covers_key(slots: &[u32], key: ComponentKey) -> bool {
    slots.get(key.index()) == Some(&COVERED)
}

/// No hasher for a type, in the table of the slots of `fingerprint_components`.
const NO_SLOT: u32 = u32::MAX;

/// What marks the row of an entity in a fingerprint by component.
#[derive(Clone, Copy)]
enum Mark {
    /// Its index.
    Index(u32),
    /// Its stable identity.
    Identity(StableId),
}

impl World {
    /// The fingerprint of the world in `form`, computed on demand by a walk in reading: nothing
    /// when nobody asks. Allocates nothing but the order of the identities, whose room is kept
    /// between two calls.
    pub fn fingerprint(&self, form: FingerprintForm) -> Result<ContentHash, EcsError> {
        self.cells.fingerprint(form)
    }

    /// The fingerprint of each type of `filter`, `(stable name, fingerprint)`, sorted by stable
    /// name, never by key (a key is local to a build): written into `out` up to its length;
    /// returns how many, and how many types the filter covers. The rows of each type are taken
    /// in the order `keys` gives.
    pub fn fingerprint_components(
        &self,
        filter: &ComponentFilter<'_>,
        keys: IdentityKeys,
        out: &mut [(&'static str, ContentHash)],
    ) -> Result<FingerprintsWritten, EcsError> {
        self.cells.fingerprint_components(filter, keys, out)
    }

    /// Adds to `out` the fingerprint of each resource of the simulation the world holds
    /// (`ResourceScope::Simulation`), sorted by stable name. Nothing allocated but the room `out`
    /// lacks.
    ///
    /// # Errors
    ///
    /// `Busy` while one is written.
    pub fn fingerprint_resources(
        &self,
        out: &mut Vec<(&'static str, ContentHash)>,
    ) -> Result<(), EcsError> {
        let first = out.len();
        let resources = self.types().resources();
        for key in resources.keys() {
            let Some(decl) = resources
                .decl(key)
                .filter(|decl| matches!(decl.scope, ResourceScope::Simulation(_)))
            else {
                continue;
            };
            let mut hasher = ContentHasher::new();
            let held = self.read_resource_reflected(key, &mut |value| {
                value.visit(&mut HashVisitor {
                    hasher: &mut hasher,
                    references: References::ByHandle,
                });
            })?;
            if held {
                out.push((decl.desc.stable_name, hasher.finish()));
            }
        }
        if let Some(added) = out.get_mut(first..) {
            added.sort_unstable_by_key(|(name, _)| *name);
        }
        Ok(())
    }
}

impl WorldCells {
    /// `World::fingerprint`, on the cells the world shares with the share of its storage: the
    /// one walk of both, which the command `world.get_fingerprint` reads at node 1 or 2 of the
    /// boundary (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 26 point 1).
    pub(crate) fn fingerprint(&self, form: FingerprintForm) -> Result<ContentHash, EcsError> {
        self.in_room(|room| self.fingerprint_in(form, room))
    }

    /// Calls `f` in the room of the fingerprints the world keeps between two calls when no
    /// other reader holds it, else in a room of this call alone: two reads of one boundary
    /// never refuse each other, and a read alone allocates no room once the world's has grown
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 26 point 1).
    fn in_room<R>(
        &self,
        f: impl FnOnce(&mut FingerprintRoom<'_>) -> Result<R, EcsError>,
    ) -> Result<R, EcsError> {
        let kept = (
            self.identity_order.try_borrow_mut(),
            self.link_order.try_borrow_mut(),
            self.component_hashers.try_borrow_mut(),
            self.hasher_slots.try_borrow_mut(),
        );
        if let (Ok(mut order), Ok(mut links), Ok(mut hashers), Ok(mut slots)) = kept {
            return f(&mut FingerprintRoom {
                order: &mut order,
                links: &mut links,
                hashers: &mut hashers,
                slots: &mut slots,
            });
        }
        // The parts of the world's room taken are given back before the work of this call.
        drop(kept);
        let (mut order, mut links, mut hashers, mut slots) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        f(&mut FingerprintRoom {
            order: &mut order,
            links: &mut links,
            hashers: &mut hashers,
            slots: &mut slots,
        })
    }

    /// `fingerprint`, in `room`.
    fn fingerprint_in(
        &self,
        form: FingerprintForm,
        room: &mut FingerprintRoom<'_>,
    ) -> Result<ContentHash, EcsError> {
        let cells: &WorldCells = self;
        let mut hasher = ContentHasher::new();
        let mut visitor = HashVisitor {
            hasher: &mut hasher,
            references: References::ByHandle,
        };
        match form {
            FingerprintForm::Layout => {
                visitor.bytes(b"layout");
                let entities = cells.entities()?;
                let archetypes = cells.archetypes()?;
                // The types the fingerprint reads, judged once per call, not per entity.
                cover_table(cells, room.slots, |decl| decl.fingerprinted);
                let slots: &[u32] = room.slots;
                let printed = |key: ComponentKey| covers_key(slots, key);
                for index in 0..entities.end() {
                    let Some((entity, location)) = entities.live_at(index) else {
                        continue;
                    };
                    visitor.tag(Tag::EntityRecord);
                    visitor.word(u64::from(index));
                    visitor.word(u64::from(entity.raw().generation().get()));
                    let archetype = archetypes.get(location.archetype)?;
                    // The types out of the fingerprints are neither counted nor named
                    // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 21 (b)).
                    let printed_types = archetype
                        .by_name()
                        .iter()
                        .filter(|key| printed(**key))
                        .count();
                    visitor.word(u64::try_from(printed_types).unwrap_or(u64::MAX));
                    for key in archetype.by_name().iter().filter(|key| printed(**key)) {
                        visitor.bytes(cells.types.name_of(*key).as_bytes());
                    }
                    visitor.word(u64::from(
                        cells.stores.rank_of(location.archetype, location.row)?,
                    ));
                    walk_components(
                        cells,
                        entity,
                        location,
                        archetype,
                        &mut visitor,
                        &printed,
                        room.links,
                    )?;
                }
            }
            FingerprintForm::Content => {
                visitor.bytes(b"content");
                visitor.references = References::ByIdentity(cells);
                identity_order(cells, room.order)?;
                cover_table(cells, room.slots, |decl| {
                    matches!(decl.role, Role::Authored) && decl.fingerprinted
                });
                let slots: &[u32] = room.slots;
                let authored = |key: ComponentKey| covers_key(slots, key);
                let entities = cells.entities()?;
                let archetypes = cells.archetypes()?;
                for &(id, entity) in room.order.iter() {
                    let location = entities.locate(entity)?;
                    let archetype = archetypes.get(location.archetype)?;
                    visitor.tag(Tag::EntityRecord);
                    visitor.stable(id);
                    walk_components(
                        cells,
                        entity,
                        location,
                        archetype,
                        &mut visitor,
                        &authored,
                        room.links,
                    )?;
                }
            }
        }
        Ok(hasher.finish())
    }

    /// `World::fingerprint_components`, on the cells the world shares with the share of its
    /// storage.
    pub(crate) fn fingerprint_components(
        &self,
        filter: &ComponentFilter<'_>,
        keys: IdentityKeys,
        out: &mut [(&'static str, ContentHash)],
    ) -> Result<FingerprintsWritten, EcsError> {
        self.in_room(|room| self.fingerprint_components_in(filter, keys, out, room))
    }

    /// `fingerprint_components`, in `room`.
    fn fingerprint_components_in(
        &self,
        filter: &ComponentFilter<'_>,
        keys: IdentityKeys,
        out: &mut [(&'static str, ContentHash)],
        room: &mut FingerprintRoom<'_>,
    ) -> Result<FingerprintsWritten, EcsError> {
        let cells: &WorldCells = self;
        let FingerprintRoom {
            order,
            links,
            hashers,
            slots,
        } = room;
        if keys == IdentityKeys::Identity {
            identity_order(cells, order)?;
        }
        let references = match keys {
            IdentityKeys::Layout => References::ByHandle,
            IdentityKeys::Identity => References::ByIdentity(cells),
        };
        // One hasher per type covered that has a place in `out`, kept between two calls, and
        // the slot of each type: the entities are walked once.
        hashers.clear();
        slots.clear();
        slots.resize(cells.types.len(), NO_SLOT);
        let mut total = 0;
        for &key in cells.types.keys_by_name() {
            let name = cells.types.name_of(key);
            // A type out of the fingerprints is not covered: named, it has no pair, without an
            // error, and it is not counted (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 21 (b)).
            if !filter.covers(name) || !fingerprinted(cells, key) {
                continue;
            }
            total += 1;
            if hashers.len() >= out.len() {
                continue;
            }
            let slot = u32::try_from(hashers.len()).map_err(|_| EcsError::Full)?;
            if let Some(entry) = slots.get_mut(key.index()) {
                *entry = slot;
            }
            let mut hasher = ContentHasher::new();
            HashVisitor {
                hasher: &mut hasher,
                references,
            }
            .bytes(name.as_bytes());
            hashers.push((name, hasher));
        }
        let entities = cells.entities()?;
        let archetypes = cells.archetypes()?;
        let mut write = |entity: EntityHandle, location: Location, mark: Mark| {
            let archetype = archetypes.get(location.archetype)?;
            for_each_type(cells, entity, archetype, &mut |key| {
                let Some(&slot) = slots.get(key.index()).filter(|slot| **slot != NO_SLOT) else {
                    return Ok(());
                };
                let Some((_, hasher)) = usize::try_from(slot)
                    .ok()
                    .and_then(|slot| hashers.get_mut(slot))
                else {
                    return Ok(());
                };
                let mut visitor = HashVisitor { hasher, references };
                visitor.tag(Tag::Component);
                match mark {
                    Mark::Index(index) => visitor.word(u64::from(index)),
                    Mark::Identity(id) => visitor.stable(id),
                }
                walk_value(cells, entity, location, key, &mut visitor, links)
            })
        };
        match keys {
            IdentityKeys::Layout => {
                for index in 0..entities.end() {
                    if let Some((entity, location)) = entities.live_at(index) {
                        write(entity, location, Mark::Index(index))?;
                    }
                }
            }
            IdentityKeys::Identity => {
                for &(id, entity) in order.iter() {
                    write(entity, entities.locate(entity)?, Mark::Identity(id))?;
                }
            }
        }
        let mut written = 0;
        for ((name, hasher), place) in hashers.iter_mut().zip(out.iter_mut()) {
            *place = (*name, mem::take(hasher).finish());
            written += 1;
        }
        Ok(FingerprintsWritten { written, total })
    }
}

#[cfg(test)]
mod tests {
    use super::{CANONICAL_NAN_BITS, FingerprintForm, Tag};
    use crate::test_support::Two;
    use crate::{Component, ComponentDecl, ComponentSet, Role, StableIdentity, World};
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{KIB, StableId};
    use t3dd_collections::ContentHash;

    /// A place, written by an author.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "pin.place")]
    struct Place {
        x: f32,
        y: f32,
    }

    /// A count, made by the simulation.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "pin.count")]
    struct Count {
        value: u32,
    }

    impl Component for Place {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Place>().with_role(Role::Authored);
    }

    impl Component for Count {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Count>();
    }

    static PIN_TYPES: ComponentSet = ComponentSet {
        module: "pin",
        components: &[Place::DECL, Count::DECL],
    };

    /// A small world written in the test: three placed entities with an identity, a count on
    /// the second, the first destroyed.
    fn small_world() -> Outcome<World> {
        let types = crate::test_support::types_of(&[&PIN_TYPES])?;
        let rules = crate::test_support::test_rules_with_l1d(u32::try_from(64 * KIB)?);
        let mut world = World::new(&types, &rules)?;
        let placed = |rank: u16| {
            let value = f32::from(rank);
            Two(
                Some(Place {
                    x: value,
                    y: -value,
                }),
                Some(StableIdentity(StableId::from_parts(7, u64::from(rank)))),
            )
        };
        let first = world.create_now(&mut placed(0))?;
        let second = world.create_now(&mut placed(1))?;
        world.create_now(&mut placed(2))?;
        world.insert_now(second, Count { value: 41 })?;
        world.destroy_now(first)?;
        Ok(world)
    }

    /// The fingerprints of a small world are those written here: a format machines compare
    /// with each other, whose order of writing, byte order or hash cannot change in silence.
    #[test]
    fn the_fingerprints_of_a_small_world_are_pinned() -> Outcome {
        let world = small_world()?;
        let layout = world.fingerprint(FingerprintForm::Layout)?;
        let content = world.fingerprint(FingerprintForm::Content)?;
        assert_eq!(
            layout,
            ContentHash::parse("697434d6b8f6ef1ddab7ec4c0cd9177fa9a3c8a656666d16df16994436762fa2")?
        );
        assert_eq!(
            content,
            ContentHash::parse("af3d17471722552fcb2df6a64c525b2c729c066ee2ef5943f1d331fef6dfe7ec")?
        );
        Ok(())
    }

    /// Two reads of one boundary never refuse each other: while a reader holds the room the
    /// world keeps, another works in a room of its own and finds the same fingerprints.
    #[test]
    fn a_second_reader_works_in_a_room_of_its_own() -> Outcome {
        let world = small_world()?;
        let content = world.fingerprint(FingerprintForm::Content)?;
        let mut alone = [("", ContentHash([0; t3dd_collections::CONTENT_HASH_BYTES])); 4];
        let written = world.fingerprint_components(
            &super::ComponentFilter::All,
            super::IdentityKeys::Identity,
            &mut alone,
        )?;
        let held = world.cells.identity_order.try_borrow_mut();
        assert!(held.is_ok(), "the first reader holds the room of the world");
        assert_eq!(world.fingerprint(FingerprintForm::Content)?, content);
        let mut beside = alone;
        world.fingerprint_components(
            &super::ComponentFilter::All,
            super::IdentityKeys::Identity,
            &mut beside,
        )?;
        assert_eq!(beside[..written.written], alone[..written.written]);
        drop(held);
        Ok(())
    }

    /// The numbers of the tags and the pattern of a NaN are part of every fingerprint: a
    /// change of one is a change of the format, seen here first.
    #[test]
    fn the_tags_of_the_fingerprint_are_pinned() {
        let tags = [
            Tag::Begin,
            Tag::Variant,
            Tag::Field,
            Tag::End,
            Tag::List,
            Tag::ListEnd,
            Tag::None,
            Tag::Bool,
            Tag::Signed,
            Tag::Unsigned,
            Tag::Float,
            Tag::Text,
            Tag::Name,
            Tag::StableId,
            Tag::Entity,
            Tag::EntityDangling,
            Tag::EntityWithoutIdentity,
            Tag::WorldPosition,
            Tag::Asset,
            Tag::Rate,
            Tag::Timecode,
            Tag::CellKey,
            Tag::TextKey,
            Tag::EntityRecord,
            Tag::Component,
            Tag::Switch,
            Tag::Link,
            Tag::EntityDestroyed,
            Tag::LinkSet,
        ];
        let numbers: Vec<u8> = tags.iter().map(|&tag| tag as u8).collect();
        assert_eq!(numbers, (1..=29).collect::<Vec<u8>>());
        assert_eq!(CANONICAL_NAN_BITS, 0x7ff8_0000_0000_0000);
        assert!(f64::from_bits(CANONICAL_NAN_BITS).is_nan());
    }
}

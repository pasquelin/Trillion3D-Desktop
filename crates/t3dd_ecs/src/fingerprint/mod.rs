//! The fingerprints of the world (docs/design/ecs.md §3.16, §3.17.1): a walk in reading,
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

/// The pattern every NaN is brought to: the quiet NaN of `f64`, without payload.
const CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;

/// The tags of what the walk writes, so that two different walks never write the same bytes.
mod tag {
    pub(super) const BEGIN: u8 = 1;
    pub(super) const VARIANT: u8 = 2;
    pub(super) const FIELD: u8 = 3;
    pub(super) const END: u8 = 4;
    pub(super) const LIST: u8 = 5;
    pub(super) const LIST_END: u8 = 6;
    pub(super) const NONE: u8 = 7;
    pub(super) const BOOL: u8 = 8;
    pub(super) const SIGNED: u8 = 9;
    pub(super) const UNSIGNED: u8 = 10;
    pub(super) const FLOAT: u8 = 11;
    pub(super) const TEXT: u8 = 12;
    pub(super) const NAME: u8 = 13;
    pub(super) const STABLE_ID: u8 = 14;
    pub(super) const ENTITY: u8 = 15;
    pub(super) const ENTITY_DANGLING: u8 = 16;
    pub(super) const ENTITY_WITHOUT_IDENTITY: u8 = 17;
    pub(super) const WORLD_POSITION: u8 = 18;
    pub(super) const ASSET: u8 = 19;
    pub(super) const RATE: u8 = 20;
    pub(super) const TIMECODE: u8 = 21;
    pub(super) const CELL_KEY: u8 = 22;
    pub(super) const TEXT_KEY: u8 = 23;
    pub(super) const ENTITY_RECORD: u8 = 24;
    pub(super) const COMPONENT: u8 = 25;
    pub(super) const SWITCH: u8 = 26;
    pub(super) const LINK: u8 = 27;
    pub(super) const ENTITY_DESTROYED: u8 = 28;
    pub(super) const LINK_SET: u8 = 29;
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

/// The visitor that writes a value into a hasher.
struct HashVisitor<'h, 'w> {
    hasher: &'h mut ContentHasher,
    references: References<'w>,
}

impl HashVisitor<'_, '_> {
    fn byte(&mut self, value: u8) {
        self.hasher.update(&[value]);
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
                self.byte(tag::STABLE_ID);
                self.stable(id);
            }
            Target::WithoutIdentity => self.byte(tag::ENTITY_WITHOUT_IDENTITY),
            Target::Destroyed => self.byte(tag::ENTITY_DESTROYED),
            Target::Dangling => self.byte(tag::ENTITY_DANGLING),
        }
    }
}

impl ValueVisitor for HashVisitor<'_, '_> {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {
        self.byte(tag::BEGIN);
    }

    fn variant(&mut self, _variant: &'static VariantDesc, rank: usize) {
        self.byte(tag::VARIANT);
        self.word(u64::try_from(rank).unwrap_or(u64::MAX));
    }

    fn field(&mut self, _field: &'static FieldDesc, rank: usize) {
        self.byte(tag::FIELD);
        self.word(u64::try_from(rank).unwrap_or(u64::MAX));
    }

    fn end_composite(&mut self) {
        self.byte(tag::END);
    }

    fn begin_list(&mut self, count: usize) {
        self.byte(tag::LIST);
        self.word(u64::try_from(count).unwrap_or(u64::MAX));
    }

    fn end_list(&mut self) {
        self.byte(tag::LIST_END);
    }

    fn none(&mut self) {
        self.byte(tag::NONE);
    }

    fn bool(&mut self, value: bool) {
        self.byte(tag::BOOL);
        self.byte(u8::from(value));
    }

    fn signed(&mut self, value: i64, bits: u8) {
        self.byte(tag::SIGNED);
        self.byte(bits);
        self.hasher.update(&value.to_le_bytes());
    }

    fn unsigned(&mut self, value: u64, bits: u8) {
        self.byte(tag::UNSIGNED);
        self.byte(bits);
        self.word(value);
    }

    fn float(&mut self, value: f64, bits: u8) {
        self.byte(tag::FLOAT);
        self.byte(bits);
        self.word(float_bits(value));
    }

    fn text(&mut self, value: &str) {
        self.byte(tag::TEXT);
        self.bytes(value.as_bytes());
    }

    fn name(&mut self, value: &str) {
        self.byte(tag::NAME);
        self.bytes(value.as_bytes());
    }

    fn stable_id(&mut self, value: StableId) {
        self.byte(tag::STABLE_ID);
        self.stable(value);
    }

    fn entity(&mut self, value: RawHandle) {
        let handle = EntityHandle::from_raw(value);
        if handle == EntityHandle::DANGLING {
            self.byte(tag::ENTITY_DANGLING);
            return;
        }
        match self.references {
            References::ByHandle => {
                self.byte(tag::ENTITY);
                self.word(u64::from(value.index()) | (u64::from(value.generation().get()) << 32));
            }
            References::ByIdentity(cells) => self.named(&identity_of(cells, handle)),
        }
    }

    fn world_position(&mut self, value: [f64; 3]) {
        self.byte(tag::WORLD_POSITION);
        for coordinate in value {
            self.word(float_bits(coordinate));
        }
    }

    fn asset_ref(&mut self, value: AssetId) {
        self.byte(tag::ASSET);
        self.hasher.update(&value.to_bits().to_le_bytes());
    }

    fn rate(&mut self, value: Rate) {
        self.byte(tag::RATE);
        let mut text = [0u8; t3dd_base::RATE_TEXT_BYTES];
        let len = value.write_text(&mut text);
        self.bytes(text.get(..len).unwrap_or(&[]));
    }

    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        self.byte(tag::TIMECODE);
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
        self.byte(tag::CELL_KEY);
        let mut text = [0u8; CELL_COORDS_TEXT_BYTES];
        let len = value.write_text(&mut text);
        self.bytes(text.get(..len).unwrap_or(&[]));
    }

    fn text_key(&mut self, value: &str) {
        self.byte(tag::TEXT_KEY);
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
) -> Result<(), EcsError> {
    let decl = cells.types.decl(key)?;
    if decl.relation.is_some() {
        let pairs = cells.pairs(key)?.shared()?;
        let references = visitor.references;
        match references {
            References::ByIdentity(_) if decl.ops().order_of.is_none() => {
                let mut sorted = cells.link_order.exclusive()?;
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
                visitor.byte(tag::LINK_SET);
                visitor.word(u64::try_from(sorted.len()).unwrap_or(u64::MAX));
                for (_, hash) in sorted.iter() {
                    visitor.hasher.update(&hash.0);
                }
            }
            _ => {
                visitor.byte(tag::LINK);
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
                visitor.byte(tag::SWITCH);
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
) -> Result<(), EcsError> {
    for_each_type(cells, entity, archetype, &mut |key| {
        if !covered(key) {
            return Ok(());
        }
        visitor.byte(tag::COMPONENT);
        visitor.bytes(cells.types.name_of(key).as_bytes());
        walk_value(cells, entity, location, key, visitor)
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
        let cells: &WorldCells = &self.cells;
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
                for index in 0..entities.end() {
                    let Some((entity, location)) = entities.live_at(index) else {
                        continue;
                    };
                    visitor.byte(tag::ENTITY_RECORD);
                    visitor.word(u64::from(index));
                    visitor.word(u64::from(entity.raw().generation().get()));
                    let archetype = archetypes.get(location.archetype)?;
                    visitor.word(u64::try_from(archetype.by_name().len()).unwrap_or(u64::MAX));
                    for key in archetype.by_name() {
                        visitor.bytes(cells.types.name_of(*key).as_bytes());
                    }
                    visitor.word(u64::from(
                        cells.stores.rank_of(location.archetype, location.row)?,
                    ));
                    walk_components(cells, entity, location, archetype, &mut visitor, &|_| true)?;
                }
            }
            FingerprintForm::Content => {
                visitor.bytes(b"content");
                visitor.references = References::ByIdentity(cells);
                let mut order = cells.identity_order.exclusive()?;
                identity_order(cells, &mut order)?;
                let authored = |key: ComponentKey| {
                    cells
                        .types
                        .decl(key)
                        .is_ok_and(|decl| matches!(decl.role, Role::Authored))
                };
                let entities = cells.entities()?;
                let archetypes = cells.archetypes()?;
                for &(id, entity) in order.iter() {
                    let location = entities.locate(entity)?;
                    let archetype = archetypes.get(location.archetype)?;
                    visitor.byte(tag::ENTITY_RECORD);
                    visitor.stable(id);
                    walk_components(cells, entity, location, archetype, &mut visitor, &authored)?;
                }
            }
        }
        Ok(hasher.finish())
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
        let cells: &WorldCells = &self.cells;
        let mut order = cells.identity_order.exclusive()?;
        if keys == IdentityKeys::Identity {
            identity_order(cells, &mut order)?;
        }
        let references = match keys {
            IdentityKeys::Layout => References::ByHandle,
            IdentityKeys::Identity => References::ByIdentity(cells),
        };
        // One hasher per type covered that has a place in `out`, kept between two calls, and
        // the slot of each type: the entities are walked once.
        let mut hashers = cells.component_hashers.exclusive()?;
        let mut slots = cells.hasher_slots.exclusive()?;
        hashers.clear();
        slots.clear();
        slots.resize(cells.types.len(), NO_SLOT);
        let mut total = 0;
        for &key in cells.types.keys_by_name() {
            let name = cells.types.name_of(key);
            if !filter.covers(name) {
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
                visitor.byte(tag::COMPONENT);
                match mark {
                    Mark::Index(index) => visitor.word(u64::from(index)),
                    Mark::Identity(id) => visitor.stable(id),
                }
                walk_value(cells, entity, location, key, &mut visitor)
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

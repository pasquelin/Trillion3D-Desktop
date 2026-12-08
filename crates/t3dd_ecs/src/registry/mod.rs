//! The registry of the types of components, its freeze, the graph of the archetypes, the
//! detached columns, the values of the settings of the world and its errors
//! (docs/design/ecs.md §3.4, §3.5, §3.8, §9).

pub(crate) mod archetype;
pub(crate) mod decl;
pub(crate) mod detached;
pub(crate) mod error;
pub(crate) mod frozen;
pub(crate) mod rules;

use crate::event::EventKey;
use crate::registry::error::EcsError;
use crate::resource::ResourceKey;

/// Whether this build has the option `rollback`: read once, when the types are frozen.
pub const ROLLBACK_BUILT: bool = cfg!(feature = "rollback");

/// Whether this build has the option `replication`: the row marks a type `replicated`
/// imposes exist only then.
pub const REPLICATION_BUILT: bool = cfg!(feature = "replication");

/// The marker of the option `replication`, read by its code (the freeze of a type
/// `replicated`): in the bytes of a build if and only if that code is (frame.md §12).
#[cfg(feature = "replication")]
pub(crate) const REPLICATION_MARKER: &str = "t3dd-option:t3dd_ecs:replication";

/// The key of a type of component in this build: its rank in the frozen registry (order of
/// the modules, then stable names). Local to a build: it never leaves the process, neither in
/// a fingerprint, nor in a document, nor on the network. 65 535 types at most: a format.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ComponentKey(pub(crate) u16);

impl ComponentKey {
    /// The number of the key.
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// The key as an index of a table.
    pub(crate) const fn index(self) -> usize {
        // Widening: exact.
        self.0 as usize
    }
}

/// The number of an archetype in its world: its rank of creation, which depends only on the
/// sequence of changes applied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ArchetypeId(pub(crate) u32);

impl ArchetypeId {
    /// The number.
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// The number as an index of a table.
    pub(crate) fn index(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

/// How the keys of the types of a world become those of new types (`World::rekey`): for each
/// type of the old freeze, its key in the new one, found by its stable name or a former name;
/// `None` for a type the new freeze forgets. Read only: what an observer of the structure that
/// keeps a key reads (`StructureObserver::rekeyed`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeyMap {
    /// The new key of each type of component, by old key.
    components: Box<[Option<ComponentKey>]>,
    /// The new key of each type of resource, by old key.
    resources: Box<[Option<ResourceKey>]>,
    /// The new key of each type of event, by old key.
    events: Box<[Option<EventKey>]>,
    /// The old key of each type of component, by new key: `None` for a type new.
    components_from: Box<[Option<ComponentKey>]>,
    /// The old key of each type of resource, by new key.
    resources_from: Box<[Option<ResourceKey>]>,
    /// The old key of each type of event, by new key.
    events_from: Box<[Option<EventKey>]>,
}

/// What the types of a world given new keys kept, added and forgot, and what was renumbered
/// (`World::rekey`). The types count the components, the resources and the events.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct RekeyReport {
    /// The types found again in the new freeze, by their stable names or a former name.
    pub types_kept: u32,
    /// The types of the new freeze the old one did not have: each with an empty store.
    pub types_added: u32,
    /// The types of the old freeze the new one does not have, of which the world held nothing.
    pub types_forgotten: u32,
    /// The archetypes whose keys were renumbered: every archetype of the world.
    pub archetypes: u32,
    /// The records of the structure log written again at the new keys.
    pub log_records: u64,
    /// Those of them whose type the new freeze forgets: kept, they name no type, never the
    /// type that took the key of theirs. A reader of the log by stable name reads them so.
    pub log_records_without_type: u64,
}

/// One kind of key, both ways: the new key of each old one, the old key of each new one.
pub(crate) struct KeyTable<K> {
    /// The new key, by old key.
    pub(crate) to: Box<[Option<K>]>,
    /// The old key, by new key.
    pub(crate) from: Box<[Option<K>]>,
}

impl KeyTable<usize> {
    /// The table of the keys of these ranks, each made by `key` from its rank of 16 bits;
    /// `Full` past them.
    pub(crate) fn keyed<K>(&self, key: fn(u16) -> K) -> Result<KeyTable<K>, EcsError> {
        let keys = |ranks: &[Option<usize>]| -> Result<Box<[Option<K>]>, EcsError> {
            ranks
                .iter()
                .map(|rank| rank.map(|at| u16::try_from(at).map(key)).transpose())
                .collect::<Result<_, _>>()
                .map_err(|_| EcsError::Full)
        };
        Ok(KeyTable {
            to: keys(&self.to)?,
            from: keys(&self.from)?,
        })
    }
}

impl KeyMap {
    /// The map of the three kinds of keys.
    pub(crate) fn new(
        components: KeyTable<ComponentKey>,
        resources: KeyTable<ResourceKey>,
        events: KeyTable<EventKey>,
    ) -> Self {
        Self {
            components: components.to,
            resources: resources.to,
            events: events.to,
            components_from: components.from,
            resources_from: resources.from,
            events_from: events.from,
        }
    }

    /// Whether every type keeps its key, none is added and none forgotten: a freeze that gives
    /// the world nothing new (`world.types.reload`).
    pub(crate) fn is_identity(&self) -> bool {
        fn same<K: Copy>(to: &[Option<K>], from: &[Option<K>], index: fn(K) -> usize) -> bool {
            to.len() == from.len()
                && to
                    .iter()
                    .enumerate()
                    .all(|(at, key)| key.is_some_and(|key| index(key) == at))
        }
        same(&self.components, &self.components_from, ComponentKey::index)
            && same(&self.resources, &self.resources_from, ResourceKey::index)
            && same(&self.events, &self.events_from, EventKey::index)
    }

    /// The new key of the type of component of the old key `old`; `None` for a type forgotten,
    /// or a key the old freeze did not give.
    pub fn component(&self, old: ComponentKey) -> Option<ComponentKey> {
        self.components.get(old.index()).copied().flatten()
    }

    /// The new key of the resource of the old key `old`; `None` for one forgotten.
    pub fn resource(&self, old: ResourceKey) -> Option<ResourceKey> {
        self.resources.get(old.index()).copied().flatten()
    }

    /// The new key of the type of event of the old key `old`; `None` for one forgotten.
    pub fn event(&self, old: EventKey) -> Option<EventKey> {
        self.events.get(old.index()).copied().flatten()
    }

    /// The old key of each type of component, by new key: `None` for a type new.
    pub(crate) fn components_from(&self) -> &[Option<ComponentKey>] {
        &self.components_from
    }

    /// The old key of each type of event, by new key: `None` for a type new.
    pub(crate) fn events_from(&self) -> &[Option<EventKey>] {
        &self.events_from
    }

    /// What was kept, added and forgotten: the components, the resources and the events
    /// together.
    pub(crate) fn counts(&self) -> (u32, u32, u32) {
        let count = |found: usize| t3dd_base::noise::saturated_u32(found);
        let kept = self.components.iter().flatten().count()
            + self.resources.iter().flatten().count()
            + self.events.iter().flatten().count();
        let added = none_in(&self.components_from)
            + none_in(&self.resources_from)
            + none_in(&self.events_from);
        let forgotten =
            none_in(&self.components) + none_in(&self.resources) + none_in(&self.events);
        (count(kept), count(added), count(forgotten))
    }

    /// Gives `old`, a table by key of component, the table `new` made beside it with a value
    /// for each new key, each value of `old` moved first to its place by new key in `new`:
    /// what is dropped with the old table is what held the place of the types forgotten, and
    /// the values `new` had for the types kept. Only exchanges and an assignment: nothing that
    /// can fail, nothing allocated.
    pub(crate) fn take_components<T, C: AsMut<[T]>>(&self, old: &mut C, new: C) {
        take_from(&self.components_from, ComponentKey::index, old, new);
    }

    /// The same, for a table by key of resource.
    pub(crate) fn take_resources<T, C: AsMut<[T]>>(&self, old: &mut C, new: C) {
        take_from(&self.resources_from, ResourceKey::index, old, new);
    }

    /// The same, for a table by key of event.
    pub(crate) fn take_events<T, C: AsMut<[T]>>(&self, old: &mut C, new: C) {
        take_from(&self.events_from, EventKey::index, old, new);
    }
}

/// The places of `table` that hold no key.
fn none_in<K>(table: &[Option<K>]) -> usize {
    table.iter().filter(|key| key.is_none()).count()
}

/// Exchanges each place of `new` with the place of `old` its old key, in `from`, names, then
/// gives `old` the table `new`.
fn take_from<K: Copy, T, C: AsMut<[T]>>(
    from: &[Option<K>],
    index: impl Fn(K) -> usize,
    old: &mut C,
    mut new: C,
) {
    let places = old.as_mut();
    for (place, from) in new.as_mut().iter_mut().zip(from) {
        if let Some(before) = from.and_then(|key| places.get_mut(index(key))) {
            core::mem::swap(place, before);
        }
    }
    *old = new;
}

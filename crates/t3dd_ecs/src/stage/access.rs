//! What a system reads and writes (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9): the list its parameters write
//! when it is built, and whether two lists contradict each other (`conflicts`), which the
//! scheduler orders. Written by the trait `SystemNeed` of each parameter, never guessed from a
//! text.

use t3dd_settings::SettingSetDecl;
use t3dd_tasks::AccessSet;

use crate::event::EventKey;
use crate::query::AccessMode;
use crate::registry::ComponentKey;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::resource::ResourceKey;

/// What one access names: a type of component, a resource, a type of event, or the right to
/// record deferred changes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum AccessKey {
    /// A type of component, read or written by a query.
    Component(ComponentKey),
    /// The rows of a type of component added, read in the log of the structure (`RowsAdded`):
    /// it wakes the system when the type moves, but reads no value of it, so it orders nothing
    /// and contradicts no write of the type (the log changes only at the points of
    /// application).
    Added(ComponentKey),
    /// A resource.
    Resource(ResourceKey),
    /// A type of event: read by an inbox, emitted by an outbox. Emitting goes into the lanes
    /// of the system and reading reads the queues of the steps: no two orders it.
    Event(EventKey),
    /// The right to record deferred changes in the lanes of the system: two systems that both
    /// have it are not in conflict (each has its lanes).
    Structural,
}

/// One access: what, and how.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Access {
    /// What the access names.
    pub key: AccessKey,
    /// Read or written.
    pub mode: AccessMode,
}

/// A set of settings a system reads in the copies of its world (`SettingsRead`): the same set
/// is the same declaration.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SettingsWatched(pub(crate) &'static SettingSetDecl);

impl PartialEq for SettingsWatched {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.0, other.0)
    }
}

impl Eq for SettingsWatched {}

/// The accesses of a system, in the order its parameters declared them, and what they say of
/// its activation: built once, out of a frame.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct AccessList {
    entries: Vec<Access>,
    /// The sets of settings it reads: they wake it, and order nothing, since they change in the
    /// boundary of a step alone, where no system runs.
    settings: Vec<SettingsWatched>,
    every_step: bool,
    deadline: bool,
    /// Whether a parameter may change the structure (a deferred writer, not an outbox, which
    /// only sends events).
    structure: bool,
    /// The types its deferred changes create, add or remove, when the system says so.
    touches: Option<Vec<ComponentKey>>,
    /// The types an entity it destroys carries, when the system says so.
    destroys_with: Option<Vec<ComponentKey>>,
}

/// Fixed (structure): the first key of the access sets of the scheduler a resource takes: the
/// keys of the components (`u16`) come first, so the two never meet.
const RESOURCE_KEYS_START: u32 = 1 << u16::BITS;

/// Whether two accesses order each other: the same type of component or resource, written by
/// at least one. The events and the deferred changes never do.
fn orders(left: Access, right: Access) -> bool {
    matches!(left.key, AccessKey::Component(_) | AccessKey::Resource(_))
        && left.key == right.key
        && (left.mode == AccessMode::Write || right.mode == AccessMode::Write)
}

impl AccessList {
    /// No access.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an access.
    pub fn push(&mut self, key: AccessKey, mode: AccessMode) {
        self.entries.push(Access { key, mode });
    }

    /// A parameter reads the set of settings `set` in the copies of the world: a version that
    /// moves a value of it wakes the system.
    pub fn reads_settings(&mut self, set: &'static SettingSetDecl) {
        let read = SettingsWatched(set);
        if !self.settings.contains(&read) {
            self.settings.push(read);
        }
    }

    /// The sets of settings the system reads (`reads_settings`), each once.
    pub(crate) fn settings_read(&self) -> &[SettingsWatched] {
        &self.settings
    }

    /// A parameter reads a resource that changes at each step: the system runs at each step.
    pub fn changes_every_step(&mut self) {
        self.every_step = true;
    }

    /// A parameter asks to be called back at a step (`WakeAt`).
    pub fn has_deadline(&mut self) {
        self.deadline = true;
    }

    /// Whether a parameter reads a resource that changes at each step.
    pub fn reads_every_step(&self) -> bool {
        self.every_step
    }

    /// Whether a parameter asks to be called back at a step.
    pub fn wants_deadline(&self) -> bool {
        self.deadline
    }

    /// A parameter may change the structure of the world: create and destroy entities, add
    /// and remove components (the deferred writer).
    pub(crate) fn changes_structure(&mut self) {
        self.structure = true;
    }

    /// Whether a parameter may change the structure of the world (`changes_structure`).
    pub fn writes_structure(&self) -> bool {
        self.structure
    }

    /// The types its deferred changes create, add or remove (`touches`); `None`: every type.
    pub fn touches(&self) -> Option<&[ComponentKey]> {
        self.touches.as_deref()
    }

    /// The types an entity it destroys carries (`destroys_with`); `None`: any entity.
    pub fn destroys_with(&self) -> Option<&[ComponentKey]> {
        self.destroys_with.as_deref()
    }

    /// Sets what the system says it touches and destroys, resolved to the keys of a build.
    pub(crate) fn set_reach(
        &mut self,
        touches: Option<Vec<ComponentKey>>,
        destroys_with: Option<Vec<ComponentKey>>,
    ) {
        self.touches = touches;
        self.destroys_with = destroys_with;
    }

    /// The accesses, in order.
    pub fn iter(&self) -> impl Iterator<Item = Access> + '_ {
        self.entries.iter().copied()
    }

    /// Whether the system records deferred changes.
    pub fn is_structural(&self) -> bool {
        self.entries
            .iter()
            .any(|access| access.key == AccessKey::Structural)
    }

    /// The types of components written, each once.
    pub fn components_written(&self, out: &mut Vec<ComponentKey>) {
        self.written(out, |key| match key {
            AccessKey::Component(key) => Some(key),
            _ => None,
        });
    }

    /// The resources written, each once.
    pub fn resources_written(&self, out: &mut Vec<ResourceKey>) {
        self.written(out, |key| match key {
            AccessKey::Resource(key) => Some(key),
            _ => None,
        });
    }

    /// The keys written that `pick` keeps, each once.
    fn written<K: PartialEq>(&self, out: &mut Vec<K>, pick: impl Fn(AccessKey) -> Option<K>) {
        for access in &self.entries {
            if access.mode == AccessMode::Write
                && let Some(key) = pick(access.key)
                && !out.contains(&key)
            {
                out.push(key);
            }
        }
    }

    /// Refuses two accesses of the system `system` that contradict each other: a type or a
    /// resource written by one access and read or written by another
    /// (`ecs.access_contradiction`, naming the type), or the deferred writer taken twice.
    pub fn check(&self, system: &'static str, types: &FrozenTypes) -> Result<(), EcsError> {
        for (at, &access) in self.entries.iter().enumerate() {
            for &other in self.entries.iter().skip(at + 1) {
                let both = |key| access.key == key && other.key == key;
                // Two deferred writers.
                let two_writers = both(AccessKey::Structural);
                // Two inboxes of one type of event: they would share one reader, and the second
                // would see nothing.
                let two_inboxes = matches!(access.key, AccessKey::Event(_))
                    && access.mode == AccessMode::Read
                    && other.mode == AccessMode::Read
                    && both(access.key);
                let contradicts = two_writers
                    || two_inboxes
                    // A type or a resource written by one and read or written by the other.
                    || orders(access, other);
                if contradicts {
                    return Err(EcsError::AccessContradiction {
                        system,
                        ty: name_of(access.key, types),
                    });
                }
            }
        }
        Ok(())
    }

    /// The set the scheduler orders the node by: the types of components and the resources,
    /// read or written. A component keeps its key; a resource takes a key past every
    /// component. Neither the events nor the deferred changes order two systems.
    pub fn to_access_set(&self) -> AccessSet {
        let mut set = AccessSet::new();
        for access in &self.entries {
            let key = match access.key {
                AccessKey::Component(key) => u32::from(key.raw()),
                AccessKey::Resource(key) => RESOURCE_KEYS_START + u32::from(key.raw()),
                AccessKey::Added(_) | AccessKey::Event(_) | AccessKey::Structural => continue,
            };
            let key = t3dd_tasks::AccessKey(key);
            set = match access.mode {
                AccessMode::Read => set.read(key),
                AccessMode::Write => set.write(key),
            };
        }
        set
    }
}

/// The stable name of what `key` names, for a message.
pub(crate) fn name_of(key: AccessKey, types: &FrozenTypes) -> &'static str {
    match key {
        AccessKey::Component(key) | AccessKey::Added(key) => types.name_of(key),
        AccessKey::Resource(key) => types
            .resources()
            .decl(key)
            .map_or("", |decl| decl.desc.stable_name),
        AccessKey::Event(key) => types
            .events()
            .decl(key)
            .map_or("", |decl| decl.desc.stable_name),
        AccessKey::Structural => "the deferred writer",
    }
}

/// Whether two systems may not run at once: a type of component or a resource that one
/// writes and the other reads or writes. The events and the deferred changes never conflict.
pub fn conflicts(a: &AccessList, b: &AccessList) -> bool {
    a.entries
        .iter()
        .any(|&left| b.entries.iter().any(|&right| orders(left, right)))
}

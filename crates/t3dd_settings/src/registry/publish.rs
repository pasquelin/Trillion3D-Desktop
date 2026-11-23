//! What leaves the registry for the worlds: a version of the changed values, one buffer per
//! world (or output, or user profile), applied at step 1c by the owner of the world through
//! `SettingsPublisher`, without resolution, lookup or allocation
//! (`docs/design/reglages.md` §3.9, §3.10).

use t3dd_base::{NameKey, TickIndex, TrackId};

use crate::address::UserProfileId;
use crate::decl::{FieldBits, FieldIndex, SettingSetDecl, SettingSetValue};
use crate::value::{KindMismatch, SettingValue};

/// Who applies a buffer of a version.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PublishTarget {
    /// A world, at step 1c of its next step.
    Track(TrackId),
    /// An output stage, at the start of its next image.
    Output(NameKey),
    /// The copies of one user profile.
    User(UserProfileId),
}

/// One changed field.
#[derive(Clone, Debug)]
struct DeltaEntry {
    set_rank: u32,
    set: &'static SettingSetDecl,
    field: FieldIndex,
    /// For a setting per key: the rank of its key.
    key: Option<u32>,
    value: SettingValue,
}

/// What one target applies of a version: the changed fields of each set, grouped by set.
/// Moved to its target, never shared; given back to the registry once applied, holding the
/// former texts, which are freed off the frame.
#[derive(Debug)]
pub struct TrackDelta {
    target: PublishTarget,
    version: u64,
    at: Option<TickIndex>,
    entries: Vec<DeltaEntry>,
    runs: Vec<(usize, usize)>,
}

impl TrackDelta {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            target: PublishTarget::Track(TrackId::from_raw(0)),
            version: 0,
            at: None,
            entries: Vec::with_capacity(capacity),
            runs: Vec::new(),
        }
    }

    pub(crate) fn reset(&mut self, target: PublishTarget, version: u64) {
        self.target = target;
        self.version = version;
        self.at = None;
        self.entries.clear();
        self.runs.clear();
    }

    pub(crate) fn set_tick(&mut self, at: TickIndex) {
        self.at = Some(at);
    }

    pub(crate) fn push(
        &mut self,
        set_rank: usize,
        set: &'static SettingSetDecl,
        (field, key): (FieldIndex, Option<u32>),
        value: SettingValue,
    ) {
        self.entries.push(DeltaEntry {
            set_rank: u32::try_from(set_rank).unwrap_or(u32::MAX),
            set,
            field,
            key,
            value,
        });
    }

    /// Sorts the entries by set and field and cuts them into runs, one per set.
    pub(crate) fn finish(&mut self) {
        self.entries
            .sort_unstable_by_key(|entry| (entry.set_rank, entry.field, entry.key));
        let mut start = 0;
        for end in 1..=self.entries.len() {
            let cut = self
                .entries
                .get(end)
                .is_none_or(|next| next.set_rank != self.entries[start].set_rank);
            if cut {
                self.runs.push((start, end));
                start = end;
            }
        }
    }

    /// Empties the buffer; the texts and lists it holds (the former values of the copies)
    /// go to `released`, to be freed off the frame.
    pub(crate) fn drain_values(&mut self, released: &mut Vec<SettingValue>) {
        for entry in self.entries.drain(..) {
            if !entry.value.is_scalar() {
                released.push(entry.value);
            }
        }
        self.runs.clear();
    }

    pub(crate) fn capacity(&self) -> usize {
        self.entries.capacity()
    }

    /// Who applies it.
    pub fn target(&self) -> PublishTarget {
        self.target
    }

    /// The number of the version.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The step at which it applies, when it is dated (values imposed by an authority, a
    /// replay); otherwise the first step its world has not begun.
    pub fn at(&self) -> Option<TickIndex> {
        self.at
    }

    /// The count of changed fields.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The count of sets with changed fields.
    pub fn set_count(&self) -> usize {
        self.runs.len()
    }

    /// The declaration of the `run`-th set with changed fields.
    pub fn set_at(&self, run: usize) -> Option<&'static SettingSetDecl> {
        let (start, _) = *self.runs.get(run)?;
        self.entries.get(start).map(|entry| entry.set)
    }

    /// The value of `field` of the set `set` in this buffer: what a world applies.
    pub fn value_of(
        &self,
        set: &'static SettingSetDecl,
        field: FieldIndex,
    ) -> Option<&SettingValue> {
        self.value_of_key(set, field, None)
    }

    /// The value of the key of rank `key` of the setting per key at `field` of the set `set`;
    /// with `None`, that of the field itself.
    pub fn value_of_key(
        &self,
        set: &'static SettingSetDecl,
        field: FieldIndex,
        key: Option<u32>,
    ) -> Option<&SettingValue> {
        self.entries
            .iter()
            .find(|entry| core::ptr::eq(entry.set, set) && entry.field == field && entry.key == key)
            .map(|entry| &entry.value)
    }

    /// Applies the `run`-th set to `target`, its published copy: each changed field is moved
    /// in, its former value moved out into this buffer, and its bit marked in `changed`.
    /// No allocation for a scalar, a text or a list; a key of a setting per key is written in
    /// place, its setting sized at the freeze.
    pub fn apply_set(
        &mut self,
        run: usize,
        target: &mut dyn SettingSetValue,
        changed: &mut FieldBits,
    ) -> Result<(), KindMismatch> {
        let Some(&(start, end)) = self.runs.get(run) else {
            return Ok(());
        };
        for entry in self.entries.get_mut(start..end).into_iter().flatten() {
            match entry.key.and_then(|key| usize::try_from(key).ok()) {
                Some(key) => target.write_keyed(entry.field, key, &entry.value)?,
                None => target.swap(entry.field, &mut entry.value)?,
            }
            changed.mark(entry.field);
        }
        Ok(())
    }
}

/// What a world implements to apply its buffer at step 1c: field writes, the mark of version
/// of each copy, the changed bits; the former texts are moved out into the buffer.
pub trait SettingsPublisher {
    /// Applies `delta` to the copies the world holds.
    fn apply_delta(&mut self, delta: &mut TrackDelta);
}

/// A version of the settings: one buffer per target concerned, numbered. A world applies its
/// own at its own step; no world waits for another.
#[derive(Debug, Default)]
pub struct SettingsVersion {
    number: u64,
    deltas: Vec<TrackDelta>,
}

impl SettingsVersion {
    pub(crate) fn new(number: u64, deltas: Vec<TrackDelta>) -> Self {
        Self { number, deltas }
    }

    /// The number of the version.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// The buffers, one per target.
    pub fn deltas(&self) -> &[TrackDelta] {
        &self.deltas
    }

    /// Takes the buffer of `target`, to move it into the dated queue of its world.
    pub fn take_delta(&mut self, target: PublishTarget) -> Option<TrackDelta> {
        let at = self
            .deltas
            .iter()
            .position(|delta| delta.target == target)?;
        Some(self.deltas.swap_remove(at))
    }

    /// Takes every buffer.
    pub fn drain(&mut self) -> impl Iterator<Item = TrackDelta> + '_ {
        self.deltas.drain(..)
    }

    pub(crate) fn into_shell(self) -> Vec<TrackDelta> {
        self.deltas
    }
}

/// The copies of every set for a world, an output or a user profile that is born, with the
/// changed fields of each: what an owner that is not a world of the ECS keeps, and what a
/// world takes its resources from before its step 0.
#[derive(Default)]
pub struct PublishedCopies {
    sets: Vec<Box<dyn SettingSetValue>>,
    changed: Vec<FieldBits>,
}

impl PublishedCopies {
    pub(crate) fn push(&mut self, copy: Box<dyn SettingSetValue>) {
        self.changed
            .push(FieldBits::for_fields(copy.decl().settings.len()));
        self.sets.push(copy);
    }

    /// The copies, one per set.
    pub fn sets(&self) -> impl Iterator<Item = &dyn SettingSetValue> {
        self.sets.iter().map(|copy| &**copy)
    }

    /// Takes the copies, to insert them as the resources of a world.
    pub fn into_sets(self) -> Vec<Box<dyn SettingSetValue>> {
        self.sets
    }

    /// The copy of `set`.
    pub fn get(&self, set: &'static SettingSetDecl) -> Option<&dyn SettingSetValue> {
        self.sets
            .iter()
            .find(|copy| core::ptr::eq(copy.decl(), set))
            .map(|copy| &**copy)
    }

    /// The fields of `set` the buffers applied since the last `clear_changed` changed.
    pub fn changed(&self, set: &'static SettingSetDecl) -> Option<&FieldBits> {
        let at = self
            .sets
            .iter()
            .position(|copy| core::ptr::eq(copy.decl(), set))?;
        self.changed.get(at)
    }

    /// Clears the changed fields of every set: done at each step 1c, before the buffer.
    pub fn clear_changed(&mut self) {
        self.changed.iter_mut().for_each(FieldBits::clear);
    }
}

impl SettingsPublisher for PublishedCopies {
    /// Applies a buffer to these copies, without allocation: what a world does with its
    /// resources at step 1c.
    fn apply_delta(&mut self, delta: &mut TrackDelta) {
        for run in 0..delta.set_count() {
            let Some(set) = delta.set_at(run) else {
                continue;
            };
            let Some(at) = self
                .sets
                .iter()
                .position(|copy| core::ptr::eq(copy.decl(), set))
            else {
                continue;
            };
            let (Some(copy), Some(changed)) = (self.sets.get_mut(at), self.changed.get_mut(at))
            else {
                continue;
            };
            // A kind that does not fit cannot come from the registry, which wrote the value
            // from this very set; the entry then stays in the buffer, unapplied.
            if delta.apply_set(run, &mut **copy, changed).is_err() {
                continue;
            }
        }
    }
}

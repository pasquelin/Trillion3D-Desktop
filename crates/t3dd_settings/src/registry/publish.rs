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
            crate::registry::release_into(entry.value, released);
        }
        self.runs.clear();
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

    /// The rank in the registry of the `run`-th set with changed fields: where an owner that
    /// keeps its copies by that rank finds the copy to apply it to, without a search.
    pub fn set_rank(&self, run: usize) -> Option<usize> {
        let (start, _) = *self.runs.get(run)?;
        self.entries
            .get(start)
            .and_then(|entry| usize::try_from(entry.set_rank).ok())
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
    /// The copies by the rank of their set in the registry: a buffer reaches its copy by
    /// that rank, without a search. A set the context does not receive has no copy.
    sets: Vec<Option<Box<dyn SettingSetValue>>>,
    changed: Vec<FieldBits>,
    /// Whether a buffer marked a field of `changed` since the last `clear_changed`: a clear
    /// with nothing marked costs this one test, never a walk of the sets.
    marked: bool,
    /// The lines of the file of a context born that the check of their set refused, each with
    /// the path of its file.
    refused: Vec<(Box<str>, crate::source::FileError)>,
}

impl PublishedCopies {
    /// The lines of the file of the context born (its scene, the file of its user profile)
    /// that the check of their set refused, each with the path of its file and at its place
    /// (`docs/design/reglages.md`, amendment 19, points 40 (d), 43 (a) and 47 (c)): what a
    /// reload of the same file answers. Empty in the common case, and then nothing is
    /// allocated.
    pub fn refused(&self) -> &[(Box<str>, crate::source::FileError)] {
        &self.refused
    }

    /// Takes the refusals of a birth, those `refused` holds from `from` on.
    pub(crate) fn take_refused(
        &mut self,
        refused: &mut Vec<(Box<str>, crate::source::FileError)>,
        from: usize,
    ) {
        if from < refused.len() {
            self.refused.extend(refused.drain(from..));
        }
    }

    /// Places the copy of the set of rank `rank`, none of its fields marked.
    pub(crate) fn push(&mut self, rank: usize, copy: Box<dyn SettingSetValue>) {
        while self.sets.len() <= rank {
            self.sets.push(None);
            self.changed.push(FieldBits::for_fields(0));
        }
        if let (Some(slot), Some(changed)) = (self.sets.get_mut(rank), self.changed.get_mut(rank)) {
            *changed = FieldBits::for_fields(copy.decl().settings.len());
            *slot = Some(copy);
        }
    }

    /// The copies, one per set received.
    pub fn sets(&self) -> impl Iterator<Item = &dyn SettingSetValue> {
        self.sets.iter().flatten().map(|copy| &**copy)
    }

    /// Takes the copies, to insert them as the resources of a world: indexed by the rank of
    /// their set in the registry, the rank `TrackDelta::set_rank` gives, so that the world
    /// applies its buffers at step 1c by that rank, without a search. A set the context does
    /// not receive is `None`.
    pub fn into_sets(self) -> Vec<Option<Box<dyn SettingSetValue>>> {
        self.sets
    }

    /// The rank of the copy of `set`.
    fn rank_of(&self, set: &'static SettingSetDecl) -> Option<usize> {
        self.sets.iter().position(|copy| {
            copy.as_ref()
                .is_some_and(|copy| core::ptr::eq(copy.decl(), set))
        })
    }

    /// The copy of `set`.
    pub fn get(&self, set: &'static SettingSetDecl) -> Option<&dyn SettingSetValue> {
        let at = self.rank_of(set)?;
        self.sets.get(at)?.as_deref()
    }

    /// The fields of `set` the buffers applied since the last `clear_changed` changed.
    pub fn changed(&self, set: &'static SettingSetDecl) -> Option<&FieldBits> {
        let at = self.rank_of(set)?;
        self.changed.get(at)
    }

    /// Clears the changed fields of every set: done by an owner that keeps these copies itself,
    /// an output stage at the start of each image, before the buffers of its mailbox (a world
    /// keeps its own copies, and their own marks). Does nothing when no buffer marked a field
    /// since the last clear: one test of a flag.
    pub fn clear_changed(&mut self) {
        if core::mem::take(&mut self.marked) {
            self.changed.iter_mut().for_each(FieldBits::clear);
        }
    }
}

impl SettingsPublisher for PublishedCopies {
    /// Applies a buffer to these copies, without allocation: what a world does with its
    /// resources at step 1c.
    fn apply_delta(&mut self, delta: &mut TrackDelta) {
        for run in 0..delta.set_count() {
            // The rank of the set: its copy, directly.
            let Some(at) = delta.set_rank(run) else {
                continue;
            };
            let (Some(Some(copy)), Some(changed)) =
                (self.sets.get_mut(at), self.changed.get_mut(at))
            else {
                continue;
            };
            // Its fields are marked below: the next clear has marks to clear.
            self.marked = true;
            // A kind that does not fit cannot come from the registry, which wrote the value
            // from this very set; the entry then stays in the buffer, unapplied.
            let applied = delta.apply_set(run, &mut **copy, changed);
            debug_assert!(applied.is_ok(), "a published value fits its copy");
        }
    }
}

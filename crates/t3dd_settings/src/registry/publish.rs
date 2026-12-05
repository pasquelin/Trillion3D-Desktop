//! What leaves the registry for the worlds: a version of the changed values, one buffer per
//! world (or output, or user profile), applied at step 1c by the owner of the world through
//! `SettingsPublisher`, without resolution, lookup or allocation
//! (`docs/design/reglages.md` §3.9, §3.10).

use t3dd_base::{NameKey, TickIndex, TrackId};
use t3dd_collections::FastMap;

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

/// The rank of the copy of each set, by its identity (`SettingSetDecl::identity`).
pub type CopyRanks = FastMap<usize, usize>;

/// The copies by the rank of their set in the registry; `None` for a set not received.
pub type CopySlots = Vec<Option<Box<dyn SettingSetValue>>>;

/// The copies of every set for a world, an output or a user profile that is born, with the
/// changed fields of each: what an owner that is not a world of the ECS keeps, and what a
/// world takes its resources from before its step 0.
#[derive(Default)]
pub struct PublishedCopies {
    /// The copies by the rank of their set in the registry: a buffer reaches its copy by
    /// that rank, without a search. A set the context does not receive has no copy.
    sets: CopySlots,
    changed: Vec<FieldBits>,
    /// The rank of the copy of each set, by the address of its declaration, made as the
    /// copies are placed: a reader that names a set finds its copy without a search.
    ranks: CopyRanks,
    /// The rank of each set whose changed bits a buffer raised, once each, since the last
    /// `clear_changed`: the next one clears these sets only, never a walk of every set. Room
    /// for every set is reserved as the copies are placed: applying a buffer never grows it.
    touched: Vec<usize>,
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

    /// Places the copy of the set of rank `rank`.
    pub(crate) fn push(&mut self, rank: usize, copy: Box<dyn SettingSetValue>) {
        while self.sets.len() <= rank {
            self.sets.push(None);
            self.changed.push(FieldBits::for_fields(0));
        }
        if let (Some(slot), Some(changed)) = (self.sets.get_mut(rank), self.changed.get_mut(rank)) {
            *changed = FieldBits::for_fields(copy.decl().settings.len());
            self.ranks.insert(copy.decl().identity(), rank);
            *slot = Some(copy);
        }
        self.touched
            .reserve(self.sets.len().saturating_sub(self.touched.len()));
    }

    /// The copies, one per set received.
    pub fn sets(&self) -> impl Iterator<Item = &dyn SettingSetValue> {
        self.sets.iter().flatten().map(|copy| &**copy)
    }

    /// Takes the copies, to insert them as the resources of a world: indexed by the rank of
    /// their set in the registry, the rank `TrackDelta::set_rank` gives, so that the world
    /// applies its buffers at step 1c by that rank, without a search. A set the context does
    /// not receive is `None`. With them, what was made as the copies were placed, which the
    /// world takes as it is, never making it again: the changed fields of each copy, all
    /// cleared; the rank of each copy by the identity of its set; the list of the sets
    /// changed, empty, its room reserved for every set.
    pub fn into_parts(mut self) -> (CopySlots, Vec<FieldBits>, CopyRanks, Vec<usize>) {
        self.clear_changed();
        (self.sets, self.changed, self.ranks, self.touched)
    }

    /// The rank of the copy of `set`: one read of the table, never a walk of the copies.
    fn rank_of(&self, set: &'static SettingSetDecl) -> Option<usize> {
        self.ranks.get(&set.identity()).copied()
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

    /// Clears the changed fields of every set: done at each step 1c, before the buffer. Only
    /// the sets a buffer changed since the last call are touched: nothing when nothing
    /// changed, whatever the count of sets.
    pub fn clear_changed(&mut self) {
        for at in self.touched.drain(..) {
            if let Some(changed) = self.changed.get_mut(at) {
                changed.clear();
            }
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
            // A kind that does not fit cannot come from the registry, which wrote the value
            // from this very set; the entry then stays in the buffer, unapplied.
            let was_clear = changed.is_clear();
            let applied = delta.apply_set(run, &mut **copy, changed);
            debug_assert!(applied.is_ok(), "a published value fits its copy");
            // A set marked for the first time since the last clearing: the room was reserved
            // as its copy was placed, so the push never allocates.
            if was_clear && !changed.is_clear() {
                self.touched.push(at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile};
    use t3dd_reflect::Reflect;

    use super::*;
    use crate::Settings;
    use crate::decl::DefaultContext;

    /// A set of one field a buffer changes.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "copies.probe", version = 1, default)]
    #[settings(domain = "copies", group = none)]
    struct ProbeSettings {
        /// A count.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        count: u32,
    }

    /// A second set of one field.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "copies.other", version = 1, default)]
    #[settings(domain = "copies", group = none)]
    struct OtherSettings {
        /// A size.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 2, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        size: u32,
    }

    /// A third set, which no copy holds.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "copies.absent", version = 1, default)]
    #[settings(domain = "copies", group = none)]
    struct AbsentSettings {
        /// A depth.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 3, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        depth: u32,
    }

    /// The default copy of `set`.
    fn copy_of(set: &'static SettingSetDecl) -> Box<dyn SettingSetValue> {
        (set.new_default)(&DefaultContext {
            host: HostKind::Game,
            profile: HostProfile::Development,
        })
    }

    /// `count` copies of the probe set, one at each rank: they stand for as many sets.
    fn copies(count: usize) -> PublishedCopies {
        let mut copies = PublishedCopies::default();
        for rank in 0..count {
            copies.push(rank, copy_of(ProbeSettings::DECL));
        }
        copies
    }

    /// A buffer that changes the field of `set`, at each of `ranks`, to `value`.
    fn delta_of(set: &'static SettingSetDecl, ranks: &[usize], value: u64) -> TrackDelta {
        let mut delta = TrackDelta::with_capacity(ranks.len());
        delta.reset(PublishTarget::Track(TrackId::from_raw(0)), 1);
        for &rank in ranks {
            delta.push(
                rank,
                set,
                (FieldIndex(0), None),
                SettingValue::Unsigned(value),
            );
        }
        delta.finish();
        delta
    }

    /// A buffer that changes the field of the probe set at each of `ranks`.
    fn delta(ranks: &[usize], value: u64) -> TrackDelta {
        delta_of(ProbeSettings::DECL, ranks, value)
    }

    #[test]
    fn a_set_named_finds_its_copy_and_its_changed_fields_by_its_rank() {
        // Two sets at ranks apart, holes between them: each named finds its own copy and its
        // own changed fields; a set no copy holds finds nothing.
        let mut copies = PublishedCopies::default();
        copies.push(2, copy_of(ProbeSettings::DECL));
        copies.push(5, copy_of(OtherSettings::DECL));
        copies.apply_delta(&mut delta_of(OtherSettings::DECL, &[5], 9));
        let read = |set| copies.get(set).map(|copy| copy.read(FieldIndex(0)));
        assert!(matches!(
            read(ProbeSettings::DECL),
            Some(SettingValue::Unsigned(1))
        ));
        assert!(matches!(
            read(OtherSettings::DECL),
            Some(SettingValue::Unsigned(9))
        ));
        assert!(read(AbsentSettings::DECL).is_none());
        let changed = |set| copies.changed(set).map(FieldBits::is_clear);
        assert_eq!(changed(ProbeSettings::DECL), Some(true));
        assert_eq!(changed(OtherSettings::DECL), Some(false));
        assert_eq!(changed(AbsentSettings::DECL), None);
    }

    #[test]
    fn the_parts_taken_with_the_copies_are_those_made_as_they_were_placed() {
        // Two sets at ranks apart, holes between them, one changed by a buffer: the table
        // handed over with the copies gives each set the rank of its copy, and nothing for a
        // set no copy holds; the changed fields come cleared, one per copy, sized to its set;
        // the list of the sets changed comes empty, its room reserved for every set.
        let mut copies = PublishedCopies::default();
        copies.push(2, copy_of(ProbeSettings::DECL));
        copies.push(5, copy_of(OtherSettings::DECL));
        copies.apply_delta(&mut delta_of(OtherSettings::DECL, &[5], 9));
        let (sets, changed, ranks, touched) = copies.into_parts();
        assert_eq!(sets.len(), 6);
        assert_eq!(changed.len(), 6);
        assert!(changed.iter().all(FieldBits::is_clear));
        for (copy, bits) in sets.iter().zip(&changed) {
            let fields = copy.as_ref().map_or(0, |copy| copy.decl().settings.len());
            assert_eq!(bits, &FieldBits::for_fields(fields));
        }
        assert!(touched.is_empty());
        assert!(touched.capacity() >= sets.len());
        assert_eq!(ranks.len(), 2);
        for (at, copy) in sets.iter().enumerate() {
            if let Some(copy) = copy {
                assert_eq!(ranks.get(&copy.decl().identity()), Some(&at), "rank {at}");
            }
        }
        assert_eq!(ranks.get(&ProbeSettings::DECL.identity()), Some(&2));
        assert_eq!(ranks.get(&OtherSettings::DECL.identity()), Some(&5));
        assert_eq!(ranks.get(&AbsentSettings::DECL.identity()), None);
    }

    #[test]
    fn two_sets_have_two_identities_and_one_set_one() {
        // The identity tells two sets apart, and gives one set the same key each time.
        assert_eq!(
            ProbeSettings::DECL.identity(),
            ProbeSettings::DECL.identity()
        );
        assert_ne!(
            ProbeSettings::DECL.identity(),
            OtherSettings::DECL.identity()
        );
    }

    #[test]
    fn a_clearing_touches_only_the_sets_a_buffer_changed() {
        // Nothing changed: no set cleared, whatever their count; k sets changed: k cleared,
        // each once even when two buffers change it, whatever the count of sets.
        for count in [1, 8, 512] {
            let mut copies = copies(count);
            assert!(copies.touched.is_empty(), "{count} sets, nothing changed");
            let ranks: Vec<usize> = [0, count / 2, count - 1]
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            for value in [2, 3] {
                copies.apply_delta(&mut delta(&ranks, value));
            }
            for (rank, changed) in copies.changed.iter().enumerate() {
                assert_eq!(changed.is_clear(), !ranks.contains(&rank), "rank {rank}");
            }
            assert_eq!(copies.touched, ranks, "{count} sets");
            copies.clear_changed();
            assert!(copies.changed.iter().all(FieldBits::is_clear));
            assert!(copies.touched.is_empty(), "{count} sets, cleared already");
        }
    }

    #[test]
    fn a_step_that_clears_and_applies_allocates_nothing() {
        // Every set changed at each step, the most the list of the sets changed holds: neither
        // the clearing nor the application allocates.
        let count = 64;
        let mut copies = copies(count);
        let ranks: Vec<usize> = (0..count).collect();
        let mut deltas: Vec<TrackDelta> = (2..6).map(|value| delta(&ranks, value)).collect();
        let allocations = allocation_counter::measure(|| {
            for delta in &mut deltas {
                copies.clear_changed();
                copies.apply_delta(delta);
            }
            copies.clear_changed();
        })
        .count_total;
        assert_eq!(allocations, 0);
        assert!(copies.changed.iter().all(FieldBits::is_clear));
    }
}

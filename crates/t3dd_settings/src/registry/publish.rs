//! What leaves the registry for the worlds: a version of the changed values, one buffer per
//! world (or output, or user profile), applied at step 1c by the owner of the world through
//! `SettingsPublisher`, without resolution, lookup or allocation
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/167-reglages-lire-sans-cout.md` §3.9, §3.10).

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

/// One changed field: its value, or its origin alone.
#[derive(Clone, Debug)]
struct DeltaEntry {
    set_rank: u32,
    set: &'static SettingSetDecl,
    field: FieldIndex,
    /// For a setting per key: the rank of its key.
    key: Option<u32>,
    /// The new value; `None` when the value stays and its origin alone moved.
    value: Option<SettingValue>,
    /// Whether the value comes from the rule of the setting.
    by_rule: bool,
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
            target: PublishTarget::Track(TrackId::MAIN),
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
        (value, by_rule): (Option<SettingValue>, bool),
    ) {
        self.entries.push(DeltaEntry {
            set_rank: t3dd_base::saturated_u32(set_rank),
            set,
            field,
            key,
            value,
            by_rule,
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
        for value in self.entries.drain(..).filter_map(|entry| entry.value) {
            crate::registry::release_into(value, released);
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

    /// The count of changed fields, those whose origin alone moved included.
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

    /// The entries of the `run`-th set with changed fields.
    fn run(&self, run: usize) -> &[DeltaEntry] {
        self.runs
            .get(run)
            .and_then(|&(start, end)| self.entries.get(start..end))
            .unwrap_or_default()
    }

    /// Whether the `run`-th set holds a value that moved: otherwise only the origin of its
    /// values did, and nothing that follows its values has anything to read again.
    pub fn moves_values(&self, run: usize) -> bool {
        self.run(run).iter().any(|entry| entry.value.is_some())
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
    /// with `None`, that of the field itself. `None` when this buffer moves no such value.
    pub fn value_of_key(
        &self,
        set: &'static SettingSetDecl,
        field: FieldIndex,
        key: Option<u32>,
    ) -> Option<&SettingValue> {
        self.entries
            .iter()
            .find(|entry| core::ptr::eq(entry.set, set) && entry.field == field && entry.key == key)
            .and_then(|entry| entry.value.as_ref())
    }

    /// Applies the `run`-th set to `target`, its published copy: each changed field is moved
    /// in, its former value moved out into this buffer, and its bit marked in `changed`; a
    /// field whose origin alone moved is neither written nor marked.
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
            let Some(value) = &mut entry.value else {
                continue;
            };
            match entry.key.and_then(|key| usize::try_from(key).ok()) {
                Some(key) => target.write_keyed(entry.field, key, value)?,
                None => target.swap(entry.field, value)?,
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
    /// The fields of each copy whose value comes from the rule of their setting
    /// (`Position::by_rule`): a state, kept from one buffer to the next, never a change. A
    /// setting per key has an origin per key, which its one bit cannot say: it stays clear.
    by_rule: Vec<FieldBits>,
    /// The rank of the copy of each set, by the address of its declaration
    /// (`SettingSetDecl::address`), made as the copies are placed: a reader that names a set finds its copy without a search.
    ranks: FastMap<usize, usize>,
    /// The rank of each set whose changed bits a buffer raised, once each, since the last
    /// `clear_changed`: the next one clears these sets only, never a walk of every set. Room
    /// for every set is reserved as the copies are placed: applying a buffer never grows it.
    touched: Vec<usize>,
    /// The lines of the file of a context born that its reading, its check or the check of
    /// their set refused, each with the path of its file.
    refused: Vec<(Box<str>, crate::source::FileError)>,
}

impl PublishedCopies {
    /// The lines of the file of the context born (its scene, the file of its user profile)
    /// that were refused, each with the path of its file and at its place: first those its
    /// reading and its check refused (a value out of its bounds, a setting of another scope), then
    /// those the check of their set refused
    /// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// points 40 (d), 43 (a) and 47 (c)): what a reload of the same file answers. Empty in the
    /// common case, and then nothing is allocated.
    pub fn refused(&self) -> &[(Box<str>, crate::source::FileError)] {
        &self.refused
    }

    /// Writes each refusal of the birth to the journal, each fault on its own line, at its
    /// place in its file: no answer takes them, the journal says them. The one writing of
    /// these refusals, which each owner that installs copies born of a file calls before it
    /// keeps them.
    pub fn journal_refused(&self) {
        for (path, refused) in &self.refused {
            let mut said = |at: crate::source::FilePosition, message: &str| {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "{}: {}:{}:{}: {}",
                    refused.code.as_str(),
                    &**path,
                    at.line,
                    at.column,
                    message
                );
            };
            said(refused.at, &refused.message);
            refused.write_further(&mut said);
        }
    }

    /// Forgets the refusals of the birth, their room given back: what an owner that keeps the
    /// copies past their reading does once it has read them (a world, which keeps its copies
    /// to its end).
    pub fn forget_refused(&mut self) {
        self.refused = Vec::new();
    }

    /// Takes the refusals of a birth, those `refused` holds from `from` on.
    pub(crate) fn take_refused(
        &mut self,
        refused: &mut crate::registry::build::RefusedLines,
        from: usize,
    ) {
        if from < refused.len() {
            self.refused
                .extend(refused.drain(from..).map(|(path, _, error)| (path, error)));
        }
    }

    /// Places the copy of the set of rank `rank`, none of its fields marked changed, the
    /// fields `by_rule` given by their rules.
    pub(crate) fn push(&mut self, rank: usize, copy: Box<dyn SettingSetValue>, by_rule: FieldBits) {
        while self.sets.len() <= rank {
            self.sets.push(None);
            self.changed.push(FieldBits::for_fields(0));
            self.by_rule.push(FieldBits::for_fields(0));
        }
        if let (Some(slot), Some(changed), Some(held_by_rule)) = (
            self.sets.get_mut(rank),
            self.changed.get_mut(rank),
            self.by_rule.get_mut(rank),
        ) {
            *held_by_rule = by_rule;
            *changed = FieldBits::for_fields(copy.decl().settings.len());
            self.ranks.insert(copy.decl().address(), rank);
            *slot = Some(copy);
        }
        self.touched
            .reserve(self.sets.len().saturating_sub(self.touched.len()));
    }

    /// The copies, one per set received.
    pub fn sets(&self) -> impl Iterator<Item = &dyn SettingSetValue> {
        self.sets.iter().flatten().map(|copy| &**copy)
    }

    /// The copies, one per set received, each with its fields whose value comes from the rule
    /// of their setting: what tells a value written from the same value given by the rule.
    pub fn sets_with_origin(&self) -> impl Iterator<Item = (&dyn SettingSetValue, &FieldBits)> {
        self.sets
            .iter()
            .zip(&self.by_rule)
            .filter_map(|(copy, by_rule)| Some((copy.as_deref()?, by_rule)))
    }

    /// The fields of `set` whose value comes from the rule of their setting; the field of a
    /// setting per key is never among them.
    pub fn by_rule(&self, set: &'static SettingSetDecl) -> Option<&FieldBits> {
        self.by_rule.get(self.rank_of(set)?)
    }

    /// Takes the copies, indexed by the rank of their set in the registry, the rank
    /// `TrackDelta::set_rank` gives, for an owner that ranges them itself (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §4); a
    /// set the context does not receive is `None`. A world keeps the whole `PublishedCopies`
    /// instead, and applies its buffers at step 1c through `apply_run`.
    pub fn into_sets(self) -> Vec<Option<Box<dyn SettingSetValue>>> {
        self.sets
    }

    /// The count of the places of the copies: one per rank, up to the last set received.
    pub fn places(&self) -> usize {
        self.sets.len()
    }

    /// The rank of the copy of `set`: one read of the table, never a walk of the copies.
    pub fn rank_of(&self, set: &'static SettingSetDecl) -> Option<usize> {
        self.ranks.get(&set.address()).copied()
    }

    /// The copy of `set` and its fields the buffers applied since the last `clear_changed`
    /// changed: one read of the table.
    pub fn get_with_changed(
        &self,
        set: &'static SettingSetDecl,
    ) -> Option<(&dyn SettingSetValue, &FieldBits)> {
        let at = self.rank_of(set)?;
        Some((self.sets.get(at)?.as_deref()?, self.changed.get(at)?))
    }

    /// Applies the `run`-th set of `delta` to its copy, keeps the origin of each field it
    /// holds, and marks its changed fields (a field whose origin alone moved is none), the
    /// fields written before a refusal included; the rank of the set and its declaration, or
    /// the refusal; `None` when no copy holds that set. Without allocation: the room of the
    /// sets changed was reserved as the copies were placed.
    pub fn apply_run(
        &mut self,
        delta: &mut TrackDelta,
        run: usize,
    ) -> Option<(usize, Result<&'static SettingSetDecl, KindMismatch>)> {
        let at = delta.set_rank(run)?;
        let (Some(Some(copy)), Some(changed), Some(by_rule)) = (
            self.sets.get_mut(at),
            self.changed.get_mut(at),
            self.by_rule.get_mut(at),
        ) else {
            return None;
        };
        for entry in delta.run(run).iter().filter(|entry| entry.key.is_none()) {
            by_rule.put(entry.field, entry.by_rule);
        }
        let was_clear = changed.is_clear();
        let applied = delta.apply_set(run, &mut **copy, changed);
        // A set marked for the first time since the last clearing.
        if was_clear && !changed.is_clear() {
            self.touched.push(at);
        }
        let decl = copy.decl();
        Some((at, applied.map(|()| decl)))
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

    /// Clears the changed fields of the sets a buffer changed since the last call, and only
    /// those: done by the owner that keeps these copies, an output stage at the start of each
    /// image before the buffers of its mailbox, a world at step 1c before the buffer of its
    /// version. Nothing when nothing changed, whatever the count of sets.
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
            // A kind that does not fit cannot come from the registry, which wrote the value
            // from this very set; the entry then stays in the buffer, unapplied.
            let applied = self.apply_run(delta, run);
            debug_assert!(
                applied.is_none_or(|(_, written)| written.is_ok()),
                "a published value fits its copy"
            );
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
            copies.push(rank, copy_of(ProbeSettings::DECL), FieldBits::for_fields(1));
        }
        copies
    }

    /// A buffer that changes the field of `set`, at each of `ranks`, to `value`.
    fn delta_of(set: &'static SettingSetDecl, ranks: &[usize], value: u64) -> TrackDelta {
        let mut delta = TrackDelta::with_capacity(ranks.len());
        delta.reset(PublishTarget::Track(TrackId::MAIN), 1);
        for &rank in ranks {
            delta.push(
                rank,
                set,
                (FieldIndex(0), None),
                (Some(SettingValue::Unsigned(value)), false),
            );
        }
        delta.finish();
        delta
    }

    /// A buffer that changes the field of the probe set at each of `ranks`.
    fn delta(ranks: &[usize], value: u64) -> TrackDelta {
        delta_of(ProbeSettings::DECL, ranks, value)
    }

    /// Two sets at ranks apart, holes between them: the probe set at rank 2, the other at rank
    /// 5, changed to 9 by a buffer.
    fn two_copies_apart() -> PublishedCopies {
        let mut copies = PublishedCopies::default();
        copies.push(2, copy_of(ProbeSettings::DECL), FieldBits::for_fields(1));
        copies.push(5, copy_of(OtherSettings::DECL), FieldBits::for_fields(1));
        copies.apply_delta(&mut delta_of(OtherSettings::DECL, &[5], 9));
        copies
    }

    #[test]
    fn a_set_named_finds_its_copy_and_its_changed_fields_by_its_rank() {
        // Two sets at ranks apart, holes between them: each named finds its own copy and its
        // own changed fields; a set no copy holds finds nothing.
        let copies = two_copies_apart();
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
    fn the_copies_taken_are_those_placed_each_at_the_rank_of_its_set() {
        // Two sets at ranks apart, holes between them, one changed by a buffer: the copies
        // taken are indexed by the rank of their set, each the copy placed there with the
        // values the buffer wrote, and nothing at a rank no copy was placed at.
        let copies = two_copies_apart();
        let sets = copies.into_sets();
        assert_eq!(sets.len(), 6);
        for (at, copy) in sets.iter().enumerate() {
            let decl = copy.as_ref().map(|copy| copy.decl());
            match at {
                2 => assert!(decl.is_some_and(|decl| core::ptr::eq(decl, ProbeSettings::DECL))),
                5 => assert!(decl.is_some_and(|decl| core::ptr::eq(decl, OtherSettings::DECL))),
                _ => assert!(decl.is_none(), "rank {at}"),
            }
        }
        let read = |at: usize| {
            sets.get(at)
                .and_then(Option::as_ref)
                .map(|copy| copy.read(FieldIndex(0)))
        };
        assert!(matches!(read(2), Some(SettingValue::Unsigned(1))));
        assert!(matches!(read(5), Some(SettingValue::Unsigned(9))));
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
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            for delta in &mut deltas {
                copies.clear_changed();
                copies.apply_delta(delta);
            }
            copies.clear_changed();
        });
        assert_eq!(allocations, 0);
        assert!(copies.changed.iter().all(FieldBits::is_clear));
    }
}

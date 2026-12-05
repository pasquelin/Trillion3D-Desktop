//! The settings, seen from the world (docs/design/ecs.md §3.10; `reglages.md` §3.9): each set
//! a system of the world reads is a resource of the world, its published copy, placed when its
//! module is installed. A version of the settings is applied at step 1c of the step, in the
//! node of the boundary: the changed fields of each copy are written, the version of the
//! copies raised to the version of that node, which wakes the systems that read them, and the
//! former texts leave in the buffer, to be freed off the frame. No resolution and no lookup by
//! name there: the buffer is ranged by the rank of the set.

use core::sync::atomic::Ordering;

use t3dd_collections::FastMap;
use t3dd_settings::{
    FieldBits, KindMismatch, PublishedCopies, SettingSetDecl, SettingSetValue, SettingsPublisher,
    TrackDelta,
};

use t3dd_base::HasErrorCode;

use crate::entity::world::World;
use crate::registry::error::EcsError;
use crate::registry::rules::{EcsRules, RulesApplied};
use crate::settings::EcsSettings;

/// What a module of the socle takes from its set of settings when a version changes it: its
/// rules, copied out of the published copy, at the boundary (step 1c, no node running).
type SocleRules = fn(&mut World) -> Result<(), EcsError>;

/// The sets of settings of the modules of the socle a world reads besides its own (`ecs.*`),
/// each with what takes its rules (docs/design/ecs.md amendment 27 point 8). Compared by the
/// address of the declaration of the set (`declaration_address`), once per set applied:
/// nothing when the list is empty, as in this build.
const SOCLE_SETTINGS: [(&SettingSetDecl, SocleRules); 0] = [];

/// The address of a declaration of a set: what tells two sets apart, the key of the table of
/// the copies of a world and of its comparisons to its own sets. It must stay the same rule as
/// the one the published copies use for their table (`declaration_address` in
/// `t3dd_settings`).
fn declaration_address(set: &'static SettingSetDecl) -> usize {
    core::ptr::from_ref(set).addr()
}

/// The copies of the settings of a world, by the rank of their set in the registry, with the
/// fields the last version applied changed and the version of each copy: changing one set
/// wakes only the systems that read it (amendment 23 point 7).
#[derive(Default)]
pub(crate) struct SettingsCopies {
    sets: Vec<Option<Box<dyn SettingSetValue>>>,
    changed: Vec<FieldBits>,
    versions: Vec<u64>,
    /// The rank of each copy by the identity of its set: a reader finds its copy without a
    /// search; made once, when the copies are installed.
    ranks: FastMap<usize, usize>,
    /// The rank of each set whose changed bits a version raised, once each, since the last
    /// clearing: the next one clears these sets only, never a walk of every set. Its room,
    /// one place per set, is reserved when the copies are installed: a version never grows it.
    touched: Vec<usize>,
}

impl SettingsCopies {
    /// The copies of `copies`, at the version `version`, with what the world makes of them
    /// once, at its birth: the changed fields of each copy, cleared; the rank of each copy by
    /// the identity of its set; the list of the sets changed, empty, one place reserved for
    /// each set.
    fn from_published(copies: PublishedCopies, version: u64) -> Self {
        let sets = copies.into_sets();
        let changed = sets
            .iter()
            .map(|copy| {
                FieldBits::for_fields(copy.as_ref().map_or(0, |copy| copy.decl().settings.len()))
            })
            .collect();
        let ranks = sets
            .iter()
            .enumerate()
            .filter_map(|(at, copy)| Some((declaration_address(copy.as_ref()?.decl()), at)))
            .collect();
        Self {
            versions: vec![version; sets.len()],
            touched: Vec::with_capacity(sets.len()),
            sets,
            changed,
            ranks,
        }
    }

    /// The rank of the copy of `set`, if the world reads it.
    fn rank_of(&self, set: &'static SettingSetDecl) -> Option<usize> {
        self.ranks.get(&declaration_address(set)).copied()
    }

    /// Clears the changed fields of the sets a version changed since the last call, and only
    /// those: nothing when nothing changed, whatever the count of sets.
    fn clear_changed(&mut self) {
        for at in self.touched.drain(..) {
            if let Some(bits) = self.changed.get_mut(at) {
                bits.clear();
            }
        }
    }

    /// Writes the `run`-th set of `delta` into its copy, marks its changed fields and, when
    /// it is written whole, raises its version to `version`. The declaration of the set
    /// written; `None` when the world holds no copy of it. Without allocation.
    fn write_run(
        &mut self,
        delta: &mut TrackDelta,
        run: usize,
        version: u64,
    ) -> Option<Result<&'static SettingSetDecl, KindMismatch>> {
        let at = delta.set_rank(run)?;
        let (Some(Some(copy)), Some(bits)) = (self.sets.get_mut(at), self.changed.get_mut(at))
        else {
            return None;
        };
        let was_clear = bits.is_clear();
        let written = delta.apply_set(run, &mut **copy, bits);
        // A set marked for the first time since the last clearing, the fields written before
        // a refusal included: its room was reserved as the copies were placed.
        if was_clear && !bits.is_clear() {
            self.touched.push(at);
        }
        let decl = copy.decl();
        Some(written.map(|()| {
            if let Some(at_version) = self.versions.get_mut(at) {
                *at_version = version;
            }
            decl
        }))
    }
}

impl SettingsPublisher for World {
    /// Step 1c: each changed field written into its copy, without allocation; the version of
    /// the copies raised to the version of the node. When a set of the world's own changed
    /// (`ecs.*`), the world takes its rules from the copies (`World::apply_settings_delta`);
    /// a refusal, never expected of copies the registry judged, is said in the journal in one
    /// line, its code and its text (the setting, the value, the range), formed on the refusal
    /// only; the rules left as they were.
    fn apply_delta(&mut self, delta: &mut TrackDelta) {
        if let Err(refused) = self.apply_settings_delta(delta) {
            t3dd_journal::journal!(
                warn,
                "ecs",
                "{}: the rules of the world drawn from its settings were refused: {}",
                refused.code().as_str(),
                refused.to_string()
            );
        }
    }
}

impl World {
    /// `apply_delta`, which gives its refusal: each changed field written into its copy, then,
    /// when a set of the world's own changed, its rules taken from the copies of its sets
    /// (`World::apply_rules`, judged first, nothing applied by half); a set whose copy the
    /// world does not hold keeps what its rules say. `Ok(None)` when no set of its own
    /// changed. Nothing allocated, but the room of a window of the log that grows, made at the
    /// boundary by `World::apply_rules`.
    pub fn apply_settings_delta(
        &mut self,
        delta: &mut TrackDelta,
    ) -> Result<Option<RulesApplied>, EcsError> {
        let mut socle_changed = [false; SOCLE_SETTINGS.len()];
        let rules = self.write_delta(delta, &mut socle_changed)?;
        let applied = rules.map(|rules| self.apply_rules(&rules)).transpose();
        // The rules of a module of the socle whose set changed, taken once its copy is
        // written, whatever the world's own rules gave (amendment 27 point 8).
        for (&(_, apply), changed) in SOCLE_SETTINGS.iter().zip(socle_changed) {
            if changed {
                apply(self)?;
            }
        }
        applied
    }

    /// Writes the changed fields of `delta` into the copies; the rules of the copies of the
    /// world's own sets when one of them changed. Each set of `SOCLE_SETTINGS` that changed is
    /// said in `socle_changed`, at its rank.
    fn write_delta(
        &mut self,
        delta: &mut TrackDelta,
        socle_changed: &mut [bool],
    ) -> Result<Option<EcsRules>, EcsError> {
        let Ok(mut copies) = self.cells.settings.try_borrow_mut() else {
            // Read elsewhere, by a task through a share. The delta is then left unapplied, and
            // nothing applies it later: the caller gives it back and counts it as applied, so
            // its version would be lost. It does not happen: a delta is applied in the node of
            // the boundary, an exclusive node, while no task holds the copies.
            return Ok(None);
        };
        copies.clear_changed();
        let mut applied = false;
        let mut own_changed = false;
        for run in 0..delta.set_count() {
            match copies.write_run(delta, run, self.version) {
                None => {}
                Some(Ok(decl)) => {
                    applied = true;
                    let address = declaration_address(decl);
                    own_changed |= EcsSettings::SETS
                        .iter()
                        .any(|&own| declaration_address(own) == address);
                    for (&(socle, _), changed) in SOCLE_SETTINGS.iter().zip(&mut *socle_changed) {
                        *changed |= declaration_address(socle) == address;
                    }
                }
                // A set refused (a value out of the bounds of this build): said, never lost
                // in silence; the fields written before the refusal are marked changed.
                Some(Err(_)) => {
                    t3dd_journal::journal!(
                        warn,
                        "ecs",
                        "world.settings_refused: a set of settings could not be applied to the world"
                    );
                }
            }
        }
        if applied {
            self.cells
                .settings_version
                .fetch_max(self.version, Ordering::AcqRel);
        }
        if !own_changed {
            return Ok(None);
        }
        EcsSettings::rules_of_copies(
            &self.given,
            self.rules.facts,
            copies.sets.iter().flatten().map(|copy| &**copy),
        )
        .map(Some)
    }
}

impl World {
    /// Places the copies of the settings the world reads, ranged by the rank of their set:
    /// when the modules of the world are installed, out of a step.
    pub fn install_settings(&mut self, copies: PublishedCopies) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        *self
            .cells
            .settings
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)? = SettingsCopies::from_published(copies, self.version);
        self.cells
            .settings_version
            .fetch_max(self.version, Ordering::AcqRel);
        Ok(())
    }

    /// The highest version at which a copy of the settings of the world changed: a version
    /// of the settings applied (`apply_delta`) or copies installed (`install_settings`), every
    /// set together. One atomic read, no borrow of the copies: what a reader compares once per
    /// step to know whether to read again the copies it follows (`settings_version` then says
    /// which set moved).
    pub fn settings_changed_at(&self) -> crate::change::WorldVersion {
        crate::change::WorldVersion(self.cells.settings_version.load(Ordering::Acquire))
    }

    /// The version of the copy of the settings of `set`: the version of the node that last
    /// applied a change of it; `None` when the world does not read that set. One set, found
    /// under a borrow of the copies (`Busy` while they are written); `settings_changed_at`
    /// gives every set together, by one atomic read.
    pub fn settings_version(
        &self,
        set: &'static SettingSetDecl,
    ) -> Result<Option<crate::change::WorldVersion>, EcsError> {
        let copies = self
            .cells
            .settings
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        Ok(copies
            .rank_of(set)
            .and_then(|at| copies.versions.get(at))
            .map(|&version| crate::change::WorldVersion(version)))
    }

    /// Calls `f` with the copy of the settings of `set` and the fields the last version
    /// applied changed; `false` when the world does not read that set.
    pub fn with_settings(
        &self,
        set: &'static SettingSetDecl,
        f: &mut dyn FnMut(&dyn SettingSetValue, &FieldBits),
    ) -> Result<bool, EcsError> {
        let copies = self
            .cells
            .settings
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let found = copies.rank_of(set).and_then(|at| {
            let copy = copies.sets.get(at)?.as_deref()?;
            Some((copy, copies.changed.get(at)?))
        });
        match found {
            Some((copy, bits)) => {
                f(copy, bits);
                Ok(true)
            }
            None => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile, ModuleName, TrackId};
    use t3dd_reflect::Reflect;
    use t3dd_settings::{
        Address, EntryValue, FieldIndex, PublishTarget, SettingRef, SettingTarget, SettingValue,
        Settings, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry, Source,
        TrackName, VersionOut, WriteRequest,
    };

    use super::*;

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    /// A first set of one field a version changes.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "probe.first", version = 1, default)]
    #[settings(domain = "probe", group = none)]
    struct FirstSettings {
        /// A count.
        #[reflect(range(1..=8), unit = "count(items)")]
        #[setting(default = 4, machine = none, origin = "reasoning: a value of a test",
                  scope = track, sources = "project, session", writer = player)]
        count: u8,
    }

    /// A second set of one field a version changes.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "probe.second", version = 1, default)]
    #[settings(domain = "probe", group = none)]
    struct SecondSettings {
        /// A width.
        #[reflect(range(1..=8), unit = "count(columns)")]
        #[setting(default = 2, machine = none, origin = "reasoning: a value of a test",
                  scope = track, sources = "project, session", writer = player)]
        width: u8,
    }

    /// The buffer of the track that writes `value` into the first field of each of `sets`.
    fn delta_of(
        registry: &mut SettingsRegistry,
        track: TrackId,
        sets: &[&'static SettingSetDecl],
        value: u64,
    ) -> Result<TrackDelta, Box<dyn std::error::Error>> {
        let mut batch = SettingsBatch::new();
        let mut out = VersionOut::new();
        for &set in sets {
            batch.push(
                1,
                SettingsEntry::Write(WriteRequest {
                    target: SettingTarget::Ref(
                        SettingRef {
                            set,
                            field: FieldIndex(0),
                        },
                        Address::Track(TrackName::Id(track)),
                    ),
                    value: EntryValue::Value(SettingValue::Unsigned(value)),
                    source: Source::Session,
                    dry_run: false,
                }),
            );
        }
        let mut version = registry
            .apply_batch(&mut batch, &mut out)
            .ok_or("no version")?;
        Ok(version
            .take_delta(PublishTarget::Track(track))
            .ok_or("no delta")?)
    }

    #[test]
    fn a_clearing_touches_only_the_sets_a_version_changed() -> Outcome {
        // The copies of the two sets of the registry, then copies at further ranks that no
        // version reaches, their changed bits raised: a clearing that walks every set clears
        // them; one that clears the sets changed only leaves them, whatever their count.
        for further in [0, 8, 512] {
            let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
            builder.add_set(ModuleName("probe"), FirstSettings::DECL)?;
            builder.add_set(ModuleName("probe"), SecondSettings::DECL)?;
            let (mut registry, _) = builder.freeze()?;
            let track = TrackId::from_raw(0);
            let mut copies =
                SettingsCopies::from_published(registry.track_born(track, None, None), 0);
            let placed = copies.sets.len();
            for _ in 0..further {
                let mut raised = FieldBits::for_fields(1);
                raised.mark(FieldIndex(0));
                copies.sets.push(None);
                copies.changed.push(raised);
            }
            let raised_kept = |copies: &SettingsCopies| {
                copies
                    .changed
                    .iter()
                    .skip(placed)
                    .all(|bits| !bits.is_clear())
            };
            // Nothing changed: nothing to clear.
            assert!(
                copies.touched.is_empty(),
                "{further} further, nothing changed"
            );
            copies.clear_changed();
            assert!(raised_kept(&copies), "{further} further, nothing changed");
            // k sets changed: k cleared, each once even when it is written twice.
            for (sets, value) in [
                (&[FirstSettings::DECL][..], 5),
                (&[FirstSettings::DECL, SecondSettings::DECL][..], 7),
            ] {
                for value in [value, value + 1] {
                    let mut delta = delta_of(&mut registry, track, sets, value)?;
                    for run in 0..delta.set_count() {
                        assert!(
                            matches!(copies.write_run(&mut delta, run, 1), Some(Ok(_))),
                            "{further} further, run {run} not written"
                        );
                    }
                }
                assert_eq!(copies.touched.len(), sets.len(), "{further} further");
                copies.clear_changed();
                assert!(copies.touched.is_empty(), "{further} further");
                assert!(copies.changed.iter().take(placed).all(FieldBits::is_clear));
                assert!(raised_kept(&copies), "{further} further");
            }
        }
        Ok(())
    }
}

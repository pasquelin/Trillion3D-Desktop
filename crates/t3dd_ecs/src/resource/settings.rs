//! The settings, seen from the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.10; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.9): each set
//! a system of the world reads is a resource of the world, its published copy, placed when its
//! module is installed. A version of the settings is applied at step 1c of the step, in the
//! node of the boundary: the changed fields of each copy are written, the version of the
//! copies raised to the version of that node, which wakes the systems that read them, and the
//! former texts leave in the buffer, to be freed off the frame. No resolution and no lookup by
//! name there: the buffer is ranged by the rank of the set.

use core::ops::Deref;
use core::sync::atomic::Ordering;

use atomic_refcell::AtomicRef;
use t3dd_settings::{
    DeclIndex, FieldBits, KindMismatch, PublishedCopies, SettingSetDecl, SettingSetValue,
    SettingsPublisher, TrackDelta,
};

use t3dd_base::HasErrorCode;

use crate::entity::world::{World, WorldCells};
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::rules::{EcsRules, RulesApplied};
use crate::settings::{EcsRelationSettings, EcsSettings, EcsSpatialSettings};
use crate::stage::SettingsWatched;

/// What a module of the socle takes from its set of settings when a version changes it: its
/// rules, copied out of the published copy, at the boundary (step 1c, no node running).
type SocleRules = fn(&mut World) -> Result<(), EcsError>;

/// The sets of settings of the modules of the socle a world reads besides its own (`ecs.*`),
/// each with what takes its rules (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 8): the placement and
/// the hierarchy (`ecs.spatial.*`), and the rule of each type of link (`ecs.relation.*`,
/// `013-surface-de-commande.md` precision 79 point 1). Compared by the address of the declaration of the set
/// (`SettingSetDecl::address`), once per set applied.
const SOCLE_SETTINGS: &[(&SettingSetDecl, SocleRules)] = &[
    (EcsSpatialSettings::DECL, crate::spatial::take_spatial_rules),
    (EcsRelationSettings::DECL, |world| {
        world.take_relation_rules()
    }),
];

/// Fixed (structure): the sets of the socle `World::install_settings` writes one by one, the
/// placement and the links: `SOCLE_SETTINGS` holds as many, or the compilation stops.
const SOCLE_SETS_INSTALLED: usize = 2;

/// The copies of the settings of a world, by the rank of their set in the registry, with the
/// fields the last version applied changed (`PublishedCopies`, written once in
/// `t3dd_settings`) and the version of each copy: changing one set wakes only the systems that
/// read it (`003-architecture-crates-identites-et-stockage.md` precision 23 point 7).
#[derive(Default)]
pub(crate) struct SettingsCopies {
    copies: PublishedCopies,
    versions: Vec<u64>,
}

impl SettingsCopies {
    /// The copy of the settings of `set`, when the world has one.
    pub(super) fn copy_of(&self, set: &'static SettingSetDecl) -> Option<&dyn SettingSetValue> {
        self.copies.get(set)
    }

    /// The copies of `copies`, at the version `version`, their changed fields cleared and the
    /// refusals of their birth forgotten (written to the journal by the owner that installs
    /// them, `PublishedCopies::journal_refused`; the world keeps its copies to its end).
    fn from_published(mut copies: PublishedCopies, version: u64) -> Self {
        copies.clear_changed();
        copies.forget_refused();
        Self {
            versions: vec![version; copies.places()],
            copies,
        }
    }

    /// Writes the `run`-th set of `delta` into its copy, marks its changed fields and, when
    /// it is written whole with a value that `moved`, raises its version to `version`: an origin
    /// that moves alone wakes no reader. The declaration of the set written; `None` when the
    /// world holds no copy of it. Without allocation.
    fn write_run(
        &mut self,
        delta: &mut TrackDelta,
        (run, moved): (usize, bool),
        version: u64,
    ) -> Option<Result<&'static SettingSetDecl, KindMismatch>> {
        let (at, written) = self.copies.apply_run(delta, run)?;
        if moved
            && written.is_ok()
            && let Some(at_version) = self.versions.get_mut(at)
        {
            *at_version = version;
        }
        Some(written)
    }
}

impl SettingsPublisher for World {
    /// Step 1c: each changed field written into its copy, without allocation; the version of
    /// the copies raised to the version of the node. When a set of the world's own changed
    /// (`ecs.*`), the world takes its rules from the copies (`World::apply_settings_delta`);
    /// a refusal, never expected of copies the registry judged and that no task reads, is said in
    /// the journal in one line, its code and its text (the setting, the value, the range), formed
    /// on the refusal only; the rules left as they were.
    fn apply_delta(&mut self, delta: &mut TrackDelta) {
        if let Err(refused) = self.apply_settings_delta(delta) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "{}: the settings changed were not all taken by the world: {}",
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
    /// changed; `Busy`, the delta left unapplied, while the copies are read elsewhere (a delta is
    /// applied in the node of the boundary, where no task reads them). Nothing allocated, but the
    /// room of a window of the log that grows, made at the boundary by `World::apply_rules`.
    pub fn apply_settings_delta(
        &mut self,
        delta: &mut TrackDelta,
    ) -> Result<Option<RulesApplied>, EcsError> {
        let mut socle_changed = [false; SOCLE_SETTINGS.len()];
        let rules = self.write_delta(delta, &mut socle_changed)?;
        let applied = rules.map(|rules| self.apply_rules(&rules)).transpose();
        // The rules of a module of the socle whose set changed, taken once its copy is
        // written, whatever the world's own rules gave (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 8).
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
        let mut copies = self.cells.settings.exclusive()?;
        copies.copies.clear_changed();
        let mut applied = false;
        let mut own_changed = false;
        for run in 0..delta.set_count() {
            let moved = delta.moves_values(run);
            match copies.write_run(delta, (run, moved), self.version) {
                None => {}
                Some(Ok(decl)) => {
                    // An origin alone concerns the rules of the world only, which say it.
                    applied |= moved;
                    let address = decl.address();
                    own_changed |= EcsSettings::SETS
                        .iter()
                        .any(|&own| own.address() == address);
                    for (&(socle, _), changed) in SOCLE_SETTINGS.iter().zip(&mut *socle_changed) {
                        *changed |= moved && socle.address() == address;
                    }
                }
                // A set refused (a value out of the bounds of this build): said, never lost
                // in silence; the fields written before the refusal are marked changed.
                Some(Err(_)) => {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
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
            copies.copies.sets_with_origin(),
        )
        .map(Some)
    }
}

impl World {
    /// Places the copies of the settings the world reads, ranged by the rank of their set:
    /// when the modules of the world are installed, out of a step. Each set of the socle the
    /// world reads besides its own (`SOCLE_SETTINGS`: `ecs.spatial.*`, `ecs.relation.*`) gives
    /// its rules, taken from its copy, or its defaults when the copies do not hold it, by the
    /// writing a version that changes it uses (`set_spatial_rules`, `RelationSlots::set_rules`),
    /// never a second one here. The world first learns where the key of each of its types of
    /// link sits in its copy of `ecs.relation.*`, by its name in `index`, the index of the names
    /// of the registry that made `copies`: every world given copies, the main one as a track
    /// born later, reads the rules of its links by name. Everything that may refuse is judged
    /// before anything is written: a refusal leaves the world as it was.
    pub fn install_settings(
        &mut self,
        copies: PublishedCopies,
        index: &DeclIndex,
    ) -> Result<(), EcsError> {
        // Every set of the socle is written below: one added to `SOCLE_SETTINGS` stops the
        // compilation until it is.
        const _: () = assert!(SOCLE_SETTINGS.len() == SOCLE_SETS_INSTALLED);
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let slots = self.name_relation_keys(index)?;
        let cells = &self.cells;
        // The copies borrowed first, then the table of the hierarchy written: the last that may
        // refuse. The rules of the links, whose declarations were read with their keys, refuse
        // nothing after it.
        let mut held = cells
            .settings
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        let spatial = EcsSpatialSettings::of_copy(copies.get(EcsSpatialSettings::DECL));
        crate::spatial::set_spatial_rules(cells, spatial)?;
        slots.set_rules(cells, copies.get(EcsRelationSettings::DECL))?;
        *held = SettingsCopies::from_published(copies, self.version);
        cells
            .settings_version
            .fetch_max(self.version, Ordering::AcqRel);
        drop(held);
        self.relation_slots = slots;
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
            .copies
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
        match copies.copies.get_with_changed(set) {
            Some((copy, bits)) => {
                f(copy, bits);
                Ok(true)
            }
            None => Ok(false),
        }
    }
}

/// The settings of the set `S`, as the world of the system has them: its own value of each where
/// it has one, the common one elsewhere (`SystemNeed`). A system that reads them runs again at the
/// step where a version moves a value of the set, and only then: it keeps no track awake. Borrowed
/// in shared mode while it lives.
pub struct SettingsRead<'w, S: 'static> {
    values: Values<'w, S>,
}

/// Where the settings of a `SettingsRead` are.
enum Values<'w, S: 'static> {
    /// In the copy of the world.
    Copy(AtomicRef<'w, S>),
    /// The world holds no copy of the set: the defaults of its declaration.
    Defaults(&'w S),
}

impl<S> Deref for SettingsRead<'_, S> {
    type Target = S;

    fn deref(&self) -> &S {
        match &self.values {
            Values::Copy(values) => values,
            Values::Defaults(values) => values,
        }
    }
}

impl WorldCells {
    /// Whether a copy of one of `sets` moved after the version `last`: one atomic read while no
    /// setting of the world did. Copies held elsewhere count as moved: the run that follows then
    /// says so.
    pub(crate) fn settings_moved(&self, sets: &[SettingsWatched], last: u64) -> bool {
        if self.settings_version.load(Ordering::Acquire) <= last {
            return false;
        }
        let Ok(held) = self.settings.try_borrow() else {
            return true;
        };
        sets.iter().any(|set| {
            held.copies
                .rank_of(set.0)
                .and_then(|at| held.versions.get(at))
                .is_some_and(|&version| version > last)
        })
    }

    /// The copy of the set `set`, of the type `S`; `defaults` for a world that holds none.
    /// `Busy` while the copies are written.
    pub(crate) fn read_settings<'w, S: SettingSetValue>(
        &'w self,
        set: &'static SettingSetDecl,
        defaults: &'w S,
    ) -> Result<SettingsRead<'w, S>, EcsError> {
        let held = self.settings.try_borrow().map_err(|_| EcsError::Busy)?;
        let values = AtomicRef::filter_map(held, |held| {
            t3dd_reflect::value_as::<S>(held.copies.get(set)?)
        })
        .map_or(Values::Defaults(defaults), Values::Copy);
        Ok(SettingsRead { values })
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, TrackId};
    use t3dd_reflect::Reflect;
    use t3dd_settings::test_support::{
        file_origin, file_with_values, registry_of_sets, session_write,
    };
    use t3dd_settings::{
        Address, CombinationError, FactSet, FieldIndex, FileLayer, PublishTarget, SettingRef,
        SettingSetValue, SettingValue, Settings, SettingsBatch, SettingsRegistry, SourceSnapshot,
        TrackName, VersionOut, prepare_source,
    };

    use super::*;

    use t3dd_base::test_support::Outcome;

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

    /// A second set: a width a version changes, and a margin that stays at or under it.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "probe.second", version = 1, default)]
    #[settings(domain = "probe", group = none, check = margin_within_width)]
    struct SecondSettings {
        /// A width.
        #[reflect(range(1..=8), unit = "count(columns)")]
        #[setting(default = 2, machine = none, origin = "reasoning: a value of a test",
                  scope = track, sources = "project, scene, session", writer = player)]
        width: u8,
        /// A margin, at most the width.
        #[reflect(range(0..=8), unit = "count(columns)")]
        #[setting(default = 1, machine = none, origin = "reasoning: a value of a test",
                  scope = track, sources = "project, scene, session", writer = player)]
        margin: u8,
    }

    /// The check of the second set: its margin stays at or under its width.
    fn margin_within_width(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
        CombinationError::unless_at_most(
            set,
            (SecondSettings::MARGIN.field, SecondSettings::WIDTH.field),
            CombinationError {
                settings: &["probe.margin", "probe.width"],
                reason: "the margin stays at or under the width",
            },
        )
    }

    /// The buffer of the track that writes `value` into the first field of each of `sets`.
    fn delta_of(
        registry: &mut SettingsRegistry,
        track: TrackId,
        sets: &[&'static SettingSetDecl],
        value: u64,
    ) -> Outcome<TrackDelta> {
        let mut batch = SettingsBatch::new();
        let mut out = VersionOut::new();
        for &set in sets {
            batch.push(
                1,
                session_write(
                    SettingRef {
                        set,
                        field: FieldIndex(0),
                    },
                    Address::Track(TrackName::Id(track)),
                    SettingValue::Unsigned(value),
                ),
            );
        }
        let mut version = registry
            .apply_batch(&mut batch, &mut out)
            .ok_or("no version")?;
        Ok(version
            .take_delta(PublishTarget::Track(track))
            .ok_or("no delta")?)
    }

    /// A registry of the two sets of the tests, and a track born of it with the scene that
    /// gives `scene`.
    fn born_with(
        scene: &[(&str, SettingValue)],
    ) -> Outcome<(SettingsRegistry, TrackId, PublishedCopies)> {
        let mut registry = registry_of_sets(
            HostKind::Game,
            &[
                ("probe", FirstSettings::DECL),
                ("probe", SecondSettings::DECL),
            ],
            FactSet::new(),
            None,
        )?;
        let track = TrackId::MAIN;
        let parsed = file_with_values(
            registry.decl_index(),
            file_origin(FileLayer::Scene(track), "scenes/probe.toml"),
            scene,
        );
        let prepared = prepare_source(&SourceSnapshot::default(), parsed);
        let copies = registry.track_born(track, None, Some(prepared));
        Ok((registry, track, copies))
    }

    /// A registry of the two sets of the tests, and a track born of it without a scene.
    fn born() -> Outcome<(SettingsRegistry, TrackId, PublishedCopies)> {
        born_with(&[])
    }

    #[test]
    fn copies_born_hold_every_set_at_the_version_given_nothing_changed() -> Outcome {
        // Copies born with a refused line of their scene, then changed by a buffer before the
        // world took them: the world takes them at its version, every set, none of their
        // fields marked, the refusal of their birth forgotten.
        let (mut registry, track, mut copies) =
            born_with(&[("probe.margin", SettingValue::Unsigned(5))])?;
        assert_eq!(copies.refused().len(), 1, "{:?}", copies.refused());
        copies.apply_delta(&mut delta_of(
            &mut registry,
            track,
            &[FirstSettings::DECL],
            5,
        )?);
        assert!(
            copies
                .changed(FirstSettings::DECL)
                .is_some_and(|bits| !bits.is_clear())
        );
        let world = SettingsCopies::from_published(copies, 3);
        assert_eq!(world.versions.len(), world.copies.places());
        assert!(world.versions.iter().all(|&version| version == 3));
        for set in [FirstSettings::DECL, SecondSettings::DECL] {
            let (_, changed) = world.copies.get_with_changed(set).ok_or("a copy")?;
            assert!(changed.is_clear(), "{} marked at its birth", set.type_name);
        }
        assert!(world.copies.refused().is_empty());
        Ok(())
    }

    #[test]
    fn a_write_raises_the_version_of_the_set_written_only() -> Outcome {
        // A version that writes the first set: its copy at the version of the write, its
        // field marked; the second set left at the version of the birth. (A refused write,
        // which leaves the version, cannot come from the registry: its kinds fit their sets.)
        let (mut registry, track, copies) = born()?;
        let mut world = SettingsCopies::from_published(copies, 1);
        let mut delta = delta_of(&mut registry, track, &[FirstSettings::DECL], 6)?;
        for run in 0..delta.set_count() {
            let moved = delta.moves_values(run);
            let written = world.write_run(&mut delta, (run, moved), 9);
            assert!(matches!(written, Some(Ok(decl)) if core::ptr::eq(decl, FirstSettings::DECL)));
        }
        let version_of = |set| {
            world
                .copies
                .rank_of(set)
                .and_then(|at| world.versions.get(at))
        };
        assert_eq!(version_of(FirstSettings::DECL), Some(&9));
        assert_eq!(version_of(SecondSettings::DECL), Some(&1));
        let (copy, changed) = world
            .copies
            .get_with_changed(FirstSettings::DECL)
            .ok_or("a copy")?;
        assert!(matches!(
            copy.read(FieldIndex(0)),
            SettingValue::Unsigned(6)
        ));
        assert!(!changed.is_clear());
        Ok(())
    }

    /// What the system of the tests read: how many runs, and the last count.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Resource)]
    #[reflect(name = "probe.followed", version = 1, default)]
    struct Followed {
        runs: u32,
        count: u8,
    }

    static FOLLOWED: crate::ResourceSet = crate::ResourceSet {
        module: "probe",
        resources: &[<Followed as crate::Resource>::DECL],
        events: &[],
    };

    /// Follows the first set.
    #[crate::system(module = "probe")]
    fn follow(
        settings: SettingsRead<'_, FirstSettings>,
        mut followed: crate::ResourceWrite<'_, Followed>,
    ) -> Result<(), EcsError> {
        followed.runs += 1;
        followed.count = settings.count;
        Ok(())
    }

    /// A system that reads a set runs again when the copy of its world moves, reads the value of
    /// that world, and sleeps otherwise: a version of another set leaves it, and so does the common
    /// value of a world that has its own. Fault seen failing: the settings not watched.
    #[test]
    fn a_system_follows_the_settings_of_its_world() -> Outcome {
        let mut world =
            crate::TestWorld::new(&[], &[&FOLLOWED], &crate::test_support::test_rules())?;
        world.insert_resource(Followed::default())?;
        let followed = |world: &mut crate::TestWorld| -> Outcome<(u32, u8)> {
            world.run(&FOLLOW)?;
            let seen = *world.resource::<Followed>()?;
            Ok((seen.runs, seen.count))
        };
        // Without a copy, the defaults; then the copy, which wakes it.
        assert_eq!(followed(&mut world)?, (1, 4));
        let (mut registry, track, copies) = born()?;
        let mut boundary = |world: &mut crate::TestWorld,
                            write: Option<(Address, &'static SettingSetDecl, u64)>|
         -> Outcome {
            let step = crate::change::VersionRange::after(world.version(), 1);
            world.open_step_untimed(step)?;
            if let Some((address, set, value)) = write {
                let mut batch = SettingsBatch::new();
                let field = FieldIndex(0);
                let value = SettingValue::Unsigned(value);
                batch.push(1, session_write(SettingRef { set, field }, address, value));
                let mut version = registry.apply_batch(&mut batch, &mut VersionOut::new());
                let delta = version
                    .as_mut()
                    .and_then(|version| version.take_delta(PublishTarget::Track(track)));
                if let Some(mut delta) = delta {
                    world.apply_settings_delta(&mut delta)?;
                }
            }
            world.written_in(step, &crate::change::NodeSet::with_capacity(1));
            Ok(())
        };
        boundary(&mut world, None)?;
        world.install_settings(copies, &DeclIndex::default())?;
        assert_eq!(followed(&mut world)?.1, 4);
        let runs = followed(&mut world)?.0;
        let own = Address::Track(TrackName::Id(track));
        boundary(&mut world, Some((own, SecondSettings::DECL, 5)))?;
        assert_eq!(followed(&mut world)?, (runs, 4));
        boundary(&mut world, Some((own, FirstSettings::DECL, 6)))?;
        assert_eq!(followed(&mut world)?, (runs + 1, 6));
        boundary(&mut world, Some((Address::Common, FirstSettings::DECL, 2)))?;
        assert_eq!(followed(&mut world)?, (runs + 1, 6));
        Ok(())
    }
}

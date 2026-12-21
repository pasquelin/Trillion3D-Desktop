//! The targets of the modules that reload (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/219-reglages-decision-040-qui-dit-rechargees-les-cibles-dun-module.md`,
//! `001-socle-du-moteur-et-reglages/219-reglages-decision-040-qui-dit-rechargees-les-cibles-dun-module.md`): a setting of a module whose value takes effect at the
//! reload of a resource of the module (`reload(resource("…"))`) or of the module itself
//! (`reload(module)`) waits, its new value resolved but not running, until the module says the
//! target made again with it.
//!
//! - **What the module learns**: node S3 tells it each value of its settings that begins, changes
//!   or ends to wait (`RunningModule::settings_waiting`): from the waits of the common values the
//!   settings service says for each target of the modules (`pending_common_reloads`), at its
//!   installation from the registry, and after a lot that came without the host from the
//!   registry again.
//! - **What it says**: once its resource is made again with those values, from any of its
//!   threads, `ModuleOpener::say_reloaded(target)`, which raises one flag of its entry on the
//!   board and one of the board, without a lock or an allocation; node S3 pushes
//!   `Reloaded { target, module, track: None }` at its next lot lent the service, and the values
//!   run from the node S1 that follows.
//!
//! A module that says nothing leaves its values waiting, as `setting.pending.list` shows them.

use core::sync::atomic::{AtomicU32, Ordering};

use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    Address, FieldIndex, Lookup, ReloadTarget, Reloaded, SettingSetDecl, SettingValue,
    SettingsEntry, SettingsRegistry, TakesEffect,
};

use super::serve::{ServeReport, caught};
use super::{ModuleHost, Phase};
use crate::contract::ServiceContext;
use crate::declarations::ModuleDeclarations;

/// The target of the setting `field` of `set`, when the module says it reloaded: a resource of
/// its own or the module itself; a scene and the host are reloaded by others.
fn module_target(set: &SettingSetDecl, field: usize) -> Option<ReloadTarget> {
    match set.settings.get(field)?.takes_effect {
        TakesEffect::Reload {
            target: target @ (ReloadTarget::Resource(_) | ReloadTarget::Module),
            ..
        } => Some(target),
        _ => None,
    }
}

/// Each target of `targets` once, in the order of its first.
fn distinct(targets: impl Iterator<Item = ReloadTarget>) -> Vec<ReloadTarget> {
    let mut kept: Vec<ReloadTarget> = Vec::new();
    for target in targets {
        if !kept.contains(&target) {
            kept.push(target);
        }
    }
    kept
}

/// One target a module's settings declare, and the life of the module that said it reloaded
/// since node S3 last pushed it: 0 for none.
#[derive(Debug)]
struct ReloadFlag {
    target: ReloadTarget,
    said: AtomicU32,
}

impl ReloadFlag {
    /// The flag of `target`, not said.
    fn new(target: ReloadTarget) -> Self {
        Self {
            target,
            said: AtomicU32::new(0),
        }
    }
}

/// The targets a module's settings declare, each once, made at the declaration of the host.
#[derive(Debug)]
pub(crate) struct ReloadFlags {
    flags: Box<[ReloadFlag]>,
}

impl ReloadFlags {
    /// The distinct targets the settings of `declarations` take effect at the reload of, that
    /// the module says itself.
    pub(crate) fn of(declarations: &ModuleDeclarations) -> Self {
        let targets = declarations.setting_sets().iter().flat_map(|set| {
            (0..set.settings.len()).filter_map(move |field| module_target(set, field))
        });
        Self {
            flags: distinct(targets).into_iter().map(ReloadFlag::new).collect(),
        }
    }

    /// The targets, in the order of their first setting.
    pub(crate) fn targets(&self) -> impl Iterator<Item = ReloadTarget> + '_ {
        self.flags.iter().map(|flag| flag.target)
    }

    /// The flag of `target`, when it is one of these.
    fn flag(&self, target: ReloadTarget) -> Option<&ReloadFlag> {
        self.flags.iter().find(|flag| flag.target == target)
    }

    /// Notes `target` said reloaded by the life `instance` (never 0): whether it is one of these.
    /// The lives only grow: the greater number stays, so that a late word of a life that ended
    /// never covers the word of a later one.
    pub(crate) fn say(&self, target: ReloadTarget, instance: u32) -> bool {
        self.flag(target)
            .map(|flag| flag.said.fetch_max(instance, Ordering::AcqRel))
            .is_some()
    }

    /// Forgets `target` said by the life `instance`, which ended before node S3 pushed it: only
    /// its own word, never one a later life said since.
    pub(crate) fn unsay(&self, target: ReloadTarget, instance: u32) {
        if let Some(flag) = self.flag(target) {
            let _ = flag
                .said
                .compare_exchange(instance, 0, Ordering::AcqRel, Ordering::Acquire);
        }
    }

    /// Forgets every target said: at the end and at the beginning of a life.
    pub(crate) fn clear(&self) {
        for flag in &self.flags {
            flag.said.store(0, Ordering::Release);
        }
    }

    /// Takes each target said by the life `living`, and gives it to `push`; a word of another
    /// life is dropped. A target `push` refuses is said again, and the walk stops there:
    /// whether every target said was taken. One load per target not said; without a living
    /// life, nothing (its next life begins with no word).
    fn take_said(&self, living: u32, mut push: impl FnMut(ReloadTarget) -> bool) -> bool {
        if living == 0 {
            return true;
        }
        for flag in &self.flags {
            if flag.said.load(Ordering::Relaxed) == 0 {
                continue;
            }
            let said = flag.said.swap(0, Ordering::AcqRel);
            if said != living {
                continue;
            }
            if !push(flag.target) {
                // Said again by its life, unless a word of a later one came meanwhile.
                let _ = flag
                    .said
                    .compare_exchange(0, said, Ordering::AcqRel, Ordering::Acquire);
                return false;
            }
        }
        true
    }
}

/// The distinct targets of every module of `flags`, which node S3 reads the waits of.
pub(crate) fn every_target<'a>(
    flags: impl Iterator<Item = &'a ReloadFlags>,
) -> Box<[ReloadTarget]> {
    distinct(flags.flat_map(ReloadFlags::targets)).into_boxed_slice()
}

impl ModuleHost {
    /// Node S3, a pass lent `service`: pushes each target a module said reloaded since the last
    /// pass (`ModuleOpener::say_reloaded`), as `Reloaded` of that module for every world; the
    /// values that waited for it run from the next node S1. A queue of the service full keeps
    /// the rest said, for the next lot, and wakes the node. At rest, the load of one flag; the
    /// count of the targets pushed.
    pub(super) fn say_module_reloads(&self, service: &mut SettingsService) -> u32 {
        if !self.board.take_reloads_said() {
            return 0;
        }
        let mut pushed = 0_u32;
        for entry in &self.board.entries {
            let module = entry.name;
            let all = entry.reloads.take_said(entry.living(), |target| {
                let said = service
                    .push(SettingsEntry::Reloaded(Reloaded {
                        target,
                        module: Some(module),
                        track: None,
                    }))
                    .is_ok();
                pushed = pushed.saturating_add(u32::from(said));
                said
            });
            if !all {
                self.board.reloads_said_again();
                break;
            }
        }
        pushed
    }

    /// Node S3: tells each module running the values of its settings whose wait for one of its
    /// targets began, changed or ended in this lot (`pending_common_reloads`), with the value
    /// that waits, or none. A panic of the module turns it off, as `settings_changed`.
    pub(super) fn tell_module_waits(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        service: &SettingsService,
        report: &mut ServeReport,
    ) {
        let registry = service.registry();
        for at in 0..self.board.reload_targets.len() {
            let target = self.board.reload_targets[at];
            for wait in service.pending_common_reloads(target) {
                let Some((set, field)) = registry.decl_index().location(wait.key) else {
                    continue;
                };
                let Some(place) = self.owner_of_set(set) else {
                    continue;
                };
                self.tell_wait(
                    place,
                    (set, field),
                    wait.value.as_ref(),
                    ctx,
                    registry,
                    report,
                );
            }
        }
    }

    /// Tells the module at `place`, from the registry, each setting of its targets whose
    /// effective common value is not the one that runs; with `ends`, each other one too, as
    /// waiting no more. At its installation (without `ends`), and after a lot that came
    /// without the host (with them): off the steady state, a lookup by name per setting.
    pub(super) fn tell_waits_of(
        &mut self,
        place: usize,
        ctx: &mut ServiceContext<'_>,
        registry: &SettingsRegistry,
        ends: bool,
        report: &mut ServeReport,
    ) {
        let sets = self.modules[place].declarations.setting_sets().len();
        for set_at in 0..sets {
            let set = self.modules[place].declarations.setting_sets()[set_at];
            for field in 0..set.settings.len() {
                if module_target(set, field).is_none() {
                    continue;
                }
                let Lookup::Found { key, .. } =
                    registry.decl_index().lookup(set.settings[field].name)
                else {
                    continue;
                };
                let effective = registry.effective(key, Address::Common);
                let waits = effective != registry.running(key, Address::Common);
                if !(waits || ends) {
                    continue;
                }
                let Ok(rank) = u16::try_from(field) else {
                    continue;
                };
                let waiting = effective.filter(|_| waits);
                self.tell_wait(
                    place,
                    (set, FieldIndex(rank)),
                    waiting,
                    ctx,
                    registry,
                    report,
                );
                if !matches!(self.modules[place].phase, Phase::On(_)) {
                    return;
                }
            }
        }
    }

    /// After a lot that came without the host and said waits of the targets of the modules:
    /// each module running is told each setting of its targets, from the registry.
    pub(super) fn tell_every_wait(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        registry: &SettingsRegistry,
        report: &mut ServeReport,
    ) {
        for place in 0..self.modules.len() {
            if matches!(self.modules[place].phase, Phase::On(_)) {
                self.tell_waits_of(place, ctx, registry, true, report);
            }
        }
    }

    /// The place of the module that declares `set`: a walk of the sets declared, when a wait is
    /// told, or when the owner of a changed set is read the first time.
    pub(super) fn owner_of_set(&self, set: &'static SettingSetDecl) -> Option<usize> {
        self.modules.iter().position(|module| {
            module
                .declarations
                .setting_sets()
                .iter()
                .any(|&declared| core::ptr::eq(declared, set))
        })
    }

    /// Tells the module at `place`, when it runs, that the setting `field` of `set` waits with
    /// `waiting`, or waits no more.
    fn tell_wait(
        &mut self,
        place: usize,
        (set, field): (&'static SettingSetDecl, FieldIndex),
        waiting: Option<&SettingValue>,
        ctx: &mut ServiceContext<'_>,
        registry: &SettingsRegistry,
        report: &mut ServeReport,
    ) {
        let Phase::On(running) = &mut self.modules[place].phase else {
            return;
        };
        if caught(|| running.settings_waiting(set, field, waiting, ctx)).is_none() {
            report.failed += self.fail_running(place, ctx, Some(registry), "settings_waiting");
            return;
        }
        report.waits_told += 1;
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use t3dd_settings::ReloadTarget;

    use super::{ReloadFlag, ReloadFlags};

    /// The target of the tests.
    const POOL: ReloadTarget = ReloadTarget::Resource("pool");

    /// The flags of the one target `POOL`.
    fn pool_flags() -> ReloadFlags {
        ReloadFlags {
            flags: Box::new([ReloadFlag::new(POOL)]),
        }
    }

    /// The targets `flags` gives to node S3 for the life `living`.
    fn taken(flags: &ReloadFlags, living: u32) -> Vec<ReloadTarget> {
        let mut taken = Vec::new();
        assert!(flags.take_said(living, |target| {
            taken.push(target);
            true
        }));
        taken
    }

    /// A life that ended takes back its own word only, never the word a later life said since,
    /// and its late word never covers that of a later life; node S3 pushes only the word of the
    /// life that runs, and drops another. Faults seen failing: `unsay` that clears whatever is
    /// said (the word of life 2 lost); `say` that writes over a later life (the word of life 2
    /// lost); `take_said` that pushes the word of a life that ended.
    #[test]
    fn a_word_is_taken_back_and_pushed_by_its_own_life() {
        let flags = pool_flags();
        assert!(flags.say(POOL, 1));
        flags.unsay(POOL, 1);
        assert_eq!(flags.flags[0].said.load(Ordering::Acquire), 0);
        assert!(flags.say(POOL, 2));
        flags.unsay(POOL, 1);
        assert_eq!(taken(&flags, 2), [POOL], "the word of life 2 kept");
        assert!(flags.say(POOL, 2));
        assert!(flags.say(POOL, 1), "a late word of life 1");
        assert_eq!(taken(&flags, 2), [POOL], "the word of life 2 not covered");
        assert!(flags.say(POOL, 1));
        assert!(taken(&flags, 2).is_empty(), "the word of life 1 dropped");
        assert!(taken(&flags, 2).is_empty(), "and gone");
        assert!(!flags.say(ReloadTarget::Scene, 2));
    }
}

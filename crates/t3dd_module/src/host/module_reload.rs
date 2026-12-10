//! The targets of the modules that reload (`docs/design/core.md` amendment 52,
//! `docs/design/reglages.md` amendment 40): a setting of a module whose value takes effect at the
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

use core::sync::atomic::{AtomicBool, Ordering};

use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    Address, FieldIndex, Lookup, ReloadTarget, Reloaded, SettingSetDecl, SettingsEntry,
    SettingsRegistry, TakesEffect,
};

use super::serve::{ServeReport, caught};
use super::{ModuleHost, Phase};
use crate::contract::ServiceContext;
use crate::declarations::ModuleDeclarations;

/// Whether the module may say `target` reloaded: a resource of its own or the module itself; a
/// scene and the host are reloaded by others.
const fn said_by_the_module(target: ReloadTarget) -> bool {
    matches!(target, ReloadTarget::Resource(_) | ReloadTarget::Module)
}

/// The target of the setting `field` of `set`, when the module says it reloaded.
fn module_target(set: &SettingSetDecl, field: usize) -> Option<ReloadTarget> {
    match set.settings.get(field)?.takes_effect {
        TakesEffect::Reload { target, .. } if said_by_the_module(target) => Some(target),
        _ => None,
    }
}

/// One target a module's settings declare, and whether the module said it reloaded since node
/// S3 last pushed it.
#[derive(Debug)]
struct ReloadFlag {
    target: ReloadTarget,
    said: AtomicBool,
}

/// The targets a module's settings declare, each once, made at the declaration of the host.
#[derive(Debug, Default)]
pub(crate) struct ReloadFlags {
    flags: Box<[ReloadFlag]>,
}

impl ReloadFlags {
    /// The distinct targets the settings of `declarations` take effect at the reload of, that
    /// the module says itself.
    pub(crate) fn of(declarations: &ModuleDeclarations) -> Self {
        let mut targets: Vec<ReloadTarget> = Vec::new();
        for set in declarations.setting_sets() {
            for field in 0..set.settings.len() {
                if let Some(target) = module_target(set, field)
                    && !targets.contains(&target)
                {
                    targets.push(target);
                }
            }
        }
        Self {
            flags: targets
                .into_iter()
                .map(|target| ReloadFlag {
                    target,
                    said: AtomicBool::new(false),
                })
                .collect(),
        }
    }

    /// The targets, in the order of their first setting.
    pub(crate) fn targets(&self) -> impl Iterator<Item = ReloadTarget> + '_ {
        self.flags.iter().map(|flag| flag.target)
    }

    /// Notes `target` said reloaded: whether it is one of these.
    pub(crate) fn say(&self, target: ReloadTarget) -> bool {
        let Some(flag) = self.flags.iter().find(|flag| flag.target == target) else {
            return false;
        };
        flag.said.store(true, Ordering::Release);
        true
    }

    /// Forgets `target` said, by a life that ended before node S3 pushed it.
    pub(crate) fn unsay(&self, target: ReloadTarget) {
        if let Some(flag) = self.flags.iter().find(|flag| flag.target == target) {
            flag.said.store(false, Ordering::Release);
        }
    }

    /// Forgets every target said: at the end and at the beginning of a life.
    pub(crate) fn clear(&self) {
        for flag in &self.flags {
            flag.said.store(false, Ordering::Release);
        }
    }

    /// Takes each target said and gives it to `push`; a target `push` refuses is said again,
    /// and the walk stops there: whether every target said was taken.
    fn take_said(&self, mut push: impl FnMut(ReloadTarget) -> bool) -> bool {
        for flag in &self.flags {
            if flag.said.swap(false, Ordering::AcqRel) && !push(flag.target) {
                flag.said.store(true, Ordering::Release);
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
    let mut targets: Vec<ReloadTarget> = Vec::new();
    for module in flags {
        for target in module.targets() {
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
    }
    targets.into_boxed_slice()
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
            let all = entry.reloads.take_said(|target| {
                let said = service.push(SettingsEntry::Reloaded(Reloaded {
                    target,
                    module: Some(module),
                    track: None,
                }));
                if said.is_ok() {
                    pushed = pushed.saturating_add(1);
                }
                said.is_ok()
            });
            if !all {
                self.board.reloads_said_again();
                self.board.wake();
                break;
            }
        }
        pushed
    }

    /// Node S3, a pass lent `service`: whether a value of a setting of a module began, changed or
    /// ended to wait in this lot, for one of the targets of the modules; at rest, the reads of
    /// as many empty lists.
    pub(super) fn module_waits_moved(&self, service: &SettingsService) -> bool {
        self.board
            .reload_targets
            .iter()
            .any(|&target| !service.pending_common_reloads(target).is_empty())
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
    /// told only.
    fn owner_of_set(&self, set: &'static SettingSetDecl) -> Option<usize> {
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
        waiting: Option<&t3dd_settings::SettingValue>,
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

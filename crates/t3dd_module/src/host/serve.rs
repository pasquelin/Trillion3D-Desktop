//! The steps of the modules of a host: the preparations of the start, rank by rank; node S3
//! of the service lot (stops, installations, settings); node S5 (the trim of the modules); the
//! stop of the host.

use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ModuleName, Nanos};
use t3dd_settings::FieldBits;
use t3dd_settings::commands::SettingsService;
use t3dd_tasks::{JobSpawner, JobTraits, OwnedReport, TaskOpener, TaskOwner};

use super::board::StateByte;
use super::history::{ChangeCause, RecordedState};
use super::prepare_job::{Outcome, PrepareJob};
use super::{ModuleHost, Phase, step_failed};
use crate::contract::ServiceContext;
use crate::declarations::ModuleDeclarations;
use crate::offer::OfferPlace;
use crate::opener::ModuleOpener;
use crate::output::{LeftOver, StartOutput, StopContext};
use crate::prepare::{OfferToTake, PrepareInputs};

/// What node S3 did in one service lot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ServeReport {
    /// The modules installed.
    pub installed: u32,
    /// The modules stopped.
    pub stopped: u32,
    /// The steps of modules that failed.
    pub failed: u32,
    /// The calls of `settings_changed` for a set that changed.
    pub settings_told: u32,
    /// The calls of `serve` for a service asked.
    pub served: u32,
    /// What the modules stopped left, which the host removed itself.
    pub left_over: LeftOver,
    /// Whether the share of the lot ran out with work left, which the next service takes.
    pub unfinished: bool,
}

/// What node S3 is lent besides the world: in the lot of the main track, the settings service
/// (the sets that changed, the facts a preparation reads), and the end of its share of the lot.
pub struct ServeLent<'a> {
    /// The settings service, in the lot of the main track.
    pub settings: Option<&'a mut SettingsService>,
    /// The instant past which node S3 stops between two modules; `None`: no bound.
    pub deadline: Option<Nanos>,
}

impl ModuleHost {
    /// Prepares, rank by rank, the modules `initially_on` says to start, with what they
    /// require: the modules of a rank at once, as jobs of the background, each with the inputs
    /// `inputs` gives it; the calling thread sleeps until the rank is prepared, woken by each
    /// outcome. Once, at the start of the program, before the first service lot; the spawner
    /// is kept for the preparations asked later.
    ///
    /// # Errors
    ///
    /// A preparation failed or could not be posted (`module.step_failed`, the module and its
    /// code named): every prepared value is dropped, nothing is installed.
    pub fn prepare_all(
        &mut self,
        spawner: &JobSpawner,
        opener: &TaskOpener,
        initially_on: &dyn Fn(ModuleName) -> bool,
        inputs: &mut dyn FnMut(ModuleName) -> PrepareInputs,
    ) -> Result<(), EngineError> {
        self.spawner = Some(spawner.clone());
        self.opener = Some(opener.clone());
        // Whoever waits is woken by each outcome; a host prepares once at its start.
        let _ = self.outcomes.waiter.set(std::thread::current());
        let wanted = self.with_requirements(initially_on);
        let ranks = self.board.entries.iter().map(|entry| entry.rank).max();
        for rank in 0..=ranks.unwrap_or(0) {
            let mut posted = 0_usize;
            for place in 0..self.modules.len() {
                let in_rank = self
                    .board
                    .entries
                    .get(place)
                    .is_some_and(|entry| entry.rank == rank);
                if !in_rank || !wanted.get(place).copied().unwrap_or(false) {
                    continue;
                }
                let name = self.modules[place].present.name;
                self.ask(place, true, 0);
                if let Err(error) = self.post(place, inputs(name), false) {
                    self.drop_prepared();
                    return Err(error);
                }
                posted += 1;
            }
            let mut failure = None;
            while posted > 0 {
                let Some(outcome) = self.outcomes.results.pop() else {
                    std::thread::park();
                    continue;
                };
                posted -= 1;
                if let Err(error) = self.take_outcome(outcome) {
                    failure.get_or_insert(error);
                }
            }
            if let Some(error) = failure {
                self.drop_prepared();
                return Err(error);
            }
        }
        Ok(())
    }

    /// Installs, in the order of the sort, every module prepared, in the world of `ctx`: the
    /// first service lot of the start.
    ///
    /// # Errors
    ///
    /// An installation failed (`module.step_failed`, the module and its code named): the
    /// modules already installed stop, in the reverse order of the sort.
    pub fn install_all(&mut self, ctx: &mut ServiceContext<'_>) -> Result<(), EngineError> {
        for place in 0..self.modules.len() {
            // A module whose requirement waits blocked waits with it, prepared.
            if !matches!(self.modules[place].phase, Phase::Prepared(_))
                || !self.requirements_run(place)
            {
                continue;
            }
            if let Err(error) = self.install_one(place, ctx, ChangeCause::HostStart) {
                self.drop_prepared();
                self.stop_all(ctx, ChangeCause::Failure);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Node S3 of the service lot: what the commands asked (`module.enable`,
    /// `module.disable`) and the preparations that ended are taken; the modules asked off stop,
    /// in the reverse order of the sort; those asked on are prepared in the background, and
    /// installed, in the order of the sort, once prepared and once what they require runs;
    /// then each module running is told of its sets of settings the last pass changed. Between
    /// two modules, past `lent.deadline`, it stops: the rest goes on at the next service.
    ///
    /// A lot where nothing was asked, no preparation ended and no set changed pays one atomic
    /// load and, in the lot of the main track, one look at the sets changed; the clock is not
    /// read.
    pub fn serve(&mut self, ctx: &mut ServiceContext<'_>, lent: ServeLent<'_>) -> ServeReport {
        let mut report = ServeReport::default();
        let ServeLent { settings, deadline } = lent;
        let had_work = self.board.pending() && self.board.take_waiting();
        if had_work {
            while let Some(outcome) = self.outcomes.results.pop() {
                if self.take_outcome(outcome).is_err() {
                    report.failed += 1;
                }
            }
            let facts = settings
                .as_deref()
                .map(|service| service.registry().facts());
            self.switch(ctx, facts, deadline, &mut report);
        }
        if let Some(service) = settings
            && !service.take_changed_sets().is_empty()
        {
            for (set, changed, values) in service.registry().changed_sets() {
                for module in &mut self.modules {
                    let Phase::On(running) = &mut module.phase else {
                        continue;
                    };
                    if module
                        .declarations
                        .setting_sets()
                        .iter()
                        .any(|declared| core::ptr::eq(*declared, set))
                    {
                        running.settings_changed(set, changed, values, ctx);
                        report.settings_told += 1;
                    }
                }
            }
        }
        if had_work {
            self.serve_asked(ctx, deadline, &mut report);
        }
        report
    }

    /// Calls `serve` on each module running whose service was asked, its flag cleared just
    /// before: each call one unit of the share of the lot, at least one per pass; past
    /// `deadline`, what is left waits for the next lot, its flag still up.
    fn serve_asked(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        deadline: Option<Nanos>,
        report: &mut ServeReport,
    ) {
        let mut served_one = false;
        for place in 0..self.modules.len() {
            let Some(entry) = self.board.entries.get(place) else {
                continue;
            };
            let Phase::On(running) = &mut self.modules[place].phase else {
                continue;
            };
            if served_one && deadline.is_some_and(|deadline| self.clock.now() > deadline) {
                report.unfinished = true;
                self.board.wake();
                return;
            }
            if entry.take_service() {
                running.serve(ctx);
                report.served += 1;
                served_one = true;
            }
        }
    }

    /// The modules asked off stop, then those asked on are prepared or installed.
    fn switch(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        facts: Option<&t3dd_settings::FactSet>,
        deadline: Option<Nanos>,
        report: &mut ServeReport,
    ) {
        let past = |host: &Self| deadline.is_some_and(|deadline| host.clock.now() > deadline);
        for place in (0..self.modules.len()).rev() {
            let (on, invocation) = self.asked(place);
            if on || matches!(self.modules[place].phase, Phase::Off | Phase::Preparing) {
                continue;
            }
            if past(self) {
                report.unfinished = true;
                self.board.wake();
                return;
            }
            if let Some(left) = self.stop_one(place, ctx, cause_of(invocation)) {
                report.stopped += 1;
                report.left_over = report.left_over.with(left);
            }
        }
        for place in 0..self.modules.len() {
            let (on, invocation) = self.asked(place);
            if !on {
                continue;
            }
            match self.modules[place].phase {
                Phase::Off if self.offers_wait(place) => {}
                Phase::Off => {
                    let name = self.modules[place].present.name;
                    let posted = self
                        .inputs_now(place, ctx, facts)
                        .and_then(|inputs| self.post(place, inputs, false));
                    if let Err(error) = posted {
                        t3dd_journal::journal!(
                            warn,
                            "module",
                            "the module {} could not be prepared ({}): it stays off",
                            name.0,
                            error.code.as_str()
                        );
                        self.ask(place, false, invocation);
                        self.abandon_dependents(place);
                        self.record_change(place, RecordedState::Off, ChangeCause::Failure);
                        report.failed += 1;
                    }
                }
                Phase::Prepared(_) if self.requirements_run(place) => {
                    if past(self) {
                        report.unfinished = true;
                        self.board.wake();
                        return;
                    }
                    match self.install_one(place, ctx, cause_of(invocation)) {
                        Ok(()) => report.installed += 1,
                        Err(_) => report.failed += 1,
                    }
                }
                Phase::Blocked(_) if self.take_service(place) => {
                    if let Err(error) = self.prepare_again(place, ctx, facts) {
                        let name = self.modules[place].present.name;
                        self.end_life(place);
                        t3dd_journal::journal!(
                            warn,
                            "module",
                            "the blocked module {} could not be prepared again ({}): it goes off",
                            name.0,
                            error.code.as_str()
                        );
                        self.ask(place, false, invocation);
                        self.abandon_dependents(place);
                        self.record_change(place, RecordedState::Off, ChangeCause::Failure);
                        report.failed += 1;
                    }
                }
                Phase::Prepared(_) | Phase::Preparing | Phase::On(_) | Phase::Blocked(_) => {}
            }
        }
    }

    /// Node S5: each module running whose flag says present gives back what it keeps beyond
    /// `scope`, module after module; a module stopped by node S3 of the same lot is skipped.
    pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport) {
        for module in &mut self.modules {
            if let Phase::On(running) = &mut module.phase
                && module.presence.is_present()
            {
                running.trim(scope, report);
            }
        }
    }

    /// Stops every module running, in the reverse order of the sort, in the world of `ctx`:
    /// the stop of the host, or a start that failed. Gives back what they left, which the host
    /// removed itself.
    pub fn stop_all(&mut self, ctx: &mut ServiceContext<'_>, cause: ChangeCause) -> LeftOver {
        let mut left_over = LeftOver::default();
        for place in (0..self.modules.len()).rev() {
            if matches!(self.modules[place].phase, Phase::On(_)) {
                self.ask(place, false, 0);
                if let Some(left) = self.stop_one(place, ctx, cause) {
                    left_over = left_over.with(left);
                }
            }
        }
        left_over
    }

    /// Whether the module at `place` is asked on, and by which invocation.
    fn asked(&self, place: usize) -> (bool, u64) {
        self.board
            .entries
            .get(place)
            .map_or((false, 0), |entry| entry.asked())
    }

    /// Asks the module at `place` on or off.
    fn ask(&self, place: usize, on: bool, invocation: u64) {
        if let Some(entry) = self.board.entries.get(place) {
            entry.ask(on, invocation);
            if on && entry.byte() == StateByte::Off {
                entry.set_byte(StateByte::Starting);
            }
        }
    }

    /// Whether every module the module at `place` requires runs.
    fn requirements_run(&self, place: usize) -> bool {
        self.board.entries.get(place).is_some_and(|entry| {
            entry.requires.iter().all(|&required| {
                self.modules
                    .get(required)
                    .is_some_and(|module| matches!(module.phase, Phase::On(_)))
            })
        })
    }

    /// The modules `wanted` says to start, with every module they require.
    fn with_requirements(&self, wanted: &dyn Fn(ModuleName) -> bool) -> Vec<bool> {
        let mut on: Vec<bool> = self
            .modules
            .iter()
            .map(|module| wanted(module.present.name))
            .collect();
        // The order of the sort puts what a module requires before it: one pass from the end
        // reaches every requirement.
        for place in (0..on.len()).rev() {
            if on[place]
                && let Some(entry) = self.board.entries.get(place)
            {
                for &required in &entry.requires {
                    if let Some(flag) = on.get_mut(required) {
                        *flag = true;
                    }
                }
            }
        }
        on
    }

    /// The inputs of a preparation asked while the host runs: the registry of the commands
    /// attached, the facts of the settings service, and a copy of each set of settings of the
    /// module the world of `ctx` reads.
    fn inputs_now(
        &self,
        place: usize,
        ctx: &ServiceContext<'_>,
        facts: Option<&t3dd_settings::FactSet>,
    ) -> Result<PrepareInputs, EngineError> {
        let module = &self.modules[place];
        let Some(commands) = &self.commands else {
            return Err(step_failed(
                "prepare",
                module.present.name,
                &EngineError::new(
                    t3dd_command::codes::UNAVAILABLE,
                    t3dd_base::message!(
                        "no registry of commands is attached to the host of the modules"
                    ),
                ),
            ));
        };
        let mut inputs = PrepareInputs::new(
            Arc::clone(commands),
            facts.cloned().unwrap_or_default(),
            self.clock,
        );
        for set in module.declarations.setting_sets() {
            if let Ok(Some(copy)) = copy_of(ctx, set) {
                inputs = inputs.with_settings(copy);
            }
        }
        Ok(inputs)
    }

    /// Takes the flag of service of the module at `place`: whether it was asked.
    fn take_service(&self, place: usize) -> bool {
        self.board
            .entries
            .get(place)
            .is_some_and(|entry| entry.take_service())
    }

    /// Posts again the preparation of the module at `place`, blocked, for the same life: with
    /// fresh copies of the facts and the settings, and what it kept.
    fn prepare_again(
        &mut self,
        place: usize,
        ctx: &ServiceContext<'_>,
        facts: Option<&t3dd_settings::FactSet>,
    ) -> Result<(), EngineError> {
        let Phase::Blocked(kept) = core::mem::replace(&mut self.modules[place].phase, Phase::Off)
        else {
            return Ok(());
        };
        let mut inputs = self.inputs_now(place, ctx, facts)?;
        inputs.kept = kept;
        self.post(place, inputs, true)
    }

    /// Posts the preparation of the module at `place`, with `inputs`: for a new life, or
    /// `again` for its living one, blocked.
    fn post(
        &mut self,
        place: usize,
        inputs: PrepareInputs,
        again: bool,
    ) -> Result<(), EngineError> {
        let name = self.modules[place].present.name;
        if !again {
            // A new life of the module: its handles carry its number, never given before.
            let Some(next) = next_life(self.lives) else {
                return Err(step_failed("prepare", name, &lives_exhausted(name)));
            };
            self.lives = next;
            self.modules[place].instance = next;
        }
        let module = &mut self.modules[place];
        let instance = module.instance;
        let (Some(spawner), Some(opener)) = (&self.spawner, &self.opener) else {
            return Err(step_failed(
                "prepare",
                name,
                &EngineError::new(
                    t3dd_tasks::codes::STOPPING,
                    t3dd_base::message!("no scheduler is given to the host of the modules"),
                ),
            ));
        };
        if !again && let Some(entry) = self.board.entries.get(place) {
            entry.begin_life(instance);
        }
        let offers = module.declarations.offered().to_vec();
        let to_take = self.offers_to_take(place);
        let module = &mut self.modules[place];
        let job = PrepareJob::new(
            place,
            module.present,
            inputs.with_offers(offers, to_take),
            (
                ModuleOpener::new(
                    opener.clone(),
                    TaskOwner {
                        module: name,
                        instance,
                    },
                    Arc::clone(&self.board),
                    place,
                ),
                self.board.outbox(place, name, instance),
            ),
            (Arc::clone(&self.outcomes), self.clock),
        );
        // A preparation may read its files: it blocks in the system.
        let traits = JobTraits {
            priority: t3dd_command::JobPriority::Normal,
            blocking: true,
        };
        let spawned = spawner.spawn_job(Box::new(job), traits);
        if spawned.is_err()
            && !again
            && let Some(entry) = self.board.entries.get(place)
        {
            entry.end_life();
        }
        spawned.map_err(|error| {
            let code = t3dd_base::HasErrorCode::code(&error);
            step_failed(
                "prepare",
                name,
                &EngineError::new(code, t3dd_base::message!("the job was refused")),
            )
        })?;
        module.phase = Phase::Preparing;
        Ok(())
    }

    /// Takes the outcome of a preparation: the prepared value kept for the installation, a
    /// slow preparation said, a failure said and recorded.
    fn take_outcome(&mut self, outcome: Outcome) -> Result<(), EngineError> {
        let Outcome {
            place,
            prepared,
            took,
            offered,
            blocked,
        } = outcome;
        let Some(module) = self.modules.get_mut(place) else {
            return Ok(());
        };
        let name = module.present.name;
        if took > self.values.prepare_warn {
            t3dd_journal::journal!(
                warn,
                "module",
                "the preparation of the module {} took {} ns",
                name.0,
                took.0
            );
        }
        match prepared {
            Ok(prepared) => {
                module.phase = Phase::Prepared(prepared);
                module.offered.clear();
                module.offered.extend(offered);
                if core::mem::take(&mut module.was_blocked)
                    && let Some(commands) = &self.commands
                {
                    crate::commands::say_unblocked(commands, place);
                }
                Ok(())
            }
            Err(_) if let Some(blocked) = blocked => {
                // Its life stays: its handles, its outbox and its threads live on.
                module.phase = Phase::Blocked(blocked.keep);
                module.was_blocked = true;
                let mut invocation = 0;
                if let Some(entry) = self.board.entries.get(place) {
                    entry.set_blocked(blocked.capability);
                    invocation = entry.asked().1;
                }
                let reason = blocked.reason.to_string();
                t3dd_journal::journal!(
                    warn,
                    "module",
                    "module.blocked: the module {} waits, blocked: it misses {} ({}); asked on by the invocation {}",
                    name.0,
                    blocked.capability,
                    reason.as_str(),
                    invocation
                );
                if let Some(commands) = &self.commands {
                    crate::commands::say_blocked(commands, place, blocked.capability);
                }
                Ok(())
            }
            Err(error) => {
                module.phase = Phase::Off;
                self.end_life(place);
                let failed = step_failed("prepare", name, &error);
                t3dd_journal::journal!(
                    warn,
                    "module",
                    "the preparation of the module {} failed ({}): it stays off",
                    name.0,
                    error.code.as_str()
                );
                self.ask(place, false, 0);
                self.abandon_dependents(place);
                self.record_change(place, RecordedState::Off, ChangeCause::Failure);
                Err(failed)
            }
        }
    }

    /// The modules that require the module at `place`, at any depth, and wait for it to start,
    /// are asked off: a module never waits for a requirement that failed. One already running is
    /// left to the command that stops it.
    fn abandon_dependents(&self, place: usize) {
        let mut stack = vec![place];
        while let Some(at) = stack.pop() {
            let Some(entry) = self.board.entries.get(at) else {
                continue;
            };
            for &dependent in &entry.required_by {
                let waiting = self.asked(dependent).0
                    && !matches!(
                        self.modules.get(dependent).map(|module| &module.phase),
                        Some(Phase::On(_))
                    );
                if waiting {
                    self.ask(dependent, false, 0);
                    self.board.wake();
                    stack.push(dependent);
                }
            }
        }
    }

    /// Drops every value prepared and not installed: the modules go back off.
    fn drop_prepared(&mut self) {
        for place in 0..self.modules.len() {
            if matches!(self.modules[place].phase, Phase::Prepared(_)) {
                self.modules[place].phase = Phase::Off;
                self.end_life(place);
                self.ask(place, false, 0);
                if let Some(entry) = self.board.entries.get(place) {
                    entry.set_byte(StateByte::Off);
                }
            }
        }
    }

    /// Installs the module at `place`, prepared, in the world of `ctx`: what it registers is
    /// kept, it is told of each of its sets with every field marked, its flag set present.
    fn install_one(
        &mut self,
        place: usize,
        ctx: &mut ServiceContext<'_>,
        cause: ChangeCause,
    ) -> Result<(), EngineError> {
        let module = &mut self.modules[place];
        let Phase::Prepared(prepared) = core::mem::replace(&mut module.phase, Phase::Off) else {
            return Ok(());
        };
        let name = module.present.name;
        let mut output = StartOutput::new();
        let installed = prepared.install(ctx, &mut output).and_then(|running| {
            match undeclared_withheld(&module.declarations, &output) {
                // Never stopped: it has done nothing yet but its installation, which the host
                // undoes.
                Some(capability) => Err(capability_unknown(name, capability)),
                None => Ok(running),
            }
        });
        match installed {
            Ok(mut running) => {
                for &set in module.declarations.setting_sets() {
                    if let Ok(Some(copy)) = copy_of(ctx, set) {
                        let every = FieldBits::all(set.settings.len());
                        running.settings_changed(set, &every, &*copy, ctx);
                    }
                }
                module.record = output;
                module.presence.set_present();
                module.phase = Phase::On(running);
                self.record_change(place, RecordedState::On, cause);
                Ok(())
            }
            Err(error) => {
                output.clear_left_over(ctx.world);
                self.end_life(place);
                let failed = step_failed("install", name, &error);
                t3dd_journal::journal!(
                    warn,
                    "module",
                    "the installation of the module {} failed ({}): it stays off",
                    name.0,
                    error.code.as_str()
                );
                self.ask(place, false, 0);
                self.abandon_dependents(place);
                self.record_change(place, RecordedState::Off, ChangeCause::Failure);
                Err(failed)
            }
        }
    }

    /// Stops the module at `place`: its flag set absent first, then its `stop`, then what it
    /// left removed by the host and said; a value prepared and not installed is dropped. What a
    /// running module left, `None` for a module that was not running.
    fn stop_one(
        &mut self,
        place: usize,
        ctx: &mut ServiceContext<'_>,
        cause: ChangeCause,
    ) -> Option<LeftOver> {
        let module = &mut self.modules[place];
        let name = module.present.name;
        module.presence.set_absent();
        let phase = core::mem::replace(&mut module.phase, Phase::Off);
        let Phase::On(running) = phase else {
            if matches!(phase, Phase::Prepared(_) | Phase::Blocked(_)) {
                // What it prepared or kept drops before its life ends.
                drop(phase);
                self.end_life(place);
            }
            if let Some(entry) = self.board.entries.get(place) {
                entry.set_byte(StateByte::Off);
            }
            return None;
        };
        {
            let mut stop = StopContext::new(ctx.track, ctx.world, &mut module.record);
            running.stop(&mut stop);
        }
        let mut left = self.modules[place].record.clear_left_over(ctx.world);
        let closed = self.end_life(place);
        left.timers = left
            .timers
            .saturating_add(usize::try_from(closed.timers_disarmed).unwrap_or(usize::MAX));
        say_left_over(name, left);
        if let Some(commands) = &self.commands {
            crate::commands::say_left_over(commands, place, name, left);
        }
        self.record_change(place, RecordedState::Off, cause);
        Some(left)
    }
}

impl ModuleHost {
    /// The offers the module at `place` takes, each with the place of its value when the
    /// living life of the module that makes it offered it.
    fn offers_to_take(&self, place: usize) -> Vec<OfferToTake> {
        self.modules[place]
            .declarations
            .taken()
            .iter()
            .map(|&(from, name)| OfferToTake {
                from,
                name,
                place: self.offer_place(from, name).cloned(),
            })
            .collect()
    }

    /// The place of the offer `name` of the module `from`, when its living life made it.
    fn offer_place(&self, from: &str, name: &str) -> Option<&Arc<OfferPlace>> {
        self.modules
            .iter()
            .find(|module| module.present.name.0 == from)?
            .offered
            .iter()
            .find(|(offered, _)| *offered == name)
            .map(|(_, place)| place)
    }

    /// Whether the preparation of the module at `place` waits for an offer it takes: the module
    /// that makes it is not prepared yet, or a lease of an earlier life still holds the value.
    /// A lease that drops wakes the service point.
    fn offers_wait(&self, place: usize) -> bool {
        self.modules[place]
            .declarations
            .taken()
            .iter()
            .any(|&(from, name)| {
                let made = self
                    .modules
                    .iter()
                    .find(|module| module.present.name.0 == from);
                let ready = made.is_some_and(|module| {
                    matches!(module.phase, Phase::Prepared(_) | Phase::On(_))
                });
                !ready
                    || self
                        .offer_place(from, name)
                        .is_some_and(|place| !place.is_home())
            })
    }

    /// Ends the life of the module at `place`, after its stop or when its prepared value is
    /// dropped, in this order: its handles refuse; the box of its facts is emptied under its
    /// lock; what the life still holds of the scheduler is closed — its timers disarmed, its
    /// threads not asked to stop asked. What was closed is given back.
    fn end_life(&mut self, place: usize) -> OwnedReport {
        let mut report = OwnedReport::default();
        if let Some(entry) = self.board.entries.get(place) {
            entry.end_life();
        }
        // The places of its offers go: a lease still out keeps its own, until it drops.
        if let Some(module) = self.modules.get_mut(place) {
            module.offered.clear();
        }
        if let (Some(opener), Some(module)) = (&self.opener, self.modules.get(place)) {
            let life = TaskOwner {
                module: module.present.name,
                instance: module.instance,
            };
            opener.close_owned(life, &mut report);
        }
        report
    }
}

/// The first capability `output` withholds that `declared` does not give.
fn undeclared_withheld(
    declared: &ModuleDeclarations,
    output: &StartOutput,
) -> Option<&'static str> {
    output
        .withheld()
        .iter()
        .copied()
        .find(|withheld| !declared.capabilities().contains(withheld))
}

/// The error of an installation of `module` that withholds `capability`, which it does not
/// give.
fn capability_unknown(module: ModuleName, capability: &str) -> EngineError {
    EngineError::new(
        crate::codes::CAPABILITY_UNKNOWN,
        t3dd_base::message!(
            "the module {module} withholds the capability {capability}, which it does not declare it gives",
            module = module.0,
            capability = capability;
            hint = "declare the capability with ModuleDeclarations::capability"
        ),
    )
}

/// The cause of a change asked by `invocation`: a command, or the start of the host for none.
fn cause_of(invocation: u64) -> ChangeCause {
    if invocation == 0 {
        ChangeCause::HostStart
    } else {
        ChangeCause::Command { invocation }
    }
}

/// A copy of the values of `set` in the world of `ctx`; `None` when the world does not read it.
fn copy_of(
    ctx: &ServiceContext<'_>,
    set: &'static t3dd_settings::SettingSetDecl,
) -> Result<Option<Box<dyn t3dd_settings::SettingSetValue>>, t3dd_ecs::EcsError> {
    let mut copy = None;
    ctx.world
        .with_settings(set, &mut |values, _| copy = Some(values.clone_set()))?;
    Ok(copy)
}

/// Says in the journal what a module left after its stop, kind by kind.
fn say_left_over(module: ModuleName, left: LeftOver) {
    for (kind, count) in left.kinds() {
        t3dd_journal::journal!(
            warn,
            "module",
            "module.stop_left_over: the module {} left {} {} after its stop; the host removed them",
            module.0,
            count,
            kind
        );
    }
}

/// The number of the life after `last`: `None` once it would reach `u32::MAX`, so that no
/// number is ever given twice and a handle revoked never lives again. One comparison.
fn next_life(last: u32) -> Option<u32> {
    last.checked_add(1).filter(|&next| next < u32::MAX)
}

/// The error of a switch-on of `module` past the last number of a life.
fn lives_exhausted(module: ModuleName) -> EngineError {
    EngineError::new(
        crate::codes::LIVES_EXHAUSTED,
        t3dd_base::message!(
            "the module {module} is not switched on: the host gave every number of a life it has",
            module = module.0;
            hint = "start the program again"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::next_life;

    /// Each life takes the number after the last, rising; the one that would reach the last
    /// number a life may have is refused, and stays refused: no number is given twice.
    #[test]
    fn a_life_number_is_never_reused() {
        assert_eq!(next_life(0), Some(1));
        assert_eq!(next_life(1), Some(2));
        let last = u32::MAX - 1;
        assert_eq!(next_life(last - 1), Some(last));
        assert_eq!(next_life(last), None);
        assert_eq!(next_life(u32::MAX), None);
    }
}

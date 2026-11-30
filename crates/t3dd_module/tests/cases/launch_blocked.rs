//! A launch that fails after a module blocked in an earlier rank: that module's switch-on is
//! cancelled with the rest of the launch, never left blocked and asked on.

use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::common::{
    DIRECTORY, Fault, Log, Outcome, Step, Witness, closed, commands, present, scheduler, values,
    witness,
};
use t3dd_base::{EngineError, MonotonicClock};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PrepareInputs,
    PreparedModule, PresentModule, codes,
};
use t3dd_settings::FactSet;

/// What a module blocked at the launch keeps: it counts its drops.
struct Kept {
    drops: &'static AtomicUsize,
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::Relaxed);
    }
}

/// A module whose preparation says it blocked, keeping a `Kept`.
struct BlocksAtLaunch {
    drops: &'static AtomicUsize,
}

impl ModuleDefinition for BlocksAtLaunch {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Err(context.blocked(
            "test_launch_card",
            t3dd_base::message!("no card of the tests at the launch"),
            Some(Box::new(Kept { drops: self.drops })),
        ))
    }
}

static BLOCKED_DROPS: AtomicUsize = AtomicUsize::new(0);
static BLOCKED: BlocksAtLaunch = BlocksAtLaunch {
    drops: &BLOCKED_DROPS,
};
static P_BLOCKED: PresentModule = present("blocked_at_launch", &[], &BLOCKED);
static LATER_LOG: Log = Log::new();
static LATER: Witness = Witness {
    fault: Fault::Prepare,
    ..witness("failing_later", &LATER_LOG)
};
static P_LATER: PresentModule = present("failing_later", &["blocked_at_launch"], &LATER);

/// A module blocked in the first rank of a launch whose second rank fails: what it kept drops
/// and it is off, as the modules prepared are.
#[test]
fn a_failed_launch_ends_the_modules_blocked_before() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_BLOCKED, &P_LATER], DIRECTORY, values(), clock)?;
    let launched = host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| true,
        &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
        &mut |_| {},
    );
    assert_eq!(
        launched.err().map(|error| error.code),
        Some(codes::STEP_FAILED)
    );
    assert_eq!(LATER_LOG.of(Step::Prepare), ["failing_later"]);
    assert_eq!(
        host.board().state_of("blocked_at_launch"),
        Some(ModuleState::Off)
    );
    assert_eq!(BLOCKED_DROPS.load(Ordering::Relaxed), 1);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

//! The end kept for a preparation that failed while it ran: recorded at the stop of the host
//! when its outcome has not come, rather than the stop itself.

use core::sync::atomic::{AtomicBool, Ordering};

use super::common::{
    CAUSE_FAILURE, Heard, Inert, Outcome, TRACK, UNCHANGED, ask, head_of, history, present,
    said_host, scheduler, until, world,
};
use super::held::HeldGate;
use t3dd_base::EngineError;
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    PresentModule, ServeLent, ServiceContext, codes,
};

/// A module whose preparation says it began, then waits behind its gate.
struct HeldBack {
    gate: &'static HeldGate,
    began: &'static AtomicBool,
}

impl ModuleDefinition for HeldBack {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        self.began.store(true, Ordering::Release);
        self.gate.pass()?;
        Ok(Box::new(Inert))
    }
}

static STOPPED_GATE: HeldGate = HeldGate::new();
static STOPPED_BEGAN: AtomicBool = AtomicBool::new(false);
static STOPPED: HeldBack = HeldBack {
    gate: &STOPPED_GATE,
    began: &STOPPED_BEGAN,
};
static P_STOPPED: PresentModule = present("held_back", &[], &STOPPED);

/// A switch-on failed by a refusal of its graphs while it prepares, the host stopped before its
/// outcome: the end recorded is that failure, with the code of the refusal, not the stop of the
/// host.
#[test]
fn the_stop_of_the_host_records_the_failure_kept_for_a_preparation() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_STOPPED], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let place = u32::try_from(host.board().place_of("held_back").ok_or("the module")?)?;
    ask(&host, "held_back", true, 41)?;
    // A lot with no graphs said in force: the switch-on waits for those the test refuses.
    host.serve(
        &mut ctx,
        ServeLent {
            settings: None,
            budget: None,
        },
    );
    assert!(until(|| STOPPED_BEGAN.load(Ordering::Acquire)));
    host.graphs_refused(host.board().wanted_generation(), codes::GRAPHS_REFUSED);
    let mut heard = Heard::of(&commands, &["module.stopped"])?;
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    STOPPED_GATE.open();
    assert_eq!(history(&host).last(), Some(&(place, ChangeCause::Failure)));
    let said: Vec<[u64; 2]> = heard
        .said(&commands)
        .iter()
        .map(|(_, words)| [words[4], words[5]])
        .collect();
    // The cause of a failure, the state unchanged, and the code of the refusal.
    assert_eq!(
        said,
        [[
            CAUSE_FAILURE | UNCHANGED,
            head_of(codes::GRAPHS_REFUSED.as_str())
        ]]
    );
    scheduler.stop();
    Ok(())
}

//! A taker switched on again while a lease of its earlier life is still out, held by no thread
//! of it: node S3 keeps working for it, since nothing wakes it when the value comes home.

use std::sync::{Mutex, PoisonError};

use super::common::{
    Inert, Outcome, TRACK, ask, commands, install_launch, prepared_host, present, scheduler,
    switch_and_serve, world,
};
use t3dd_base::EngineError;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleState, OfferLease, PrepareContext, PreparedModule,
    PresentModule, ServeLent, ServiceContext,
};

/// Fixed (format): the name of the offer of this test.
const KEPT_OFFER: &str = "kept_value";

/// The leases the taker of this test hands over, kept here by the test: out of every thread of
/// the module, as a lease lost would be.
static KEPT_LEASES: Mutex<Vec<OfferLease>> = Mutex::new(Vec::new());

/// A module that offers `KEPT_OFFER`.
struct KeptOfferer;

impl ModuleDefinition for KeptOfferer {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.offers(KEPT_OFFER);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.offer(KEPT_OFFER, Box::new(0_u32))?;
        Ok(Box::new(Inert))
    }
}

/// A module that takes `KEPT_OFFER` and hands the lease to the test.
struct KeptTaker;

impl ModuleDefinition for KeptTaker {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.takes("kept_offerer", KEPT_OFFER);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let lease = context.take_offer("kept_offerer", KEPT_OFFER)?;
        KEPT_LEASES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(lease);
        Ok(Box::new(Inert))
    }
}

static KEPT_OFFERER: KeptOfferer = KeptOfferer;
static KEPT_TAKER: KeptTaker = KeptTaker;
static P_KEPT_OFFERER: PresentModule = present("kept_offerer", &[], &KEPT_OFFERER);
static P_KEPT_TAKER: PresentModule = present("kept_taker", &["kept_offerer"], &KEPT_TAKER);

/// While the lease of its earlier life is out of every thread of it, the taker switched on
/// again waits, and each lot that finds it waiting asks the next: the value coming home wakes
/// nobody, and only the time of the wait can fail it.
#[test]
fn a_taker_waiting_for_a_lease_out_of_its_threads_keeps_the_node_at_work() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_KEPT_OFFERER, &P_KEPT_TAKER],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    switch_and_serve(&mut host, &mut ctx, "kept_taker", false)?;
    ask(&host, "kept_taker", true, 12)?;
    for lot in 0..2 {
        assert!(host.board().pending(), "lot {lot}");
        host.serve(
            &mut ctx,
            ServeLent {
                settings: None,
                budget: None,
            },
        );
    }
    assert!(host.board().pending(), "the wait for the lease is at work");
    assert_eq!(
        host.board().state_of("kept_taker"),
        Some(ModuleState::Starting)
    );
    KEPT_LEASES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    scheduler.stop();
    Ok(())
}

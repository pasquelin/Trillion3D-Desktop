//! The stop of the host: the end kept for a preparation that failed while it ran is recorded
//! when its outcome has not come, rather than the stop itself. (Every switch a command asked
//! that no pass played gets its answer: `switch_races.rs`.)

use super::common::{
    Bench, CAUSE_FAILURE, Heard, Latch, Latched, UNCHANGED, ask, head_of, history, present,
    serve_only, until,
};
use t3dd_base::test_support::Outcome;
use t3dd_module::{ChangeCause, PresentModule, ServiceContext, codes};

static STOPPED_LATCH: Latch = Latch::new();
static STOPPED: Latched = Latched {
    latch: &STOPPED_LATCH,
    shapes_graphs: false,
};
static P_STOPPED: PresentModule = present("held_back", &[], &STOPPED);

/// A switch-on failed by a refusal of its graphs while it prepares, the host stopped before its
/// outcome: the end recorded is that failure, with the code of the refusal, not the stop of the
/// host.
#[test]
fn the_stop_of_the_host_records_the_failure_kept_for_a_preparation() -> Outcome {
    let mut bench = Bench::said_off(&[&P_STOPPED])?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let stopped_latch = STOPPED_LATCH.held();
    let mut ctx = ServiceContext::main(&mut bench.world);
    let place = u32::try_from(
        bench
            .host
            .board()
            .place_of("held_back")
            .ok_or("the module")?,
    )?;
    ask(&bench.host, "held_back", true, 41)?;
    // A lot with no graphs said in force: the switch-on waits for those the test refuses.
    serve_only(&mut bench.host, &mut ctx);
    assert!(until(|| STOPPED_LATCH.prepared() == 1));
    bench.host.graphs_refused(
        bench.host.board().wanted_generation(),
        codes::GRAPHS_REFUSED,
    );
    let mut heard = Heard::of(&bench.commands, &["module.stopped"])?;
    bench.host.stop_all(&mut ctx, ChangeCause::HostStop);
    drop(stopped_latch);
    assert_eq!(
        history(&bench.host).last(),
        Some(&(place, ChangeCause::Failure))
    );
    let said: Vec<[u64; 2]> = heard
        .said(&bench.commands)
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
    drop(heard);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

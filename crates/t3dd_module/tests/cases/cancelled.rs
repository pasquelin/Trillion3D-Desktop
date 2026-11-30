//! The stop of the host: the end kept for a preparation that failed while it ran is recorded
//! when its outcome has not come, rather than the stop itself; and every switch a command asked
//! that no pass played gets its answer.

use super::common::{
    CAUSE_COMMAND, CAUSE_FAILURE, CAUSE_HOST_STOP, Heard, Latch, Latched, Log, Outcome, TRACK,
    UNCHANGED, Witness, ask, closed, head_of, history, present, said_host, scheduler, serve,
    serve_only, serve_until, until, witness, world,
};
use t3dd_module::{ChangeCause, ModuleState, PresentModule, ServiceContext, codes};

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
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let stopped_latch = STOPPED_LATCH.held();
    let (mut host, commands) = said_host(&[&P_STOPPED], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let place = u32::try_from(host.board().place_of("held_back").ok_or("the module")?)?;
    ask(&host, "held_back", true, 41)?;
    // A lot with no graphs said in force: the switch-on waits for those the test refuses.
    serve_only(&mut host, &mut ctx);
    assert!(until(|| STOPPED_LATCH.prepared() == 1));
    host.graphs_refused(host.board().wanted_generation(), codes::GRAPHS_REFUSED);
    let mut heard = Heard::of(&commands, &["module.stopped"])?;
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    stopped_latch.open();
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
    drop((heard, commands));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static ASKED_ON_LOG: Log = Log::new();
static ASKED_ON: Witness = witness("asked_on_unplayed", &ASKED_ON_LOG);
static P_ASKED_ON: PresentModule = present("asked_on_unplayed", &[], &ASKED_ON);
static ASKED_OFF_LOG: Log = Log::new();
static ASKED_OFF: Witness = witness("asked_off_unplayed", &ASKED_OFF_LOG);
static P_ASKED_OFF: PresentModule = present("asked_off_unplayed", &[], &ASKED_OFF);
static ON_OFF_LOG: Log = Log::new();
static ON_OFF: Witness = witness("asked_on_off_unplayed", &ON_OFF_LOG);
static P_ON_OFF: PresentModule = present("asked_on_off_unplayed", &[], &ON_OFF);

/// The host stops before any pass played what commands asked since the last: a module asked on
/// (61) says its switch-on cancelled; a module running asked off (62) stops, its
/// `module.stopped` carrying that invocation; a module asked on (63) then off (64) says the
/// switch-on cancelled and the switch-off done, unchanged. No invocation is left without its
/// answer.
#[test]
fn the_stop_of_the_host_answers_every_switch_asked() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) =
        said_host(&[&P_ASKED_ON, &P_ASKED_OFF, &P_ON_OFF], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "asked_off_unplayed", true, 60)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "asked_off_unplayed",
        ModuleState::On
    ));
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        !host.board().pending()
    }));
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    ask(&host, "asked_on_unplayed", true, 61)?;
    ask(&host, "asked_off_unplayed", false, 62)?;
    ask(&host, "asked_on_off_unplayed", true, 63)?;
    ask(&host, "asked_on_off_unplayed", false, 64)?;
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    let place = |name: &str| -> Outcome<u64> {
        Ok(u64::try_from(
            host.board().place_of(name).ok_or("a module of the test")?,
        )?)
    };
    let cancelled = head_of(codes::START_CANCELLED.as_str());
    let mut said: Vec<[u64; 5]> = heard
        .switches(&commands)
        .iter()
        .map(|said| {
            [
                u64::try_from(said.topic).unwrap_or(u64::MAX),
                said.place,
                said.invocation,
                said.cause,
                said.code,
            ]
        })
        .collect();
    said.sort_unstable();
    let mut expected = vec![
        [0, place("asked_on_unplayed")?, 61, 0, cancelled],
        [0, place("asked_on_off_unplayed")?, 63, 0, cancelled],
        [1, place("asked_off_unplayed")?, 62, CAUSE_COMMAND, 0],
        [
            1,
            place("asked_on_off_unplayed")?,
            64,
            CAUSE_COMMAND | UNCHANGED,
            cancelled,
        ],
        [
            1,
            place("asked_on_unplayed")?,
            0,
            CAUSE_HOST_STOP | UNCHANGED,
            cancelled,
        ],
    ];
    expected.sort_unstable();
    assert_eq!(said, expected);
    for name in [
        "asked_on_unplayed",
        "asked_off_unplayed",
        "asked_on_off_unplayed",
    ] {
        assert_eq!(
            host.board().state_of(name),
            Some(ModuleState::Off),
            "{name}"
        );
    }
    serve(&mut host, &mut ctx);
    assert_eq!(
        heard.switches(&commands).len(),
        said.len(),
        "a switch was said twice"
    );
    drop((heard, commands));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

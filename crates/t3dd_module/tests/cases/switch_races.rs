//! A command that lands while node S3 runs a switch of the same module: the byte that ends the
//! switch never covers the one the command wrote, and the command keeps its invocation.

use super::common::{
    Heard, Held, HeldStep, Latch, Outcome, StepHold, TRACK, closed, present, said_host, scheduler,
    serve, serve_until, switch_when_entered, world,
};
use t3dd_module::{ChangeCause, ModuleHost, ModuleState, PresentModule, ServiceContext, Switch};

/// The switch `on` of the module, by `invocation`, without the cascade.
pub(super) fn switch(on: bool, invocation: u64) -> Switch {
    Switch {
        on,
        cascade: false,
        dry_run: false,
        invocation,
    }
}

/// Sends the switch `sent` of `name` from another thread while node S3 runs the step held by
/// `entered` and `released`, in one pass: the number of modules the switch took.
pub(super) fn send_during_a_pass(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    (entered, released): (&'static Latch, super::common::LatchHeld),
    name: &'static str,
    sent: Switch,
) -> Outcome<usize> {
    let taken = std::thread::scope(|scope| {
        let sender = switch_when_entered(scope, host.board(), (entered, released), name, sent);
        serve(host, ctx);
        sender.join()
    });
    Ok(taken.map_err(|_| "the sender panicked")??)
}

static STOP_ENTERED: Latch = Latch::new();
static STOP_RELEASED: Latch = Latch::new();
static STOP_HELD: Held = Held {
    hold: Some(StepHold {
        at: HeldStep::Stop,
        entered: &STOP_ENTERED,
        released: &STOP_RELEASED,
    }),
    trim_panics: false,
};
static P_STOP_HELD: PresentModule = present("stop_held_by_command", &[], &STOP_HELD);

/// A module a command switches off (71): while its stop runs, `module.enable` (72) takes it.
/// The end of the stop leaves the byte the command wrote — starting —; the switch-off is said
/// done once, by its invocation; a second `module.enable` (73) finds nothing to switch on; and
/// the module switches on again under the invocation 72.
#[test]
fn enable_while_a_command_stops_a_module_keeps_its_invocation() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let released = STOP_RELEASED.held();
    let name = "stop_held_by_command";
    let (mut host, commands) = said_host(&[&P_STOP_HELD], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::On));
    let mut heard = Heard::of(&commands, &["module.started", "module.stopped"])?;
    let place = u64::try_from(host.board().place_of(name).ok_or("the module")?)?;
    assert_eq!(host.board().request(name, switch(false, 71))?.len(), 1);
    let taken = send_during_a_pass(
        &mut host,
        &mut ctx,
        (&STOP_ENTERED, released),
        name,
        switch(true, 72),
    )?;
    assert_eq!(taken, 1, "the switch-on sent during the stop was not taken");
    assert_eq!(host.board().state_of(name), Some(ModuleState::Starting));
    assert_eq!(
        host.board().request(name, switch(true, 73))?.len(),
        0,
        "a second switch-on was taken"
    );
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::On));
    let said: Vec<[u64; 3]> = heard
        .switches(&commands)
        .iter()
        .map(|said| {
            [
                u64::try_from(said.topic).unwrap_or(u64::MAX),
                said.place,
                said.invocation,
            ]
        })
        .collect();
    let stopped: Vec<&[u64; 3]> = said.iter().filter(|said| said[0] == 1).collect();
    assert_eq!(stopped, [&[1, place, 71]], "{said:?}");
    assert!(said.contains(&[0, place, 72]), "{said:?}");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

//! A pair of tracks: its bound march, its copied actions, its dated changes of players, its check
//! before it plays again, its end.

use t3dd_base::test_support::{Lift, allocations_of};
use t3dd_base::{PlayerId, TickIndex, TrackId};
use t3dd_command::test_support::hold_for_replay;
use t3dd_command::{CORE_SET, CallRequest, CallSource, CallTicket, Grants, PlayerTable, Status};
use t3dd_ecs::{Component, ReflectedValues, ResourceRead, ResourceWrite, WorldId, system};
use t3dd_frame::clock::SimSpeed;
use t3dd_frame::commands::{FRAME_SET, FramePauseCommand, FrameResumeCommand, FrameStepCommand};
use t3dd_frame::conductor::{
    FrameSettings, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
};
use t3dd_frame::pairing::{PairParts, PairSpec, PairStatus, TrackPair, codes};
use t3dd_frame::step::StepSystem;
use t3dd_frame::track::{TrackRole, TrackState};
use t3dd_settings::PublishTarget;

use super::bench::{
    AWAKE, BREAKER, Bench, DIRECTORY, Service, WORKERS, assert_failed, detail, paused_at,
};
use super::commands::commands_on;
use super::holder::{GATE, holds};
use super::tally::{Row, Tally, TallyPlaySettings, calls};
use crate::l2_common::settings::TrialSettings;
use crate::l2_common::{step_lots, wait_for, within, within_alone};

/// Fixed (test): the most steps of a lot of the pairs of the tests, and the places of the queue of
/// each command.
const SPEC: PairSpec = PairSpec {
    max_ticks: 4,
    queue_capacity: 64,
};

/// Fixed (test): the steps of time that bring the authority level with its paused mirror.
const TO_LEVEL: u32 = 8;

/// The bench of control on `workers` workers, whose tracks also take the commands of the foundation:
/// those of the players.
fn bench_of(workers: u32) -> Bench {
    let sets = [&CORE_SET, &calls::SET, &FRAME_SET, &holds::SET];
    let registry = commands_on(None, DIRECTORY, &sets);
    Bench::played_by(workers, &FrameSettings::default(), registry)
}

/// The parts of a pair bounded by `spec`, its actions those of the bench.
fn parts(bench: &Bench, spec: PairSpec) -> PairParts {
    PairParts::new(bench.registry(), spec)
}

/// An authority and its mirror, paired and paused; the mirror added first, so that it is the main
/// track.
fn paired(bench: &mut Bench, name: &str, spec: PairSpec) -> TrackPair {
    let mirror = bench.track(&format!("{name}.mirror"), true);
    let authority = bench.track_served(&format!("{name}.authority"), true, Service::Checked);
    let pair = TrackPair { authority, mirror };
    let parts = parts(bench, spec);
    if let Err(error) = bench.rig.conductor.pair_tracks(pair, parts) {
        panic!("the pair forms: {error}");
    }
    pair
}

/// Resumes the pair of `track`, which passes its check.
fn resume(bench: &mut Bench, track: TrackId) {
    let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
    let answer = bench.final_answer(resume);
    assert_eq!(answer.status, Status::Done, "{answer:?}");
}

/// Pauses the pair of `track`: the common step both stop at.
fn pause(bench: &mut Bench, track: TrackId) -> u64 {
    let pause = bench.call(track, FramePauseCommand::NAME, "{}");
    let answer = bench.final_answer(pause);
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    paused_at(&answer)
}

/// The tally of the world of `track`, at home.
fn tally(bench: &mut Bench, track: TrackId) -> Tally {
    match bench.rig.home_lot(track).world.resource::<Tally>() {
        Ok(tally) => *tally,
        Err(error) => panic!("the tally: {error}"),
    }
}

/// The players of the world of `track`, at home, each with the last number of its actions.
fn players(bench: &mut Bench, track: TrackId) -> Vec<PlayerId> {
    match bench.rig.home_lot(track).world.resource::<PlayerTable>() {
        Ok(players) => players.rows().iter().map(|row| row.id).collect(),
        Err(error) => panic!("the players: {error}"),
    }
}

/// The state of the pair of `track`.
fn status(bench: &Bench, track: TrackId) -> PairStatus {
    match bench.rig.conductor.pair_status(track) {
        Some(status) => status,
        None => panic!("the track {track} is of no pair"),
    }
}

/// Checks that the two worlds of `pair` are equal: their types, their tallies, their players.
#[track_caller]
fn assert_equal(bench: &mut Bench, pair: TrackPair) {
    assert_eq!(
        bench.rig.conductor.pair_differs(pair.mirror).ok(),
        Some(Vec::new())
    );
    assert_eq!(tally(bench, pair.authority), tally(bench, pair.mirror));
    assert_eq!(players(bench, pair.authority), players(bench, pair.mirror));
    let status = status(bench, pair.mirror);
    assert_eq!((status.late, status.differing), (0, 0), "{status:?}");
}

/// Plays `digit` as a game action of the mirror.
fn press(bench: &mut Bench, track: TrackId, digit: u32) {
    let _ = bench.call(track, "tally.action.run", &format!("{{\"digit\":{digit}}}"));
}

/// The digit of the players of a world, appended to its tally at each step: an action, a player or
/// a change applied at another step changes the order of the digits.
#[system(module = "tally", always)]
fn count_players(players: ResourceRead<'_, PlayerTable>, mut tally: ResourceWrite<'_, Tally>) {
    tally.append(t3dd_base::saturated_u32(players.rows().len()));
}

/// `paired`, each of whose steps writes the number of its players in its tally.
fn paired_counting(bench: &mut Bench, name: &str) -> TrackPair {
    let systems = [StepSystem::core(&AWAKE), StepSystem::core(&COUNT_PLAYERS)];
    paired_of(bench, name, &systems).0
}

/// `paired`, its tracks of `systems`: the pair, the world of its authority and that of its mirror.
fn paired_of(bench: &mut Bench, name: &str, systems: &[StepSystem]) -> (TrackPair, [WorldId; 2]) {
    let (mirror, copy) = bench.track_of(&format!("{name}.mirror"), true, Service::Idle, systems);
    let (authority, truth) = bench.track_of(
        &format!("{name}.authority"),
        true,
        Service::Checked,
        systems,
    );
    let pair = TrackPair { authority, mirror };
    let parts = parts(bench, SPEC);
    if let Err(error) = bench.rig.conductor.pair_tracks(pair, parts) {
        panic!("the pair forms: {error}");
    }
    (pair, [truth, copy])
}

/// A facade that asks the next lot of service of the main track to remove one track.
struct Remover {
    main: TrackId,
    removal: Option<TrackRemoval>,
    /// The tracks the conductor said removed.
    removed: Vec<TrackId>,
}

impl ServiceSource for Remover {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if track == self.main && self.removal.is_some() {
            ServiceDemand::TRACKS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if track == self.main {
            bundle.removals.extend(self.removal.take());
        }
        bundle
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn track_removed(&mut self, track: TrackId) {
        self.removed.push(track);
    }
}

/// The actions given to the mirror play in the authority at the same step, in the same order: both
/// worlds end equal. Fault caught: an action applied one step late, lost, or played twice.
#[test]
fn the_authority_plays_the_actions_of_its_mirror() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired_counting(&mut bench, "l9.copies");
        resume(&mut bench, pair.mirror);
        for digit in 1..=9 {
            press(&mut bench, pair.mirror, digit);
            bench.step();
        }
        let at = pause(&mut bench, pair.mirror);
        for track in [pair.authority, pair.mirror] {
            assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(at) });
            assert_eq!(bench.steps(track), at);
        }
        assert_eq!(status(&bench, pair.mirror).copied, 9);
        assert_equal(&mut bench, pair);
        // One of them dropped in one world alone: the test of the equality sees it.
        assert!(tally(&mut bench, pair.mirror).digits > 0);
    });
}

/// A game action sent to the authority is refused: applied there alone, it would part the worlds.
#[test]
fn the_authority_refuses_the_actions_sent_to_it() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.refused", SPEC);
        resume(&mut bench, pair.mirror);
        let sent = bench.call(pair.authority, "tally.action.run", "{\"digit\":1}");
        assert_failed(&bench.final_answer(sent), codes::PAIRING_INPUT_TO_AUTHORITY);
        pause(&mut bench, pair.mirror);
        assert_equal(&mut bench, pair);
        assert_eq!(tally(&mut bench, pair.mirror), Tally::default());
    });
}

/// A player added then removed, asked on either track, changes both worlds at the same step, one
/// answer each.
#[test]
fn pair_player_changes_apply_same_step() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired_counting(&mut bench, "l9.players");
        resume(&mut bench, pair.mirror);
        // The number of a player gone is not given again.
        for (asked_on, player) in [(pair.mirror, 1), (pair.authority, 2)] {
            let add = bench.call(asked_on, "play.player.add", "{}");
            let answer = bench.final_answer(add);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            bench.steps_of_time(3);
            let player = format!("{{\"player\":{player}}}");
            let remove = bench.call(asked_on, "play.player.remove", &player);
            let answer = bench.final_answer(remove);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            bench.steps_of_time(3);
        }
        pause(&mut bench, pair.mirror);
        // Each step wrote the number of its players: one step apart, the tallies differ.
        assert_equal(&mut bench, pair);
        assert!(tally(&mut bench, pair.mirror).order > 0);
    });
}

/// A pair whose worlds differ stays paused, the types that differ said.
#[test]
fn pair_resumes_only_when_worlds_match() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.match", SPEC);
        let alone = bench
            .rig
            .home_lot(pair.mirror)
            .world
            .create_now(&mut ReflectedValues(&[(Row::DECL, &Row { value: 7 })]));
        let Ok(alone) = alone else {
            panic!("the row is born");
        };
        let refused = bench.call(pair.mirror, FrameResumeCommand::NAME, "{}");
        let answer = bench.final_answer(refused);
        assert_failed(&answer, codes::PAIRING_OUT_OF_STEP);
        assert_eq!(detail(&answer, "types").as_deref(), Some("tally.row"));
        assert_eq!(bench.steps(pair.mirror), 0, "nothing played");
        assert!(
            bench
                .rig
                .home_lot(pair.mirror)
                .world
                .destroy_now(alone)
                .is_ok()
        );
        resume(&mut bench, pair.mirror);
        bench.steps_of_time(TO_LEVEL);
        assert!(bench.steps(pair.authority) > 0);
    });
}

/// Paused, advanced step by step, resumed: the two tracks stay at the same step, their worlds
/// equal.
#[test]
fn pair_pause_step_resume_stays_matched() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired_counting(&mut bench, "l9.control");
        for turn in 1..=3 {
            resume(&mut bench, pair.mirror);
            press(&mut bench, pair.mirror, turn);
            bench.steps_of_time(5);
            let at = pause(&mut bench, pair.authority);
            press(&mut bench, pair.mirror, 9);
            let step = bench.call(pair.mirror, FrameStepCommand::NAME, "{\"steps\":3}");
            let answer = bench.final_answer(step);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            for track in [pair.authority, pair.mirror] {
                let paused = TrackState::Paused {
                    at: TickIndex(at + 3),
                };
                assert_eq!(bench.state(track), paused);
            }
            assert_equal(&mut bench, pair);
        }
    });
}

/// At every length of a lot and with one or several workers, time leaping or not, neither track
/// ever waits for the other at once, and the mirror never leads by more than the lead.
#[test]
fn pair_lockstep_never_deadlocks() {
    within(|| {
        for workers in [1, 2, 4] {
            for max_ticks in 1..=5 {
                let mut bench = bench_of(workers);
                let spec = PairSpec { max_ticks, ..SPEC };
                let pair = paired(&mut bench, "l9.march", spec);
                resume(&mut bench, pair.mirror);
                for turn in 0..12 {
                    bench.leap(turn % 4);
                    let before = bench.steps(pair.authority) + bench.steps(pair.mirror);
                    bench.step();
                    bench.step();
                    let status = status(&bench, pair.mirror);
                    assert!(status.advance <= u64::from(status.lead), "{status:?}");
                    let after = bench.steps(pair.authority) + bench.steps(pair.mirror);
                    assert!(after > before, "{workers} {max_ticks}: both wait");
                }
                let at = pause(&mut bench, pair.mirror);
                assert_eq!(bench.steps(pair.authority), at);
                assert_eq!(bench.steps(pair.mirror), at);
            }
        }
    });
}

/// Whether each world of `pair`, at home, says its pair in motion.
fn marks(bench: &mut Bench, pair: TrackPair) -> [bool; 2] {
    [pair.authority, pair.mirror].map(|side| bench.rig.home_lot(side).world.pair_running())
}

/// The mark of a pair in motion is on both worlds while it plays, and on none once it is paused or
/// ended: what refuses a change of one world alone reads it. Fault caught: a mark never set, or
/// left on a world alone.
#[test]
fn the_pair_mark_follows_resume_and_pause() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.mark", SPEC);
        bench.step();
        assert_eq!(marks(&mut bench, pair), [false; 2], "formed, paused");
        for _ in 0..2 {
            resume(&mut bench, pair.mirror);
            bench.steps_of_time(TO_LEVEL);
            assert_eq!(marks(&mut bench, pair), [true; 2], "in motion");
            pause(&mut bench, pair.mirror);
            bench.step();
            assert_eq!(marks(&mut bench, pair), [false; 2], "paused");
        }
        resume(&mut bench, pair.mirror);
        bench.steps_of_time(TO_LEVEL);
        assert!(bench.rig.conductor.unpair_tracks(pair.mirror).is_ok());
        bench.step();
        assert_eq!(marks(&mut bench, pair), [false; 2], "ended");
    });
}

/// While a lot of the authority stays out, the mirror plays up to its lead and waits there; that lot
/// home, both play on. Alone: it raises `GATE`. Fault caught: a mirror without a bound, which the
/// turns of `pair_lockstep_never_deadlocks` never see, the authority catching up at each.
#[test]
fn the_mirror_waits_at_its_lead() {
    within_alone(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.lead", SPEC);
        resume(&mut bench, pair.mirror);
        bench.steps_of_time(TO_LEVEL);
        let gate = Lift::holding(&GATE);
        let held = bench.call(pair.authority, holds::GateCommand::NAME, "{}");
        wait_for("the lot of the authority out", || {
            bench.cycle();
            bench.rig.conductor.track_lot(pair.authority).is_none()
        });
        let lead = u64::from(SPEC.lead());
        wait_for("the mirror at its lead", || {
            bench.leap(1);
            bench.cycle();
            status(&bench, pair.mirror).advance >= lead
        });
        for _ in 0..SPEC.lead() {
            bench.leap(1);
            wait_for("the mirror home", || {
                bench.cycle();
                bench.rig.conductor.track_lot(pair.mirror).is_some()
            });
        }
        assert_eq!(status(&bench, pair.mirror).advance, lead);
        let before = (bench.steps(pair.authority), bench.steps(pair.mirror));
        drop(gate);
        assert_eq!(bench.final_answer(held).status, Status::Done);
        bench.steps_of_time(TO_LEVEL);
        assert!(bench.steps(pair.authority) > before.0);
        assert!(bench.steps(pair.mirror) > before.1);
        pause(&mut bench, pair.mirror);
        assert_equal(&mut bench, pair);
    });
}

/// Two players at their full quota while the mirror catches up, all its lead long, before the authority
/// reads one copy: the queue holds them all, and both worlds end equal. Alone: it raises `GATE`. Fault
/// caught: a queue of the actions of fewer steps, which refuses one in the mirror.
#[test]
fn pair_queue_holds_a_catchup_lot() {
    within_alone(|| {
        let mut bench = bench_of(WORKERS);
        let quota = TallyPlaySettings::default().max_per_tick;
        // The quota of two players.
        let spec = PairSpec::for_actions(SPEC.max_ticks, 2 * quota);
        let pair = paired(&mut bench, "l9.catchup", spec);
        resume(&mut bench, pair.mirror);
        let add = bench.call(pair.mirror, "play.player.add", "{}");
        assert_eq!(bench.final_answer(add).status, Status::Done);
        let registry = std::sync::Arc::clone(bench.registry());
        let mut second = CallSource::interface(31);
        second.set_grants(Grants::interface().grant_all());
        let mut by_second = |name: &str, args: &str| {
            let request = CallRequest {
                track: Some(pair.mirror),
                ..CallRequest::json(name, args)
            };
            registry.call(&mut second, request)
        };
        let bound = by_second("play.binding.set", "{\"player\":1}");
        assert!(matches!(bound, CallTicket::Ready(said) if said.status == Status::Done));
        bench.steps_of_time(TO_LEVEL);
        let gate = Lift::holding(&GATE);
        let held = bench.call(pair.authority, holds::GateCommand::NAME, "{}");
        wait_for("the lot of the authority out", || {
            bench.cycle();
            bench.rig.conductor.track_lot(pair.authority).is_none()
        });
        let at_home =
            |bench: &mut Bench, track: TrackId| bench.rig.conductor.track_lot(track).is_some();
        wait_for("the mirror home", || {
            bench.cycle();
            at_home(&mut bench, pair.mirror)
        });
        let mut steps_given = 0;
        while status(&bench, pair.mirror).advance < u64::from(spec.lead()) {
            for _ in 0..quota {
                press(&mut bench, pair.mirror, 1);
                let queued = by_second("tally.action.run", "{\"digit\":2}");
                assert!(matches!(queued, CallTicket::Queued(_)));
            }
            steps_given += 1;
            let before = bench.steps(pair.mirror);
            bench.leap(1);
            wait_for("the next step of the mirror", || {
                bench.cycle();
                at_home(&mut bench, pair.mirror) && bench.steps(pair.mirror) > before
            });
        }
        // The authority read none of them: more than half of the room.
        assert!(
            steps_given * 2 > spec.lead() + 1,
            "{steps_given} steps given"
        );
        drop(gate);
        assert_eq!(bench.final_answer(held).status, Status::Done);
        bench.steps_of_time(2 * TO_LEVEL);
        pause(&mut bench, pair.mirror);
        let copied = u64::from(steps_given * 2 * quota);
        assert_eq!(status(&bench, pair.mirror).copied, copied);
        assert_equal(&mut bench, pair);
    });
}

/// A step that fails on one side stops the pair without a track left waiting for good: a resume
/// realigns both, which play on, equal.
#[test]
fn a_pair_resumes_after_a_step_of_one_side_failed() {
    within(|| {
        let systems = [StepSystem::core(&AWAKE), StepSystem::core(&BREAKER)];
        for side in 0..2 {
            let mut bench = bench_of(WORKERS);
            let (pair, worlds) = paired_of(&mut bench, "l9.failed", &systems);
            resume(&mut bench, pair.mirror);
            bench.steps_of_time(TO_LEVEL);
            Bench::break_next(worlds[side]);
            bench.steps_of_time(TO_LEVEL);
            let before = (bench.steps(pair.authority), bench.steps(pair.mirror));
            bench.steps_of_time(TO_LEVEL);
            let after = (bench.steps(pair.authority), bench.steps(pair.mirror));
            assert_eq!(before, after, "side {side}: the pair stopped");
            resume(&mut bench, pair.mirror);
            bench.steps_of_time(TO_LEVEL);
            assert!(bench.steps(pair.authority) > after.0, "side {side}");
            assert!(bench.steps(pair.mirror) > after.1, "side {side}");
            pause(&mut bench, pair.mirror);
            assert_equal(&mut bench, pair);
        }
    });
}

/// Fixed (test): the steps a held side of a pair still plays before the step a replay holds it at.
const TO_HOLD: u64 = 4;

/// Whichever side of a pair a replay holds, the other waits for it and still empties its mailbox; the
/// hold gone, both play on. Fault posed: the mailbox emptied for a paused side alone → full, it holds
/// back the service of the main track, which the replay waits the answer of: both stand still until
/// `script.hold_max_ms`.
#[test]
fn a_side_held_by_a_replay_leaves_the_mailbox_of_the_other_emptied() {
    within(|| {
        for holds_mirror in [false, true] {
            let mut bench = bench_of(WORKERS);
            let pair = paired(&mut bench, "l9.replay", SPEC);
            resume(&mut bench, pair.mirror);
            let (held, waits, ahead) = if holds_mirror {
                (pair.mirror, pair.authority, 0)
            } else {
                (pair.authority, pair.mirror, u64::from(SPEC.lead()))
            };
            let at = bench.steps(pair.mirror) + TO_HOLD;
            hold_for_replay(bench.registry(), held, Some(TickIndex(at)));
            bench.steps_of_time(3 * TO_LEVEL);
            let stopped = (at, at + ahead);
            assert_eq!((bench.steps(held), bench.steps(waits)), stopped);
            let mut settings = TrialSettings::new();
            let _ = settings.track_born(waits, "waits");
            let delta = settings
                .written("trial.track.weight@waits", 1)
                .take_delta(PublishTarget::Track(waits));
            let Some(delta) = delta else {
                panic!("a buffer for the side that waits");
            };
            let mailbox = &mut bench.rig.home_lot(waits).mailbox;
            assert!(mailbox.push(delta, TickIndex(stopped.1)).is_ok());
            bench.step();
            assert!(bench.rig.home_lot(waits).mailbox.is_empty());
            assert_eq!((bench.steps(held), bench.steps(waits)), stopped);
            hold_for_replay(bench.registry(), held, None);
            bench.steps_of_time(TO_LEVEL);
            assert!(bench.steps(held) > stopped.0, "the side held plays on");
            assert!(bench.steps(waits) > stopped.1, "and so does the other");
        }
    });
}

/// The mirror that waits for an authority stopped by a fault still empties its mailbox. Fault caught: a
/// mailbox left full, whose next buffer waits on the route and holds back the service of the main
/// track, settings and global commands with it, until a resume.
#[test]
fn a_mirror_that_waits_empties_its_mailbox() {
    within(|| {
        let systems = [StepSystem::core(&AWAKE), StepSystem::core(&BREAKER)];
        let mut bench = bench_of(WORKERS);
        let (pair, [truth, _]) = paired_of(&mut bench, "l9.mail", &systems);
        resume(&mut bench, pair.mirror);
        bench.steps_of_time(TO_LEVEL);
        Bench::break_next(truth);
        bench.steps_of_time(TO_LEVEL);
        let before = bench.steps(pair.mirror);
        let mut settings = TrialSettings::new();
        let _ = settings.track_born(pair.mirror, "waits");
        let delta = settings
            .written("trial.track.weight@waits", 1)
            .take_delta(PublishTarget::Track(pair.mirror));
        let Some(delta) = delta else {
            panic!("a buffer for the mirror");
        };
        let mailbox = &mut bench.rig.home_lot(pair.mirror).mailbox;
        assert!(mailbox.push(delta, TickIndex(before)).is_ok());
        // The first asks for its steps and learns that it waits, the second empties its mailbox.
        bench.steps_of_time(2);
        assert!(bench.rig.home_lot(pair.mirror).mailbox.is_empty());
        assert_eq!(bench.steps(pair.mirror), before, "no step played");
    });
}

/// A paused track whose dated queue is full of values of later steps starts no lot for the buffer
/// that waits in its mailbox: that lot could not take it. Fault caught: a lot of no step at each
/// cycle, as long as the pause.
#[test]
fn a_paused_track_full_of_later_values_starts_no_lot() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let track = bench.track("l9.full", true);
        let mut settings = TrialSettings::new();
        let _ = settings.track_born(track, "full");
        // Another value each time: the same again gives no buffer.
        let mut weight = 1;
        let mut written = || {
            weight = 3 - weight;
            settings
                .written("trial.track.weight@full", weight)
                .take_delta(PublishTarget::Track(track))
                .unwrap_or_else(|| panic!("a buffer for the track"))
        };
        bench.steps_of_time(2);
        while bench.rig.sim(track).queue.free() > 0 {
            let later = TickIndex(1000);
            bench
                .rig
                .sim_mut(track)
                .queue
                .push_settings(written(), later);
        }
        let waiting = written();
        let mailbox = &mut bench.rig.home_lot(track).mailbox;
        assert!(mailbox.push(waiting, TickIndex(0)).is_ok());
        let before = bench.rig.conductor.track_lots(track);
        bench.steps_of_time(TO_LEVEL);
        assert_eq!(bench.rig.conductor.track_lots(track), before);
        assert!(!bench.rig.home_lot(track).mailbox.is_empty(), "it waits");
    });
}

/// One track of a pair removed while it plays: the pair ends, and the track left plays on alone, a
/// mirror as a view. Fault caught: the track left that waits for the one gone, or a mirror that
/// names an authority gone.
#[test]
fn a_pair_ends_with_one_of_its_tracks() {
    within(|| {
        for mirror_goes in [false, true] {
            let mut bench = bench_of(WORKERS);
            let main = bench.track("l9.main", true);
            let pair = paired(&mut bench, "l9.removed", SPEC);
            resume(&mut bench, pair.mirror);
            bench.steps_of_time(TO_LEVEL);
            let (gone, left, role) = if mirror_goes {
                (pair.mirror, pair.authority, TrackRole::Authority)
            } else {
                (pair.authority, pair.mirror, TrackRole::View)
            };
            let mut remover = Remover {
                main,
                removal: Some(TrackRemoval::new(gone)),
                removed: Vec::new(),
            };
            let now = bench.rig.conductor.time();
            bench.rig.settle_with(&mut remover, now);
            assert_eq!(remover.removed, [gone]);
            assert!(bench.rig.conductor.pair_status(left).is_none());
            assert_eq!(bench.rig.sim(left).role, role);
            let before = bench.steps(left);
            bench.steps_of_time(2 * TO_LEVEL);
            assert!(
                bench.steps(left) >= before + u64::from(TO_LEVEL),
                "the track left plays on by its own clock"
            );
        }
    });
}

/// The speed of the mirror is that of the pair: the authority plays as many steps as it.
#[test]
fn pair_follows_mirror_clock() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.clock", SPEC);
        resume(&mut bench, pair.mirror);
        bench.steps_of_time(TO_LEVEL);
        let half = SimSpeed::new(0.5).unwrap_or(SimSpeed::NORMAL);
        let now = bench.rig.conductor.time();
        bench.rig.sim_mut(pair.mirror).clock.set_speed(half, now);
        let before = (bench.steps(pair.authority), bench.steps(pair.mirror));
        bench.steps_of_time(40);
        let played = (
            bench.steps(pair.authority) - before.0,
            bench.steps(pair.mirror) - before.1,
        );
        assert!((18..=23).contains(&played.1), "at half speed: {played:?}");
        assert!(
            played.0.abs_diff(played.1) <= u64::from(SPEC.lead()),
            "{played:?}"
        );
        // Twice as fast as the authority's own clock: the mirror never waits for it.
        let double = SimSpeed::new(2.0).unwrap_or(SimSpeed::NORMAL);
        let now = bench.rig.conductor.time();
        bench.rig.sim_mut(pair.mirror).clock.set_speed(double, now);
        let before = bench.steps(pair.mirror);
        bench.steps_of_time(40);
        let played = bench.steps(pair.mirror) - before;
        assert!((76..=82).contains(&played), "at double speed: {played}");
        // The speed of the authority alone is without effect.
        let now = bench.rig.conductor.time();
        let fast = SimSpeed::new(4.0).unwrap_or(SimSpeed::NORMAL);
        bench.rig.sim_mut(pair.authority).clock.set_speed(fast, now);
        bench.steps_of_time(20);
        let status = status(&bench, pair.mirror);
        assert!(
            bench.steps(pair.authority) <= bench.steps(pair.mirror),
            "{status:?}"
        );
    });
}

/// A pair forms of two fresh tracks alone, once.
#[test]
fn a_pair_forms_of_two_fresh_tracks() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.fresh", SPEC);
        let sim = bench.rig.conductor.tracks().get(pair.mirror);
        assert_eq!(
            sim.map(|sim| sim.role),
            Some(TrackRole::Mirror {
                authority: pair.authority
            })
        );
        let again = parts(&bench, SPEC);
        let refused = bench.rig.conductor.pair_tracks(pair, again);
        assert_eq!(
            refused.err().map(|error| error.code),
            Some(codes::PAIRING_EXISTS)
        );
        let played = bench.track("l9.played", false);
        let other = bench.track("l9.other", true);
        bench.steps_of_time(2);
        let parts = parts(&bench, SPEC);
        let refused = bench.rig.conductor.pair_tracks(
            TrackPair {
                authority: played,
                mirror: other,
            },
            parts,
        );
        assert_eq!(
            refused.err().map(|error| error.code),
            Some(codes::PAIRING_NEEDS_FRESH_TRACK)
        );
    });
}

/// A pair ended while its two worlds are equal: the authority goes on alone with everything the
/// mirror played, and takes its own actions.
#[test]
fn pairing_destroy_equal_loses_nothing() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired_counting(&mut bench, "l9.ended");
        resume(&mut bench, pair.mirror);
        press(&mut bench, pair.mirror, 7);
        bench.steps_of_time(TO_LEVEL);
        let at = pause(&mut bench, pair.mirror);
        assert_equal(&mut bench, pair);
        let before = tally(&mut bench, pair.authority);
        assert_eq!(
            bench.rig.conductor.unpair_tracks(pair.authority).ok(),
            Some(pair)
        );
        assert!(bench.rig.conductor.pair_status(pair.mirror).is_none());
        assert_eq!(tally(&mut bench, pair.authority), before);
        assert_eq!(bench.steps(pair.authority), at);
        // Alone: it plays by its own clock, its mirror still paused, and takes its actions.
        resume(&mut bench, pair.authority);
        let sent = bench.call(pair.authority, "tally.action.run", "{\"digit\":5}");
        let answer = bench.final_answer(sent);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        bench.steps_of_time(TO_LEVEL);
        assert!(bench.steps(pair.authority) > at);
        assert_eq!(bench.steps(pair.mirror), at);
    });
}

/// A pair ended on the march: the authority plays the last copies, then no hook of the pair stays on
/// either track. Faults caught: a hook left on a track that was out when the pair ended, called at
/// each step for nothing; the hook of the authority taken before it played the last copies.
#[test]
fn a_pair_ended_on_the_march_leaves_no_hook() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.ended_marching", SPEC);
        resume(&mut bench, pair.mirror);
        press(&mut bench, pair.mirror, 7);
        while status(&bench, pair.mirror).copied == 0 {
            bench.step();
        }
        bench
            .rig
            .conductor
            .unpair_tracks(pair.authority)
            .unwrap_or_else(|error| panic!("the pair ends: {error:?}"));
        bench.steps_of_time(TO_LEVEL);
        let copied = tally(&mut bench, pair.mirror);
        assert_eq!(tally(&mut bench, pair.authority), copied);
        for side in [pair.authority, pair.mirror] {
            pause(&mut bench, side);
            bench.cycle();
            let lot = bench
                .rig
                .conductor
                .track_lot(side)
                .unwrap_or_else(|| panic!("the track is home, paused"));
            assert!(lot.boundary.hook.is_none(), "{side}");
        }
    });
}

/// A call left for the authority while a lot of the mirror is out is played at its next lot of
/// steps, without waiting for more cycles than that lot takes to leave: the conductor asks each
/// track again as soon as the lot it waits for is back.
#[test]
fn a_call_to_the_other_track_waits_for_no_lot_but_its_own() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.waits", SPEC);
        resume(&mut bench, pair.mirror);
        bench.steps_of_time(TO_LEVEL);
        let call = bench.call(pair.authority, "tally.digit.add", "{\"digit\":4}");
        bench.cycle();
        bench.step();
        bench.step();
        assert!(bench.answered(call), "answered within two steps of time");
    });
}

/// Paused, the pair takes other bounds: its queue is reserved for them, and its march follows.
#[test]
fn a_paused_pair_takes_other_bounds() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.bounds", SPEC);
        let spec = PairSpec {
            max_ticks: 2,
            queue_capacity: 16,
        };
        resume(&mut bench, pair.mirror);
        bench.steps_of_time(TO_LEVEL);
        let other = parts(&bench, spec);
        assert!(bench.rig.conductor.resize_pair(pair.mirror, other).is_err());
        pause(&mut bench, pair.mirror);
        let other = parts(&bench, spec);
        assert!(bench.rig.conductor.resize_pair(pair.mirror, other).is_ok());
        assert_eq!(status(&bench, pair.mirror).lead, spec.lead());
        resume(&mut bench, pair.mirror);
        press(&mut bench, pair.mirror, 3);
        bench.steps_of_time(TO_LEVEL);
        pause(&mut bench, pair.mirror);
        assert_equal(&mut bench, pair);
        assert_eq!(tally(&mut bench, pair.authority).digits, 3);
        // In motion, the most steps of a lot changes alone: late, each track plays one a lot.
        assert!(
            bench
                .rig
                .conductor
                .set_pair_max_ticks(pair.mirror, 1)
                .is_ok()
        );
        resume(&mut bench, pair.mirror);
        let counts = |bench: &Bench, track| (bench.steps(track), step_lots(&bench.rig, track));
        for side in [pair.authority, pair.mirror] {
            let before = counts(&bench, side);
            for _ in 0..TO_LEVEL {
                bench.leap(2);
                bench.step();
            }
            let after = counts(&bench, side);
            assert!(after.0 > before.0);
            assert_eq!(after.0 - before.0, after.1 - before.1, "one step a lot");
        }
    });
}

/// A change of players asked on either side is answered by the track that received its call, once in
/// its own table: the hook of each side names its own track. Fault caught: a hook that names the
/// other track, whose call never ends.
#[test]
fn the_group_hook_passes_its_own_track() {
    within(|| {
        for of_authority in [false, true] {
            let mut bench = bench_of(WORKERS);
            let pair = paired_counting(&mut bench, "l9.own_track");
            let asked_on = if of_authority {
                pair.authority
            } else {
                pair.mirror
            };
            resume(&mut bench, pair.mirror);
            let before = players(&mut bench, pair.mirror).len();
            let add = bench.call(asked_on, "play.player.add", "{}");
            let answer = bench.final_answer(add);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            pause(&mut bench, pair.mirror);
            assert_eq!(players(&mut bench, pair.mirror).len(), before + 1);
            assert_equal(&mut bench, pair);
        }
    });
}

/// C-2 for a pair that plays: the conductor allocates nothing for its march, whether its time goes
/// on or leaps. What its hooks do on a worker is measured in the crate
/// (`the_hooks_of_a_pair_allocate_nothing`).
#[test]
fn paired_forward_allocates_nothing() {
    within(|| {
        let mut bench = bench_of(WORKERS);
        let pair = paired(&mut bench, "l9.allocation", SPEC);
        resume(&mut bench, pair.mirror);
        let play = |bench: &mut Bench, turns: u64| {
            for turn in 0..turns {
                if turn % 16 == 0 {
                    bench.leap(3);
                }
                bench.step();
            }
        };
        play(&mut bench, 100);
        let before = bench.steps(pair.authority);
        let allocations = allocations_of!(|| play(&mut bench, 1_000));
        assert_eq!(allocations, 0, "the march of a pair allocates nothing");
        assert!(
            bench.steps(pair.authority) >= before + 1_000,
            "the pair played"
        );
        pause(&mut bench, pair.mirror);
        assert_equal(&mut bench, pair);
    });
}

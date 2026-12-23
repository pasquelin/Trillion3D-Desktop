//! `frame.tracks.limit` reloaded while the loop runs (`docs/specs/P1-coeur-du-moteur/
//! 002-boucle-d-image`, §9): a new limit waits for the reload of the port of end; node S2 of the
//! main track tells the conductor the value that waits, node S6 of the next lot of service of the
//! main track reserves a port of the lots the limit needs, and on its return the conductor puts
//! it in the place of the port before, gives the table of the tracks and the facade the limit,
//! and says the port reloaded: the value runs. A limit lowered below the tracks that live removes
//! none: each plays on, and no track is added until fewer live than the limit. No port is
//! reserved nor dropped on the thread of the conductor: a reload in a steady state allocates
//! nothing there, and neither does a step after it.

use core::num::NonZeroU32;
use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use t3dd_base::test_support::{
    Lift, TEST_MODULE, TEST_WAIT_LIMIT, allocations_and_frees_of, name_key, until_within,
};
use t3dd_base::{NanoDuration, Nanos, Rate, TrackId};
use t3dd_command::InvocationId;
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{
    ConductorDrive, ConsumerState, FrameSettings, NoServices, ServiceBundle, ServiceDemand,
    ServiceSource, TrackGraphs,
};
use t3dd_frame::publish::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, SlotConsumer,
    SlotFeed,
};
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::settings::FrameTracksSettings;
use t3dd_frame::step::{StepSystem, StepTemplate};
use t3dd_frame::track::codes;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::setting_key;
use t3dd_settings::{Address, SettingValue, Source};
use t3dd_tasks::ExclusiveOutcome;

use super::clock::running_at;
use super::commands::project_write;
use super::home_settings::home_settings;
use super::service::{served, service_held, two_tracks_in, two_tracks_of, two_tracks_with};
use super::trial::{SECOND, add_track, bound_step, idle, service_graph, trial_world};
use crate::l2_common::journal::journal_lines_after;
use crate::l2_common::{Rig, STEP_120, TestStage, config, cycle_with, graph_of, spec, within};

/// Fixed (test): the steps played before a write, for the conductor to reach its steady state.
const WARM: u64 = 120;
/// Fixed (test): the steps played after a write: the lot that reads it, the lot that reserves
/// the port, the lot that pushes the reload, with room to spare.
const STEPS: u64 = 60;
/// Fixed (test): a limit raised past the default of the setting.
const RAISED: usize = 300;
/// Fixed (test): a limit lowered to the room of the table at the start, the lowest the check of
/// `frame.tracks` takes.
const LOWERED: usize = 4;
/// Fixed (test): a limit raised again, past the tracks that live.
const RAISED_AGAIN: usize = 8;

/// The limit at the start: the default of the setting.
fn at_start() -> usize {
    usize::from(FrameTracksSettings::default().limit)
}

/// `count` as the setting holds it.
fn unsigned(count: usize) -> SettingValue {
    SettingValue::Unsigned(u64::try_from(count).unwrap_or(u64::MAX))
}

/// Writes `limit` for `frame.tracks.limit` in a file of the project, the `made`-th written.
fn write_limit(service: &mut SettingsService, limit: usize, made: u64) {
    let entry = project_write(
        service.registry().decl_index(),
        FrameTracksSettings::LIMIT_NAME,
        unsigned(limit),
        made,
    );
    assert!(service.push(entry).is_ok());
}

/// A main track and a second track, born in the settings service of the set `frame.tracks`.
fn limit_rig() -> (Rig, TrackId) {
    let (rig, main, _) = two_tracks_of(&[("frame", FrameTracksSettings::DECL)], |_| {}, None);
    (rig, main)
}

/// The running value of `frame.tracks.limit`, as the settings service of the main track says.
fn running(rig: &mut Rig) -> Option<SettingValue> {
    running_at(rig, Address::Common, FrameTracksSettings::LIMIT_NAME)
}

/// A track added to `rig`, or the code of its refusal.
fn try_add(rig: &mut Rig, name: &str) -> Result<TrackId, t3dd_base::ErrorCode> {
    let mut world = trial_world();
    let step = bound_step(
        rig,
        &mut world,
        StepTemplate::ordinary(),
        &[StepSystem::core(&SECOND)],
    );
    let graphs = TrackGraphs {
        step,
        service: idle(rig),
        more: Vec::new(),
    };
    let spec = spec(name, Rate::whole(120), StepMode::Fixed, false);
    rig.conductor
        .add_track(&rig.scheduler, spec, world, graphs)
        .map_err(|refused| refused.code)
}

/// A limit raised then lowered while the loop runs: each runs once the port of end holds the
/// lots it needs, the table takes it, and a track past the limit lowered plays on; no track is
/// added until fewer live than it, and a limit raised again takes one at once. No lot finds the
/// port full. Faults caught: a value in force before its port; the port left at the limit before;
/// a track removed, or one added, past the limit lowered.
#[test]
fn a_limit_raised_then_lowered_runs_once_its_port_is_reserved() {
    within(|| {
        let (mut rig, main) = limit_rig();
        let start = rig.conductor.time();
        served(&mut rig, &[main], start, 0..WARM);
        assert_eq!(rig.conductor.port_capacity(), at_start() + 1);
        write_limit(home_settings(&mut rig), RAISED, 1);
        assert_eq!(
            running(&mut rig),
            Some(unsigned(at_start())),
            "the value waits for its port"
        );
        served(&mut rig, &[main], start, WARM..WARM + STEPS);
        assert_eq!(running(&mut rig), Some(unsigned(RAISED)));
        assert_eq!(rig.conductor.tracks().limit(), RAISED);
        assert_eq!(rig.conductor.port_capacity(), RAISED + 1);

        // Five tracks live, then the limit falls to four: the fifth plays on.
        let mut added = Vec::new();
        for name in ["l3b.third", "l3b.fourth", "l3b.fifth"] {
            added.push(add_track(&mut rig, name, &[StepSystem::core(&SECOND)], false).0);
        }
        let past = added.last().copied().unwrap_or(main);
        assert_eq!(rig.conductor.tracks().len(), 5);
        write_limit(home_settings(&mut rig), LOWERED, 2);
        served(&mut rig, &[main], start, WARM + STEPS..WARM + 2 * STEPS);
        assert_eq!(running(&mut rig), Some(unsigned(LOWERED)));
        assert_eq!(rig.conductor.tracks().limit(), LOWERED);
        assert_eq!(rig.conductor.tracks().len(), 5, "no track is removed");
        assert_eq!(
            rig.conductor.port_capacity(),
            5 + 1,
            "room for the lots of every track that lives"
        );
        let before = rig.conductor.track_steps(past);
        served(&mut rig, &[main], start, WARM + 2 * STEPS..WARM + 3 * STEPS);
        assert!(
            rig.conductor.track_steps(past) > before,
            "the track past the limit plays on"
        );
        assert_eq!(try_add(&mut rig, "l3b.sixth"), Err(codes::TRACK_LIMIT));

        // Raised again: a track is added at once.
        write_limit(home_settings(&mut rig), RAISED_AGAIN, 3);
        served(&mut rig, &[main], start, WARM + 3 * STEPS..WARM + 4 * STEPS);
        assert_eq!(running(&mut rig), Some(unsigned(RAISED_AGAIN)));
        assert!(try_add(&mut rig, "l3b.sixth").is_ok());
        assert_eq!(rig.conductor.port_capacity(), RAISED_AGAIN + 1);
        assert_eq!(rig.conductor.port_lost(), 0, "no lot finds the port full");
    });
}

/// A reload of the limit, in a steady state, allocates and frees nothing on the thread of the
/// conductor: the port is reserved by node S6, on a worker, and the port before goes back to a lot
/// to be dropped there; the steps after it allocate and free nothing either. Faults caught: a port
/// reserved, or a list grown, on the conductor's thread; the port before dropped there.
#[test]
fn a_reload_of_the_limit_allocates_nothing_on_the_conductor_thread() {
    within(|| {
        let (mut rig, main) = limit_rig();
        let start = rig.conductor.time();
        served(&mut rig, &[main], start, 0..WARM);
        write_limit(home_settings(&mut rig), RAISED, 1);
        let counted =
            allocations_and_frees_of!(|| served(&mut rig, &[main], start, WARM..WARM + STEPS));
        assert_eq!(running(&mut rig), Some(unsigned(RAISED)));
        assert_eq!(rig.conductor.port_capacity(), RAISED + 1);
        assert_eq!(
            counted,
            (0, 0),
            "a reload of the limit allocates and frees nothing on the thread of the conductor"
        );
        let after = allocations_and_frees_of!(|| {
            served(&mut rig, &[main], start, WARM + STEPS..WARM + 2 * STEPS);
        });
        assert_eq!(
            after,
            (0, 0),
            "the steps after the reload allocate and free nothing"
        );
    });
}

/// A port ordered for a limit lowered, too small once a track is born before it comes back, is
/// not taken: a port of the lots of every track that lives is ordered and taken in its place.
/// Fault caught: a port taken that holds fewer lots than the tracks may have in flight.
#[test]
fn a_port_too_small_for_a_track_born_since_its_order_is_ordered_again() {
    within(|| {
        let (mut rig, main) = limit_rig();
        let start = rig.conductor.time();
        served(&mut rig, &[main], start, 0..WARM);
        for name in ["l3b.third", "l3b.fourth", "l3b.fifth"] {
            let _ = add_track(&mut rig, name, &[StepSystem::core(&SECOND)], false);
        }
        let live = rig.conductor.tracks().len();
        write_limit(home_settings(&mut rig), LOWERED, 1);
        rig.ask_service(main);
        let now = start.saturating_add(NanoDuration(WARM * STEP_120));
        let ordered = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            cycle_with(&mut rig.conductor, &rig.scheduler, &mut NoServices, now);
            rig.conductor.port_ordered().is_some()
        });
        assert!(ordered, "a port is ordered for the limit lowered");
        assert_eq!(rig.conductor.port_ordered(), Some(live + 1));
        // Born before the port comes back: the port ordered is too small for it.
        let _ = add_track(&mut rig, "l3b.sixth", &[StepSystem::core(&SECOND)], false);
        served(&mut rig, &[main], start, WARM + 1..WARM + STEPS);
        assert_eq!(running(&mut rig), Some(unsigned(LOWERED)));
        assert_eq!(rig.conductor.tracks().limit(), LOWERED);
        assert_eq!(
            rig.conductor.port_capacity(),
            live + 2,
            "room for the lots of every track that lives, the one born since the order too"
        );
        assert_eq!(rig.conductor.port_lost(), 0, "no lot finds the port full");
    });
}

/// A port of end the scheduler refuses leaves the limit before in force: the journal says it,
/// and the value waits, never in force. The file of the project read again the same asks nothing;
/// the same value written again (its wait said again, as the end of `setting.project.set` does,
/// called here directly) orders a port again,
/// refused and said again. Faults caught: a limit taken without its port; a refusal that the same
/// value written again cannot try again.
#[test]
fn a_port_refused_by_the_scheduler_leaves_the_limit_before() {
    within(|| {
        // One place of port, the port in force holds it: a second is refused.
        let mut config = config(2, None);
        config.graph.ports_max = 1;
        let rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let (mut rig, main, _) = two_tracks_in(
            rig,
            &[("frame", FrameTracksSettings::DECL)],
            (|_: &mut SettingsService| {}, None),
            &[StepSystem::core(&SECOND)],
            service_graph,
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let start = rig.conductor.time();
        served(&mut rig, &[main], start, 0..WARM);
        let said = format!(
            "{} stays at {}: the scheduler refused the port of end of {} lots",
            FrameTracksSettings::LIMIT_NAME,
            at_start(),
            RAISED + 1
        );
        let before = journal_lines_after(0, t3dd_frame::CHANNEL, &said);
        write_limit(home_settings(&mut rig), RAISED, 1);
        served(&mut rig, &[main], start, WARM..WARM + STEPS);
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, &said),
            before + 1,
            "the journal says the refusal once"
        );
        assert_eq!(rig.conductor.tracks().limit(), at_start());
        assert_eq!(rig.conductor.port_capacity(), at_start() + 1);
        assert_eq!(
            rig.conductor.port_ordered(),
            None,
            "no port is ordered again"
        );
        served(&mut rig, &[main], start, WARM + STEPS..WARM + 2 * STEPS);
        assert_eq!(
            running(&mut rig),
            Some(unsigned(at_start())),
            "the value waits, never in force"
        );
        // The file read again the same: nothing changed, nothing asked, no port ordered.
        write_limit(home_settings(&mut rig), RAISED, 2);
        served(&mut rig, &[main], start, WARM + 2 * STEPS..WARM + 3 * STEPS);
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, &said),
            before + 1,
            "the file read again the same orders nothing"
        );
        assert_eq!(rig.conductor.port_ordered(), None);
        // The same value written again: its wait said again, a port is ordered, refused, said.
        let service = home_settings(&mut rig);
        let key = setting_key(
            service.registry().decl_index(),
            FrameTracksSettings::LIMIT_NAME,
        );
        service.say_waits_again(InvocationId::NONE, key, Source::Project);
        served(&mut rig, &[main], start, WARM + 3 * STEPS..WARM + 4 * STEPS);
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, &said),
            before + 2,
            "the same value written again orders a port again"
        );
        assert_eq!(rig.conductor.tracks().limit(), at_start());
        assert_eq!(rig.conductor.port_ordered(), None);
    });
}

/// Cycles at `now` until only `left` lots are in flight: those held stay out.
fn settle_to(rig: &mut Rig, now: Nanos, left: usize) {
    let back = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        cycle_with(&mut rig.conductor, &rig.scheduler, &mut NoServices, now);
        rig.conductor.in_flight() == left
    });
    assert!(back, "the lots never came back");
}

/// A reload of the limit while two tracks play, the lot of service of the second in flight
/// through the port before: that port is replaced while a lot comes back through it, then, its
/// last lot back, unregistered and dropped by node S6 of a lot of service of the main track.
/// From the write until the port before is gone, the thread of the conductor allocates and frees
/// nothing. Fault caught: a port replaced dropped on the thread of the conductor.
#[test]
fn a_port_replaced_with_lots_in_flight_is_dropped_off_the_conductor_thread() {
    within(|| {
        let hold = Arc::new(AtomicBool::new(false));
        let (mut rig, main, other) = two_tracks_with(
            &[("frame", FrameTracksSettings::DECL)],
            |_| {},
            None,
            &[StepSystem::core(&SECOND)],
            |rig| service_held(rig, ServiceTemplate::track(), false, &hold),
        );
        let start = rig.conductor.time();
        let at = |step: u64| start.saturating_add(NanoDuration(step * STEP_120));
        served(&mut rig, &[main, other], start, 0..WARM);
        let lift = Lift::holding(&hold);
        rig.ask_service(other);
        settle_to(&mut rig, at(WARM), 1);
        write_limit(home_settings(&mut rig), RAISED, 1);
        let (allocated, freed) = allocations_and_frees_of!(|| {
            for step in WARM + 1..WARM + STEPS {
                rig.ask_service(main);
                settle_to(&mut rig, at(step), 1);
            }
        });
        assert_eq!(rig.conductor.port_capacity(), RAISED + 1);
        assert_eq!(
            rig.conductor.ports_replaced(),
            1,
            "the port before is replaced while a lot comes back through it"
        );
        drop(lift);
        let (allocated_after, freed_after) = allocations_and_frees_of!(|| {
            rig.play_steps_asking_service(main, start, WARM + STEPS, STEPS);
        });
        assert_eq!(running(&mut rig), Some(unsigned(RAISED)));
        assert_eq!(rig.conductor.ports_replaced(), 0, "the port before is gone");
        assert_eq!(
            (allocated + allocated_after, freed + freed_after),
            (0, 0),
            "the thread of the conductor allocates and frees nothing for the port before"
        );
    });
}

/// A consumer that takes the lanes of the transforms of every track, its reserve made for one
/// image, and keeps nothing of what it receives.
struct ReserveOnly {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
}

impl SlotConsumer for ReserveOnly {
    fn wants(&self) -> &ConsumerWants {
        &self.wants
    }

    fn reserve(&mut self) -> &mut ConsumerReserve {
        &mut self.reserve
    }

    fn receive(&mut self, _feed: &SlotFeed<'_>) {}
}

/// Past a limit lowered below the tracks that live, an image still takes a slot of each: a
/// consumer whose reserve holds one slot per track that lives is inscribed. Fault caught: a
/// reserve judged against the limit alone, refused for the tracks that live past it.
#[test]
fn a_reserve_of_a_slot_per_track_that_lives_is_taken_past_a_limit_lowered() {
    within(|| {
        let (mut rig, main) = limit_rig();
        let start = rig.conductor.time();
        for name in ["l3b.third", "l3b.fourth", "l3b.fifth"] {
            let _ = add_track(&mut rig, name, &[StepSystem::core(&SECOND)], false);
        }
        let live = rig.conductor.tracks().len();
        assert!(live > LOWERED, "more tracks live than the limit lowered");
        write_limit(home_settings(&mut rig), LOWERED, 1);
        served(&mut rig, &[main], start, 0..STEPS);
        assert_eq!(rig.conductor.tracks().limit(), LOWERED);
        let now = rig.conductor.time();
        let graph = graph_of(&rig.scheduler, "l3b.limit.image", |_, _| {
            Ok(ExclusiveOutcome::Finish)
        });
        let (output, generation) = rig
            .try_add_stage(name_key("limit_view"), TestStage::new(graph, 120, now))
            .unwrap_or_else(|error| panic!("the stage was not added: {error}"));
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("limit_scene")),
            module: TEST_MODULE,
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let slots = NonZeroU32::new(t3dd_base::saturated_u32(live))
            .unwrap_or_else(|| panic!("a slot per track that lives"));
        let reserve = ConsumerReserve::new(&wants, NonZeroU32::MIN, slots)
            .unwrap_or_else(|error| panic!("a reserve: {error}"));
        let Ok(mut lease) = rig.conductor.output_board().add_consumer(
            output,
            generation,
            Box::new(ReserveOnly { wants, reserve }),
        ) else {
            panic!("the board takes the consumer");
        };
        served(&mut rig, &[main], start, STEPS..STEPS + 1);
        assert_eq!(
            lease.state(),
            ConsumerState::Added,
            "an image takes a slot of each track that lives"
        );
    });
}

/// A facade that writes down the limits it is told.
#[derive(Default)]
struct LimitTold(Vec<usize>);

impl ServiceSource for LimitTold {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        ServiceDemand::NONE
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn tracks_limit(&mut self, limit: usize) {
        self.0.push(limit);
    }
}

/// The facade is told the limit once, as it runs, so that it sizes its tables by it. Fault
/// caught: a facade that keeps the limit of the start.
#[test]
fn the_facade_is_told_the_limit_reloaded() {
    within(|| {
        let (mut rig, main) = limit_rig();
        let start = rig.conductor.time();
        served(&mut rig, &[main], start, 0..WARM);
        write_limit(home_settings(&mut rig), RAISED, 1);
        let mut facade = LimitTold::default();
        for step in WARM..WARM + STEPS {
            rig.ask_service(main);
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
        }
        assert_eq!(running(&mut rig), Some(unsigned(RAISED)));
        assert_eq!(facade.0, [RAISED]);
    });
}

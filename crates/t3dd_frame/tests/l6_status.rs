//! The state of the frame loop, read by command
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` and
//! `009-surface-de-commande.md` §5, §9): the conductor writes it on its board at each cycle, the
//! host publishes the reading end with the registry, and `frame.status`, `frame.track.list` and
//! `frame.track.describe` read it on the caller's thread. The cycles of the conductor are led by
//! hand, at instants given: no test waits for a delay.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the probe of their test tracks and their stage, not their scripts"
)]
mod l2_common;

#[path = "l2_common/rest.rs"]
mod rest;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use t3dd_base::test_support::allocations_of;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT};

use t3dd_base::test_support::name_key;
use t3dd_base::{NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_collections::settings::NAME_MAX_BYTES_HIGHEST;
use t3dd_collections::{
    DEFAULT_NAME_MAX_BYTES, InlineVec, NameSettingsValues, apply_name_settings, name_status,
};
use t3dd_command::test_support::{local_person, result_at_once, test_registry};
use t3dd_command::{CallRequest, Envelope, Registry, codes as command_codes};
use t3dd_ecs::{TypeRegistry, WorldId};
use t3dd_frame::clock::StepMode;
use t3dd_frame::commands::{
    FRAME_SET, FrameStatus, STATE_PUBLISHED, StatusBoard, StatusReader, TrackEntry, TrackList,
};
use t3dd_frame::conductor::{
    ConductorDrive, ConductorWaiter, FrameSettings, LatenessReader, LatenessWindow, LotKind,
    MAIN_OUTPUT, OutputId, ParkWaiter, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
    WaitMethod, WaitPrecision, WakeCause, WakeHandle,
};
use t3dd_frame::service::{CompiledTrackGraphs, TrackBirth};
use t3dd_frame::track::{SimTrack, TrackGroup, TrackState, codes as track_codes};

use l2_common::facts::test_rules;
use l2_common::{
    ImageProbe, LetGo, MS, Probe, Rig, STEP_120, TestStage, config, idle_service, image_graph,
    spec, wakes, within, within_alone,
};
use rest::{Relay, seen_rig};
use t3dd_frame::commands::{FrameStatusCommand, FrameTrackDescribeCommand, FrameTrackListCommand};

/// The steps each track plays before the state is read.
const STEPS: u64 = 12;

/// The wakes at a deadline a waiter measures before the conductor takes it.
const WAKES_MEASURED: u32 = 20;

/// How far its deadlines are, in nanoseconds: what it sleeps to, whatever it is late by.
const WAKE_IN_NS: u64 = 50_000;

/// The lateness of each wake the waiter written outside the crate measures, in nanoseconds: a
/// power of two, the first value of its class.
const OUTSIDE_LATE_NS: u64 = 4_096;

/// A waiter written outside the crate, which keeps its own window of lateness: it parks the
/// thread until the deadline, and says through its window how late it woke.
struct OutsideWaiter {
    clock: t3dd_base::MonotonicClock,
    handle: WakeHandle,
    window: LatenessWindow,
}

impl ConductorWaiter for OutsideWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        let Some(deadline) = deadline else {
            std::thread::park();
            return WakeCause::Woken;
        };
        let now = self.clock.now();
        if now < deadline {
            std::thread::park_timeout(core::time::Duration::from_nanos(deadline.0 - now.0));
        }
        self.window.outcome(self.clock.now(), Some(deadline))
    }

    fn wake_handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    fn precision(&self) -> WaitPrecision {
        self.window.precision(WaitMethod::Park)
    }

    fn lateness(&self) -> LatenessReader {
        self.window.reader(WaitMethod::Park)
    }
}

/// A registry with the commands `frame.*`, and the board published when given.
fn registry(reader: Option<StatusReader>) -> Registry {
    let published: Vec<Box<dyn core::any::Any + Send + Sync>> = reader
        .map(|reader| Box::new(reader) as _)
        .into_iter()
        .collect();
    test_registry(&[&FRAME_SET], published).unwrap_or_else(|said| panic!("{said}"))
}

/// Makes `name` with `args` as a person on the machine; the envelope, at once.
fn call(registry: &Registry, name: &str, args: &str) -> Box<Envelope> {
    t3dd_command::test_support::call_now(
        registry,
        &mut local_person(false),
        CallRequest::json(name, args),
    )
}

/// A conductor with a board, its reading end, and three tracks at 120 steps a second: two in
/// a group, the third born paused.
struct Scene {
    rig: Rig,
    reader: StatusReader,
    probe: Arc<Probe>,
    grouped: [TrackId; 2],
    born_paused: TrackId,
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

impl Scene {
    fn new() -> Self {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let (board, reader) = StatusBoard::new();
        rig.conductor.set_status_board(Some(Box::new(board)));
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let first = rig.add_track("l6.first", Rate::whole(120), false, &probe, service);
        let service = idle_service(&rig.scheduler);
        let second = rig.add_track("l6.second", Rate::whole(120), false, &probe, service);
        let service = idle_service(&rig.scheduler);
        let born_paused = rig.add_track("l6.paused", Rate::whole(60), true, &probe, service);
        let tracks = match InlineVec::from_slice(&[first, second]) {
            Some(tracks) => tracks,
            None => panic!("two tracks hold in a group"),
        };
        if let Err(error) = rig.conductor.form_group(TrackGroup {
            tracks,
            check: None,
        }) {
            panic!("the group is formed: {error}");
        }
        Self {
            rig,
            reader,
            probe,
            grouped: [first, second],
            born_paused,
        }
    }

    /// Plays `steps` steps from the conductor's start; the instant after them.
    fn play(&mut self, steps: u64) -> Nanos {
        let start = self.rig.conductor.time();
        self.rig.play_steps(start, 0, steps);
        start.saturating_add(NanoDuration(steps * STEP_120))
    }
}

#[test]
fn frame_commands_reachable() {
    within(|| {
        let none = registry(None);
        for name in [
            FrameStatusCommand::NAME,
            FrameTrackListCommand::NAME,
            FrameTrackDescribeCommand::NAME,
        ] {
            let decl = none
                .find(name)
                .and_then(|id| none.decl(id))
                .unwrap_or_else(|| panic!("{name} is declared"));
            assert!(decl.plan.is_none(), "{name} changes nothing: no plan");
            assert!(!decl.examples.is_empty(), "{name}: an example");
        }
        // The event a wait follows beside its own
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
        // A19.176), declared with the set: a subscriber reaches it.
        assert!(
            none.topic(STATE_PUBLISHED.name).is_some(),
            "{} is a topic of the registry",
            STATE_PUBLISHED.name
        );
        // No frame loop in the host: nothing to read, said.
        let envelope = call(&none, FrameStatusCommand::NAME, "{}");
        assert_eq!(envelope.error_code(), Some(command_codes::UNAVAILABLE));
        // A loop whose conductor has not cycled yet: its state is not written, said.
        let mut scene = Scene::new();
        let published = registry(Some(scene.reader.clone()));
        let envelope = call(&published, FrameTrackListCommand::NAME, "{}");
        assert_eq!(envelope.error_code(), Some(command_codes::UNAVAILABLE));
        // Once it cycled, each command answers.
        scene.play(1);
        let status: FrameStatus = result_at_once(&published, FrameStatusCommand::NAME, "{}");
        assert_eq!(status.tracks.len(), 3);
        let list: TrackList = result_at_once(&published, FrameTrackListCommand::NAME, "{}");
        assert_eq!(list.tracks.len(), 3);
        let described: TrackEntry = result_at_once(
            &published,
            FrameTrackDescribeCommand::NAME,
            "{\"track\":\"0\"}",
        );
        assert_eq!(described.track, 0);
    });
}

#[test]
fn status_says_role_group_and_state() {
    within(|| {
        let mut scene = Scene::new();
        let after = scene.play(STEPS);
        // The second track of the group paused by hand, as a command will.
        let [first, second] = scene.grouped;
        let paused_at = scene.rig.sim_mut(second).pause(after);
        scene.rig.settle(after);
        let registry = registry(Some(scene.reader.clone()));
        let status: FrameStatus = result_at_once(&registry, FrameStatusCommand::NAME, "{}");
        let entry = |track: TrackId| {
            status
                .tracks
                .iter()
                .find(|entry| entry.track == u32::from(track.to_raw()))
                .unwrap_or_else(|| panic!("the track {} is said", track.to_raw()))
        };
        let (one, two, three) = (entry(first), entry(second), entry(scene.born_paused));
        // Every track is said, the main one marked: the first added with a main graph of
        // service.
        assert_eq!(status.tracks.len(), 3);
        assert_eq!(
            scene.rig.conductor.main_track(),
            Some(first),
            "the first track is main"
        );
        assert!(one.main);
        assert!(!two.main);
        assert!(!three.main);
        // Role and group: the two grouped tracks share their group, the third has none.
        assert_eq!(one.role, "authority");
        assert!(one.group.is_some());
        assert_eq!(one.group, two.group);
        assert_eq!(three.group, None);
        // State: the first plays, the second is paused where it stopped, the third at step 0.
        assert_eq!(one.state, "awake");
        assert_eq!(
            one.counts.steps_played,
            scene.rig.conductor.track_steps(first).unwrap_or(0)
        );
        assert!(one.counts.steps_played >= STEPS);
        assert_eq!(two.state, "paused");
        assert_eq!(two.progress.state_tick, Some(paused_at.0));
        assert_eq!(three.state, "paused");
        assert_eq!(three.progress.state_tick, Some(0));
        assert_eq!(three.counts.steps_played, 0);
        // The clock of each track, and its ring asked and in effect.
        assert_eq!(one.rate, "120");
        assert_eq!(three.rate, "60");
        assert_eq!(one.step_mode, "fixed");
        assert_eq!(one.clock_mode, "realtime");
        let (asked, in_effect) = scene
            .rig
            .conductor
            .pipeline_slots(first)
            .unwrap_or_default();
        assert_eq!(one.counts.pipeline_slots_asked as usize, asked);
        assert_eq!(one.counts.pipeline_slots as usize, in_effect);
        // The conductor: its cycles, as it counted them.
        assert_eq!(
            status.conductor.cycle.tally.cycles,
            scene.rig.conductor.status().tally.cycles
        );
        assert!(status.outputs.is_empty());
        // One track by its name, and by its number; the list says each.
        let described: TrackEntry = result_at_once(
            &registry,
            FrameTrackDescribeCommand::NAME,
            "{\"track\":\"l6.second\"}",
        );
        assert_eq!(&described, two);
        let only: FrameStatus =
            result_at_once(&registry, FrameStatusCommand::NAME, "{\"track\":\"2\"}");
        assert_eq!(only.tracks.as_slice(), core::slice::from_ref(three));
        let list: TrackList = result_at_once(&registry, FrameTrackListCommand::NAME, "{}");
        let names: Vec<&str> = list
            .tracks
            .iter()
            .map(|track| track.name.as_str())
            .collect();
        assert_eq!(names, ["l6.first", "l6.second", "l6.paused"]);
        // A track no number nor name names is refused.
        let envelope = call(
            &registry,
            FrameTrackDescribeCommand::NAME,
            "{\"track\":\"l6.none\"}",
        );
        assert_eq!(envelope.error_code(), Some(track_codes::UNKNOWN_TRACK));
    });
}

/// A track named as the number of another track is reached by its name; the number still
/// reaches the other track under any other text of it.
#[test]
fn a_track_named_as_a_number_is_reached_by_its_name() {
    within(|| {
        let mut scene = Scene::new();
        let [_, second] = scene.grouped;
        let service = idle_service(&scene.rig.scheduler);
        let probe = Arc::clone(&scene.probe);
        let named = scene
            .rig
            .add_track("1", Rate::whole(120), true, &probe, service);
        scene.play(1);
        assert_eq!(second.to_raw(), 1, "the second track is number 1");
        assert_ne!(named, second, "another track than number 1");
        let registry = registry(Some(scene.reader.clone()));
        let by_name: TrackEntry = result_at_once(
            &registry,
            FrameTrackDescribeCommand::NAME,
            "{\"track\":\"1\"}",
        );
        assert_eq!(by_name.track, u32::from(named.to_raw()));
        assert_eq!(by_name.name, "1");
        let only: FrameStatus =
            result_at_once(&registry, FrameStatusCommand::NAME, "{\"track\":\"1\"}");
        assert_eq!(only.tracks.as_slice(), core::slice::from_ref(&by_name));
        for text in ["01", "+1"] {
            let args = format!("{{\"track\":\"{text}\"}}");
            let by_number: TrackEntry =
                result_at_once(&registry, FrameTrackDescribeCommand::NAME, &args);
            assert_eq!(by_number.track, u32::from(second.to_raw()), "{text}");
        }
    });
}

/// The longest name `name.max_bytes` allows, in force for the whole process while held, put in
/// force as the facade does; its default given back when dropped, whether the checks passed or
/// not: no other test of the program puts another in force.
struct LongestName;

impl LongestName {
    fn hold(max_bytes: u32) -> Self {
        put_longest_name(max_bytes);
        Self
    }
}

impl Drop for LongestName {
    fn drop(&mut self) {
        put_longest_name(DEFAULT_NAME_MAX_BYTES);
    }
}

/// Puts `max_bytes` in force as `name.max_bytes`, the shards of the table of names kept: those
/// in force, or those it would take.
fn put_longest_name(max_bytes: u32) {
    let intern_shards = name_status().shards;
    let _shards = apply_name_settings(&NameSettingsValues {
        max_bytes,
        intern_shards,
    });
}

/// A track whose name is as long as a name may be (`name.max_bytes`), by default and at the
/// highest bound of the setting, is found by that name, the one `frame.track.list` gives, by
/// `frame.status` and `frame.track.describe`. Alone among the tests of the program while the
/// longest name is raised: it holds for the whole process.
#[test]
fn a_long_track_name_is_read_by_its_name() {
    within_alone(|| {
        for longest in [DEFAULT_NAME_MAX_BYTES, NAME_MAX_BYTES_HIGHEST] {
            let _longest = LongestName::hold(longest);
            let mut scene = Scene::new();
            let prefix = format!("l6.long.{longest}.");
            let bytes = match usize::try_from(longest) {
                Ok(bytes) => bytes,
                Err(_) => panic!("the longest name fits in memory"),
            };
            let name = format!("{prefix}{}", "n".repeat(bytes - prefix.len()));
            let service = idle_service(&scene.rig.scheduler);
            let probe = Arc::clone(&scene.probe);
            let track = scene
                .rig
                .add_track(&name, Rate::whole(120), true, &probe, service);
            scene.play(1);
            let registry = registry(Some(scene.reader.clone()));
            let list: TrackList = result_at_once(&registry, FrameTrackListCommand::NAME, "{}");
            assert!(
                list.tracks.iter().any(|entry| entry.name == name),
                "the list gives the name of {longest} bytes"
            );
            let args = format!("{{\"track\":\"{name}\"}}");
            let described: TrackEntry =
                result_at_once(&registry, FrameTrackDescribeCommand::NAME, &args);
            assert_eq!(described.track, u32::from(track.to_raw()));
            let only: FrameStatus = result_at_once(&registry, FrameStatusCommand::NAME, &args);
            assert_eq!(only.tracks.as_slice(), core::slice::from_ref(&described));
        }
    });
}

#[test]
fn wait_centiles_read_by_the_command() {
    within(|| {
        // A waiter that measured its wakes before the conductor takes it: the waits that slept
        // to their deadline, whatever their lateness.
        let settings = FrameSettings::default();
        let mut rig = Rig::with_waiter(
            &config(2, None),
            &settings,
            ConductorDrive::Owned,
            |scheduler| {
                let clock = scheduler.clock();
                let mut waiter = ParkWaiter::new(
                    clock,
                    NanoDuration(0),
                    wakes(settings.wait_precision_window),
                );
                while waiter.precision().samples < WAKES_MEASURED {
                    let _ = waiter
                        .wait_until(Some(clock.now().saturating_add(NanoDuration(WAKE_IN_NS))));
                }
                Box::new(waiter)
            },
        );
        let (board, reader) = StatusBoard::new();
        rig.conductor.set_status_board(Some(Box::new(board)));
        let registry = registry(Some(reader));
        let now = rig.conductor.time();
        rig.settle(now);
        let window = rig.conductor.wait_precision();
        assert!(window.samples >= WAKES_MEASURED);
        let status: FrameStatus = result_at_once(&registry, FrameStatusCommand::NAME, "{}");
        let said = &status.conductor;
        assert_eq!(said.wait_samples, window.samples);
        assert_eq!(said.wait_p99_ns, window.p99_ns);
        assert_eq!(said.wait_p999_ns, window.p999_ns);
        assert_eq!(said.wait_method, "park");
    });
}

/// A waiter written outside the crate feeds the board through its own window: the wakes it
/// measured, and only those at their deadline, are what `frame.status` says, and what the
/// waiter says of its precision.
#[test]
fn an_outside_waiter_feeds_the_board() {
    within(|| {
        let settings = FrameSettings::default();
        let mut rig = Rig::with_waiter(
            &config(2, None),
            &settings,
            ConductorDrive::Owned,
            |scheduler| {
                let mut window = LatenessWindow::new(wakes(settings.wait_precision_window));
                for wake in 0..u64::from(WAKES_MEASURED) {
                    let deadline = Nanos((wake + 1) * WAKE_IN_NS);
                    let late = deadline.saturating_add(NanoDuration(OUTSIDE_LATE_NS));
                    assert_eq!(window.outcome(late, Some(deadline)), WakeCause::Deadline);
                    // Woken before its deadline: nothing measured.
                    assert_eq!(
                        window.outcome(Nanos(deadline.0 - 1), Some(deadline)),
                        WakeCause::Woken
                    );
                }
                Box::new(OutsideWaiter {
                    clock: scheduler.clock(),
                    handle: WakeHandle::of_current_thread(),
                    window,
                })
            },
        );
        let (board, reader) = StatusBoard::new();
        rig.conductor.set_status_board(Some(Box::new(board)));
        let registry = registry(Some(reader));
        let now = rig.conductor.time();
        rig.settle(now);
        let status: FrameStatus = result_at_once(&registry, FrameStatusCommand::NAME, "{}");
        let said = &status.conductor;
        assert_eq!(said.wait_samples, WAKES_MEASURED);
        assert_eq!(said.wait_method, "park");
        // The precision the waiter says, drawn from its window, is the one the board says.
        let window = rig.conductor.wait_precision();
        assert_eq!(window.samples, said.wait_samples);
        assert_eq!(window.p99_ns, said.wait_p99_ns);
        assert_eq!(window.p999_ns, said.wait_p999_ns);
        assert_eq!(window.method, WaitMethod::Park);
        // Rounded up to the top of the class of the lateness, less than a quarter above it.
        for centile in [said.wait_p99_ns, said.wait_p999_ns] {
            assert!(
                (OUTSIDE_LATE_NS..OUTSIDE_LATE_NS * 5 / 4).contains(&centile),
                "{centile}"
            );
        }
    });
}

#[test]
fn status_board_allocates_nothing_once_warm() {
    within(|| {
        let mut scene = Scene::new();
        let registry = registry(Some(scene.reader.clone()));
        let cycles = |registry: &Registry| {
            result_at_once::<FrameStatus>(registry, FrameStatusCommand::NAME, "{}")
                .conductor
                .cycle
                .tally
                .cycles
        };
        // Warm: every track and the conductor have their ring.
        let mut now = scene.play(STEPS);
        let cycles_before = cycles(&registry);
        let allocations = allocations_of!(|| {
            for _ in 0..1_000 {
                scene.rig.settle(now);
                now = now.saturating_add(NanoDuration(STEP_120));
            }
        });
        assert_eq!(
            allocations, 0,
            "the cycles that write the board allocate nothing"
        );
        // The board was written in the window measured.
        assert!(cycles(&registry) > cycles_before + 1_000);
    });
}

/// A facade that hands one birth to the next lot of service of `track`, which is not the main
/// track: no node of that lot makes a track, so the birth comes back refused.
struct MisplacedBirth {
    track: TrackId,
    birth: Option<TrackBirth>,
}

impl MisplacedBirth {
    /// A birth for `track` with no graph: it is refused before any graph is needed.
    fn to(track: TrackId) -> Self {
        let types = match TypeRegistry::new().freeze() {
            Ok(types) => types,
            Err(error) => panic!("no type freezes: {error}"),
        };
        let graphs = CompiledTrackGraphs {
            step: None,
            service: None,
            authority: None,
            types: None,
        };
        let born = spec("l6.misplaced", Rate::whole(120), StepMode::Fixed, true);
        Self {
            track,
            birth: Some(TrackBirth::new(
                WorldId::reserve(),
                types,
                test_rules(),
                born,
                graphs,
            )),
        }
    }
}

impl ServiceSource for MisplacedBirth {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if track == self.track && self.birth.is_some() {
            ServiceDemand::GRAPHS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if track == self.track {
            bundle.births.extend(self.birth.take());
        }
        bundle
    }

    fn give_back(&mut self, _: ServiceBundle) {}
}

/// The counts of the conductor that a cycle seldom changes, as `frame.status` says them: an
/// image asked by the system is counted once its cycle found it, a birth handed to a track that
/// makes none is counted refused, and every count equals the conductor's own. The births, the
/// graphs of steps refused and the reloads of the clocks, put in place or refused, are compared
/// at rest only: none moves here.
#[test]
fn status_says_the_counts_of_the_conductor() {
    within(|| {
        let mut scene = Scene::new();
        let registry = registry(Some(scene.reader.clone()));
        let now = scene.play(STEPS);
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&scene.rig.scheduler, &images);
        let stage = scene
            .rig
            .add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, now));
        scene.rig.settle(now);
        let asked = scene.rig.conductor.status().events.system_image_requests;
        scene.rig.conductor.image_requests().request(stage);
        scene.rig.settle(now);
        let status = scene.rig.conductor.status();
        assert_eq!(
            status.events.system_image_requests,
            asked + 1,
            "the request found"
        );
        let main = scene.rig.conductor.main_track();
        let Some(track) = scene.grouped.into_iter().find(|&track| Some(track) != main) else {
            panic!("a track that is not the main one");
        };
        let mut facade = MisplacedBirth::to(track);
        scene.rig.ask_service(track);
        scene.rig.settle_with(&mut facade, now);
        assert!(facade.birth.is_none(), "the birth left with the lot");
        let status = scene.rig.conductor.status();
        assert_eq!(status.events.births_refused, 1, "the birth refused");
        let said: FrameStatus = result_at_once(&registry, FrameStatusCommand::NAME, "{}");
        let said = &said.conductor;
        assert_eq!(
            said.tallies.events.system_image_requests,
            status.events.system_image_requests
        );
        assert_eq!(said.tallies.events.births, status.events.births);
        assert_eq!(
            said.tallies.events.births_refused,
            status.events.births_refused
        );
        assert_eq!(
            said.tallies.events.step_graphs_refused,
            status.events.step_graphs_refused
        );
        assert_eq!(
            said.tallies.events.clock_reloads,
            status.events.clock_reloads
        );
        assert_eq!(
            said.tallies.events.clock_reloads_refused,
            status.events.clock_reloads_refused
        );
        let load = scene.rig.conductor.main_service_load().map(|load| {
            (
                load.counts.overran,
                load.counts.s2_ns,
                load.counts.budget_reads,
            )
        });
        assert_eq!(
            Some((
                said.tallies.main_service.overran,
                said.tallies.main_service.s2_ns,
                said.tallies.main_service.budget_reads
            )),
            load,
            "the counts of the main service, at home"
        );
    });
}

/// `frame.status`, read now, says of each track and each stage what the conductor holds:
/// what the cycles changed `after` is seen, and nothing that did not change is said stale.
fn says_what_the_conductor_holds(
    scene: &Scene,
    registry: &Registry,
    stages: &[OutputId],
    after: &str,
) {
    let status: FrameStatus = result_at_once(registry, FrameStatusCommand::NAME, "{}");
    let conductor = &scene.rig.conductor;
    let live: Vec<(TrackId, &SimTrack)> = conductor.tracks().iter().collect();
    assert_eq!(status.tracks.len(), live.len(), "{after}: every track said");
    for (entry, (id, track)) in status.tracks.iter().zip(&live) {
        let raw = id.to_raw();
        assert_eq!(
            entry.track,
            u32::from(raw),
            "{after}: the order of the tracks"
        );
        let state = match track.state {
            TrackState::Awake => "awake",
            TrackState::Asleep { .. } => "asleep",
            TrackState::Paused { .. } => "paused",
        };
        assert_eq!(entry.state, state, "{after}: the state of {raw}");
        assert_eq!(
            entry.progress.next_tick,
            track.clock.next_tick().0,
            "{after}: the next step of {raw}"
        );
        assert_eq!(
            entry.counts.steps_played,
            conductor.track_steps(*id).unwrap_or(0),
            "{after}: the steps of {raw}"
        );
        assert_eq!(
            entry.counts.steps_slept,
            track.steps_slept(),
            "{after}: the steps slept by {raw}"
        );
        assert_eq!(
            entry.counts.in_flight,
            conductor.in_flight_of(*id),
            "{after}: the lot of {raw}"
        );
        let (lots, _) = conductor.track_lots(*id).unwrap_or_default();
        assert_eq!(
            Some(entry.counts.step_lots),
            lots.get(LotKind::Step.rank()).copied(),
            "{after}: the lots of {raw}"
        );
        assert_eq!(
            entry.group,
            track.group().map(|group| u32::from(group.to_raw())),
            "{after}: the group of {raw}"
        );
    }
    assert_eq!(
        status.outputs.len(),
        stages.len(),
        "{after}: every stage said"
    );
    for (entry, &output) in status.outputs.iter().zip(stages) {
        assert_eq!(
            entry.output,
            u32::from(output.to_raw()),
            "{after}: the order"
        );
        let (images, refused) = conductor.output_images(output).unwrap_or_default();
        assert_eq!(
            entry.images.images, images,
            "{after}: the images of {output:?}"
        );
        assert_eq!(entry.images.images_refused, refused, "{after}: {output:?}");
        let load = conductor.frame_load(output).unwrap_or_default();
        assert_eq!(
            entry.images.load.cpu_ns, load.cpu_ns,
            "{after}: the load of {output:?}"
        );
        assert_eq!(
            entry.images.steps_skipped,
            conductor.steps_skipped(output).unwrap_or_default(),
            "{after}: the steps {output:?} skipped"
        );
    }
}

/// Every change of a track, of a stage and of the conductor is seen by `frame.status`; the
/// conductor's own loop at rest runs alone, so that no record of another test in the journal
/// wakes it.
#[test]
fn status_board_sees_every_change() {
    within_alone(|| {
        let mut scene = Scene::new();
        let registry = registry(Some(scene.reader.clone()));
        let [first, second] = scene.grouped;
        let mut stages = Vec::new();
        let mut now = scene.play(STEPS);
        says_what_the_conductor_holds(&scene, &registry, &stages, "played");
        // A lot launched, still out: the track says so.
        scene.rig.cycle(now);
        assert!(scene.rig.conductor.in_flight() > 0, "a lot is out");
        says_what_the_conductor_holds(&scene, &registry, &stages, "launched");
        // Taken back: its step played, its next step.
        scene.rig.settle(now);
        now = now.saturating_add(NanoDuration(STEP_120));
        says_what_the_conductor_holds(&scene, &registry, &stages, "taken back");
        // Its lots end asleep.
        scene.probe.sleep_after.store(true, Ordering::Release);
        scene.rig.settle(now);
        scene.probe.sleep_after.store(false, Ordering::Release);
        now = now.saturating_add(NanoDuration(STEP_120));
        let state = |scene: &Scene, track: TrackId| {
            let sim = scene.rig.sim(track);
            (sim.state, sim.steps_slept())
        };
        assert!(matches!(
            state(&scene, first),
            (TrackState::Asleep { .. }, 0)
        ));
        says_what_the_conductor_holds(&scene, &registry, &stages, "asleep");
        // Asleep until two steps ahead, set by hand: the conductor wakes it when they come.
        let track = scene.rig.sim_mut(first);
        let since = track.clock.next_tick();
        track.state = TrackState::Asleep {
            since,
            until: Some(TickIndex(since.0 + 2)),
        };
        for _ in 0..4 {
            scene.rig.settle(now);
            now = now.saturating_add(NanoDuration(STEP_120));
        }
        assert!(
            matches!(state(&scene, first), (TrackState::Awake, slept) if slept > 0),
            "woken past the steps it slept"
        );
        says_what_the_conductor_holds(&scene, &registry, &stages, "woken");
        // Paused by hand, as a command will.
        scene.rig.sim_mut(second).pause(now);
        scene.rig.settle(now);
        says_what_the_conductor_holds(&scene, &registry, &stages, "paused");
        // A stage added, held: it is said before its first image.
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&scene.rig.scheduler, &images);
        let stage = TestStage::new(graph, 60, now);
        let stalled = Arc::clone(&stage.stalled);
        // Lowered as the guard falls, at its place or as a failed test unwinds.
        let held = Lift::holding(&stalled);
        stages.push(scene.rig.add_stage(MAIN_OUTPUT, stage));
        scene.rig.settle(now);
        says_what_the_conductor_holds(&scene, &registry, &stages, "stage added");
        // Its first image out, then back a millisecond later: its count, then its load; then
        // its second image, one period later.
        drop(held);
        let start = now;
        scene.rig.cycle(start);
        says_what_the_conductor_holds(&scene, &registry, &stages, "image launched");
        scene.rig.settle(start.saturating_add(NanoDuration(MS)));
        assert_eq!(images.images_count(), 1, "the stage drew");
        says_what_the_conductor_holds(&scene, &registry, &stages, "image back");
        now = start.saturating_add(NanoDuration(2 * STEP_120));
        scene.rig.cycle(now);
        assert_eq!(
            stages
                .first()
                .and_then(|&stage| scene.rig.conductor.output_images(stage)),
            Some((2, 0)),
            "the second image left"
        );
        says_what_the_conductor_holds(&scene, &registry, &stages, "second image launched");
        scene.rig.settle(now);
        now = now.saturating_add(NanoDuration(STEP_120));
        // A track added, born paused: no lot of its own says it.
        let service = idle_service(&scene.rig.scheduler);
        let probe = Arc::clone(&scene.probe);
        scene
            .rig
            .add_track("l6.added", Rate::whole(120), true, &probe, service);
        scene.rig.settle(now);
        now = now.saturating_add(NanoDuration(STEP_120));
        says_what_the_conductor_holds(&scene, &registry, &stages, "added");
        let removed = scene.born_paused;
        let mut remover = Remover {
            main: scene.grouped[0],
            removal: Some(TrackRemoval::new(removed)),
            removed: Vec::new(),
        };
        scene.rig.settle_with(&mut remover, now);
        assert_eq!(remover.removed, [removed], "the track is removed");
        says_what_the_conductor_holds(&scene, &registry, &stages, "removed");
        let gone = call(
            &registry,
            FrameTrackDescribeCommand::NAME,
            "{\"track\":\"l6.paused\"}",
        );
        assert_eq!(gone.error_code(), Some(track_codes::UNKNOWN_TRACK));
        // Its loop let go: nothing of it wakes the thread the loop at rest parks.
        drop(scene);
        says_the_counts_of_the_rest();
    });
}

/// `frame.status`, read now: the sleeps skipped and the lots out, as the last cycle wrote them.
fn skipped_and_out(registry: &Registry) -> (u64, u64) {
    let status: FrameStatus = result_at_once(registry, FrameStatusCommand::NAME, "{}");
    (
        status.conductor.cycle.tally.sleeps_skipped,
        status.conductor.cycle.in_flight,
    )
}

/// The two counts of the conductor's own loop at rest, each moved by its path once, as
/// `frame.status` says them: a request of an image that wakes the conductor at rest, and a
/// sleep skipped because the system asked for an image between the cycle's reading of the
/// requests and the rest. Every image is held until the loop waits for it, so that no image
/// comes back before a sleep: the one sleep skipped is the relay's. Exact as long as nothing but
/// the test and its images wakes the loop (the program's other tests are kept away).
fn says_the_counts_of_the_rest() {
    let (mut rig, waits) = seen_rig("l6.resting");
    let (board, reader) = StatusBoard::new();
    rig.conductor.set_status_board(Some(Box::new(board)));
    let registry = Arc::new(registry(Some(reader)));
    let images = Arc::new(ImageProbe::default());
    let armed = Arc::new(AtomicBool::new(false));
    // Asked by the system, it draws; armed, it asks for an image of every stage, its own.
    let relay = Relay::new(rig.conductor.image_requests(), None, Arc::clone(&armed));
    if let Err(error) = rig.conductor.add_output_stage(
        &rig.scheduler,
        name_key("relay"),
        Box::new(relay),
        image_graph(&rig.scheduler, &images),
    ) {
        panic!("the relay was not added: {error}");
    }
    let requests = rig.conductor.image_requests();
    let step = Arc::new(AtomicU8::new(0));
    let said = Arc::clone(&step);
    let watched = Arc::clone(&registry);
    // The sleeps skipped before the request, as the board said them at rest.
    let skipped_before = Arc::new(AtomicU64::new(u64::MAX));
    let before = Arc::clone(&skipped_before);
    // The images held and the waits held at the gate in the steps, let go as the steps fall,
    // done or not.
    let let_go = {
        let (drawings, gates) = (Arc::clone(&images), Arc::clone(&waits));
        LetGo::new(move || {
            drawings.hold.store(false, Ordering::Release);
            gates.gate.store(false, Ordering::SeqCst);
        })
    };
    rig.run_until(TEST_WAIT_LIMIT, move || {
        let _let_go = &let_go;
        match said.load(Ordering::Acquire) {
            // At rest, and held there until the request is raised, whatever else wakes the
            // loop: the gate closed before the rest is read, so that a loop seen resting has
            // not left the rest when the request comes, and the request wakes it. The image it
            // asks held before the request, under the guard of the steps.
            0 => {
                waits.gate.store(true, Ordering::SeqCst);
                if waits.resting.load(Ordering::SeqCst) {
                    images.hold.store(true, Ordering::Release);
                    before.store(skipped_and_out(&watched).0, Ordering::Release);
                    requests.request_all();
                    said.store(1, Ordering::Release);
                }
                waits.gate.store(false, Ordering::SeqCst);
            }
            // The image it asked drawn and held, the loop waiting for it: the relay armed, the
            // gate closed so that the loop holds once the image wakes it, the image let go.
            1 if images.images_count() >= 1 && waits.resting.load(Ordering::SeqCst) => {
                armed.store(true, Ordering::Release);
                waits.gate.store(true, Ordering::SeqCst);
                images.hold.store(false, Ordering::Release);
                said.store(2, Ordering::Release);
            }
            // The image ended and the loop held at the end of its wait: the next image held
            // too, then the loop let go. Its cycle takes the image back and the relay asks for
            // an image: the sleep after that cycle is skipped, and the next cycle draws it.
            2 if images.done.load(Ordering::Acquire) >= 1 && waits.held.load(Ordering::Acquire) => {
                images.hold.store(true, Ordering::Release);
                waits.gate.store(false, Ordering::SeqCst);
                said.store(3, Ordering::Release);
            }
            // The image the relay asked drawn and held, the loop waiting for it: let go.
            3 if images.images_count() >= 2 && waits.resting.load(Ordering::SeqCst) => {
                images.hold.store(false, Ordering::Release);
                said.store(4, Ordering::Release);
            }
            // That image taken back by a cycle of the loop: nothing out when it stops.
            4 if images.done.load(Ordering::Acquire) >= 2 && skipped_and_out(&watched).1 == 0 => {
                said.store(5, Ordering::Release);
            }
            _ => {}
        }
        said.load(Ordering::Acquire) == 5
    });
    assert_eq!(
        step.load(Ordering::Acquire),
        5,
        "the test stopped before its end: a request never served"
    );
    // A cycle by hand, once the loop ended, writes the board after its last sleep.
    let now = rig.conductor.time();
    rig.settle(now);
    let status = rig.conductor.status();
    assert_eq!(
        status.events.system_image_wakes, 1,
        "the request at rest woke it"
    );
    let before = skipped_before.load(Ordering::Acquire);
    assert_eq!(
        status.tally.sleeps_skipped,
        before + 1,
        "the relay's request skipped one sleep: {status:?}"
    );
    let said: FrameStatus = result_at_once(&registry, FrameStatusCommand::NAME, "{}");
    assert_eq!(
        said.conductor.tallies.events.system_image_wakes,
        status.events.system_image_wakes
    );
    assert_eq!(
        said.conductor.cycle.tally.sleeps_skipped,
        status.tally.sleeps_skipped
    );
}

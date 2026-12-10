//! The tests of the surfaces of the windows (`docs/design/presentation.md` §12, lot
//! `presentation-L1`): the reference loop of the windows on a thread of its own, which stands for
//! the main thread; a device of the reference backend, its watcher started; the line of the main
//! thread registered with the loop; a thread of presentation started by hand on the case of a
//! window. Every wait is bounded.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread::{self, JoinHandle, ThreadId};

use t3dd_base::test_support::until_within;
use t3dd_base::{FrameIndex, MonotonicClock, NanoDuration};
use t3dd_gpu::{BackendOptions, DeviceOptions, GpuDevice, GpuSystem, ImageAccess};
use t3dd_module::EngineEnd;
use t3dd_platform::conformance::{
    NativeLog, NativeOp, ReferenceBackend, ask_leave, one_display, test_client,
};
use t3dd_platform::{
    PumpOutlets, PumpProducers, WindowClient, WindowId, WindowMode, WindowPump, WindowSettings,
    WindowSpec,
};
use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig};
use t3dd_topology::test_support::one_level_machine;

use crate::handoff::{Handoff, PresentLine, WindowEntry};
use crate::loan::LoanState;
use crate::stage::{ImageSubmitted, OutputShared, OutputState};
use crate::thread::{PresentThreadParts, ThreadEnd, run};

/// Fixed (test): the longest any step of a test waits for.
const PATIENCE: Duration = Duration::from_secs(10);
/// Fixed (test): the pause between two looks.
const LOOK: Duration = Duration::from_millis(1);
/// Fixed (test): the size of the windows of the tests, in pixels.
const SIZE: [u32; 2] = [64, 48];
/// Fixed (test): the period of the display of the tests: 60 Hz.
const PERIOD: NanoDuration = NanoDuration(16_666_667);
/// Fixed (test): the turns two threads of presentation overlap on one window.
const TURNS_OVERLAPPED: u32 = 50;
/// Fixed (test): the cores of the machine the scheduler runs on.
const CORES: u16 = 4;

/// An end of the engine that does nothing: the tests ask the loop to leave themselves.
struct NoEnd;

impl EngineEnd for NoEnd {
    fn ask_stop(&self) {}
    fn stop_and_wait(&self) {}
}

/// The reference loop on a thread of its own, the line registered, a device of the reference.
struct Rig {
    client: WindowClient,
    handoff: Arc<Handoff>,
    log: NativeLog,
    main: Option<JoinHandle<()>>,
    main_id: ThreadId,
    access: ImageAccess,
    // Dropped after the threads that present: their gate leaves first.
    _device: Arc<GpuDevice>,
    _scheduler: Scheduler,
}

impl Rig {
    fn new() -> Self {
        let config = SchedulerConfig::for_tests(1, 1);
        let scheduler =
            Scheduler::start_with(&config, &one_level_machine(CORES), Box::new(NativeThreads))
                .unwrap_or_else(|error| panic!("a scheduler: {error}"));
        let backend = (t3dd_gpu::reference::REFERENCE_REALIZATION.make)(&BackendOptions::default())
            .unwrap_or_else(|error| panic!("the reference: {error}"));
        let mut system =
            GpuSystem::new(backend, None).unwrap_or_else(|error| panic!("a system: {error}"));
        let adapter = system
            .adapters()
            .first()
            .map(|adapter| adapter.id)
            .unwrap_or_else(|| panic!("an adapter"));
        let device = Arc::new(
            system
                .open(adapter, &DeviceOptions::default())
                .unwrap_or_else(|error| panic!("a device: {error}")),
        );
        device
            .start_watch_on(&scheduler)
            .unwrap_or_else(|error| panic!("the watcher: {error}"));
        let access = device
            .image_access()
            .unwrap_or_else(|error| panic!("the gate: {error}"));
        let sized = |count: usize| NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN);
        let client = test_client(sized(4), sized(16), sized(2), sized(64));
        let log = NativeLog::default();
        let (ready, started) = channel();
        let loop_client = client.clone();
        let loop_log = log.clone();
        let main = thread::spawn(move || {
            let (backend, _events, _passages) =
                ReferenceBackend::new(loop_log, vec![one_display()]);
            let settings = WindowSettings {
                pump_class: t3dd_tasks::DedicatedClass::Critical,
                max: sized(4),
                request_capacity: sized(16),
                display_max: sized(2),
                title_max_bytes: sized(64),
                read_retries: 4,
                close_policy: t3dd_platform::settings::ClosePolicy::Notify,
                initial_size_permille: 500,
                pixels_per_line: 16.0,
                notice_capacity: 16,
                surface_release_warn_ms: 250,
                display_poll_ms: 2_000,
            };
            let pump = WindowPump::new(
                None,
                Box::new(backend),
                PumpProducers::none(),
                &loop_client,
                PumpOutlets::default(),
                &settings,
                MonotonicClock::start(),
            )
            .unwrap_or_else(|error| panic!("the loop: {error}"));
            let _ = ready.send(thread::current().id());
            let _ = pump.run(&NoEnd);
        });
        let main_id = started
            .recv_timeout(PATIENCE)
            .unwrap_or_else(|error| panic!("the loop starts: {error}"));
        let name =
            t3dd_collections::intern("present.test").unwrap_or_else(|error| panic!("{error}"));
        let handoff = Arc::new(Handoff::new(name));
        client
            .register_line(Box::new(PresentLine::new(Arc::clone(&handoff))))
            .unwrap_or_else(|error| panic!("the line: {error}"));
        Self {
            client,
            handoff,
            log,
            main: Some(main),
            main_id,
            access,
            _device: device,
            _scheduler: scheduler,
        }
    }

    /// A window, open.
    fn window(&self) -> WindowId {
        let id = self
            .client
            .request_create(&WindowSpec {
                title: "present".into(),
                size_px: Some(SIZE),
                mode: WindowMode::Windowed,
                decorations: true,
                ime: false,
            })
            .unwrap_or_else(|error| panic!("a window: {error}"));
        assert!(
            until_within(PATIENCE, LOOK, &mut || self
                .client
                .window(id)
                .is_ok_and(|view| view.created)),
            "the window opens"
        );
        id
    }

    /// The entry of `window`, presenting on the device of the rig.
    fn entry(&self, window: WindowId) -> Arc<WindowEntry> {
        let entry = self.handoff.entry(window);
        entry.present_with(Some(self.access.clone()), None);
        entry
    }

    /// A thread of presentation on `entry`, stopped by `stop`.
    fn present(
        &self,
        entry: &Arc<WindowEntry>,
        stop: &Arc<AtomicBool>,
    ) -> (Arc<OutputShared>, JoinHandle<ThreadEnd>) {
        let shared = Arc::new(OutputShared::new(entry.loan.window()));
        let parts = self.parts(entry, &shared);
        let stop = Arc::clone(stop);
        let handle = thread::spawn(move || run(&parts, &|| stop.load(Ordering::Acquire)));
        // The case starts the way back to the loop: wake it once the case is taken.
        self.client.wake_loop();
        (shared, handle)
    }

    /// Waits until `shared` presents.
    fn running(&self, shared: &OutputShared) {
        assert!(
            until_within(PATIENCE, LOOK, &mut || {
                self.client.wake_loop();
                shared.state() == OutputState::Running
            }),
            "the output presents, its state {:?}",
            shared.state()
        );
    }

    /// What a thread of presentation on `entry` and `shared` is given.
    fn parts(&self, entry: &Arc<WindowEntry>, shared: &Arc<OutputShared>) -> PresentThreadParts {
        PresentThreadParts {
            shared: Arc::clone(shared),
            loan: Arc::clone(&entry.loan),
            access: self.access.clone(),
            entry: Arc::clone(entry),
            handoff: Arc::clone(&self.handoff),
            client: self.client.clone(),
            period: PERIOD,
            acquire_periods: 2,
            account: t3dd_alloc::declare_account("present.test")
                .unwrap_or_else(|error| panic!("{error}")),
            name: t3dd_collections::intern("present.test")
                .unwrap_or_else(|error| panic!("{error}")),
            desc: Some(self.handoff.surface_desc(SIZE)),
        }
    }

    /// The holders of the window `window` the loop wrote last.
    fn holders(&self, window: WindowId) -> u32 {
        self.client.window(window).map_or(0, |view| view.holders)
    }

    /// Asks the loop to leave and waits for it.
    fn leave(&mut self) {
        ask_leave(&self.client);
        if let Some(main) = self.main.take() {
            main.join().unwrap_or_else(|_| panic!("the loop ends"));
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // A test that failed leaves the loop behind rather than wait on what failed: the closing
        // of a window waits without a cut for its surface (§3.7).
        if !thread::panicking() {
            self.leave();
        }
    }
}

/// Stops `handle` by `stop`, and its end.
fn stopped(stop: &AtomicBool, shared: &OutputShared, handle: JoinHandle<ThreadEnd>) -> ThreadEnd {
    stop.store(true, Ordering::Release);
    shared.wake();
    handle.join().unwrap_or_else(|_| panic!("the thread ends"))
}

/// The engine stops with a surface presenting: its surface goes first, on the main thread, then
/// the window, whose only holder is then the main thread. Fault seen failing: `close` of the loop
/// without `release` (the window destroyed while its surface still holds it: two holders at its
/// destruction).
#[test]
fn shutdown_releases_surfaces_before_windows() {
    let mut rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, handle) = rig.present(&entry, &stop);
    rig.running(&shared);
    assert_eq!(
        rig.holders(window),
        2,
        "the main thread and the surface hold it"
    );
    rig.leave();
    let ended = until_within(PATIENCE, LOOK, &mut || handle.is_finished());
    // Stopped whatever happened, so that a failure never leaves a thread behind.
    let end = stopped(&stop, &shared, handle);
    assert!(ended, "the closing of the window ended its thread");
    assert_eq!(end, ThreadEnd::Asked);
    let held: Vec<u32> = rig
        .log
        .ops()
        .iter()
        .filter_map(|(op, _)| match op {
            NativeOp::HeldAtDestruction(_, holders) => Some(*holders),
            _ => None,
        })
        .collect();
    assert_eq!(
        held,
        [1],
        "the window destroyed once, its surface gone before"
    );
    assert_eq!(entry.loan.state(), LoanState::None);
}

/// A surface ends on the main thread, whatever ends it: its thread stopped, the window kept.
/// Fault seen failing: the thread of presentation that drops its surface itself instead of
/// giving it to the case (`give_up` given `None`: the surface ends on that thread).
#[test]
fn apple_surface_destroyed_on_main_thread() {
    let rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, handle) = rig.present(&entry, &stop);
    rig.running(&shared);
    let _ = stopped(&stop, &shared, handle);
    assert!(
        until_within(PATIENCE, LOOK, &mut || {
            rig.client.wake_loop();
            entry.loan.state() == LoanState::None
        }),
        "the surface goes"
    );
    assert_eq!(
        entry.loan.ended_on(),
        [rig.main_id],
        "ended on the main thread"
    );
}

/// `present` stopped keeps its windows: the surface goes, the window stays open, held by the main
/// thread alone. Fault seen failing: the stop that closes the window (`release` asked by the stop
/// of the thread).
#[test]
fn present_stop_keeps_windows() {
    let rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, handle) = rig.present(&entry, &stop);
    rig.running(&shared);
    let _ = stopped(&stop, &shared, handle);
    assert!(
        until_within(PATIENCE, LOOK, &mut || {
            rig.client.wake_loop();
            rig.holders(window) == 1
        }),
        "the surface let the window go"
    );
    let view = rig
        .client
        .window(window)
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(view.created, "the window stays open");
}

/// A thread of presentation that panics hands its surface to the main thread, by its guard; the
/// output says it failed. Fault seen failing: the guard without `give_up` (the surface ends on the
/// thread that panicked).
#[test]
fn failed_present_thread_hands_its_surface_to_the_main_thread() {
    let rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, handle) = rig.present(&entry, &stop);
    rig.running(&shared);
    // A panic in the thread: its notice of an image with no output to present it into.
    shared.panic_at_next_notice();
    shared.push_notice_for_tests(ImageSubmitted {
        image: FrameIndex(1),
        shown: true,
    });
    shared.wake();
    assert!(handle.join().is_err(), "the thread ended on its panic");
    assert!(
        until_within(PATIENCE, LOOK, &mut || {
            rig.client.wake_loop();
            entry.loan.state() == LoanState::None
        }),
        "the surface goes"
    );
    assert_eq!(entry.loan.ended_on(), [rig.main_id]);
}

/// A new thread on a window whose older surface is not destroyed yet waits for it: never two
/// surfaces on one window, and the new one is made after. Fault seen failing: `ask_create` without
/// the exchange from `none` (the new surface made while the old one is in the case).
#[test]
fn restart_never_makes_two_surfaces_on_one_window() {
    let rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    // The first presents; each next one starts while the one before gives its surface up, so
    // the two threads overlap on the case of the window.
    let mut stop = Arc::new(AtomicBool::new(false));
    let (mut shared, mut handle) = rig.present(&entry, &stop);
    rig.running(&shared);
    for _ in 0..2 {
        // The next thread starts while the one before still presents: it must wait for the case.
        let next_stop = Arc::new(AtomicBool::new(false));
        let (next_shared, next_handle) = rig.present(&entry, &next_stop);
        for _ in 0..TURNS_OVERLAPPED {
            rig.client.wake_loop();
            thread::sleep(LOOK);
            assert!(rig.holders(window) <= 2, "never two surfaces");
        }
        stop.store(true, Ordering::Release);
        shared.wake();
        let _ = handle.join();
        rig.running(&next_shared);
        assert!(rig.holders(window) <= 2, "never two surfaces");
        (stop, shared, handle) = (next_stop, next_shared, next_handle);
    }
    let _ = stopped(&stop, &shared, handle);
    assert!(
        until_within(PATIENCE, LOOK, &mut || {
            rig.client.wake_loop();
            entry.loan.state() == LoanState::None
        }),
        "the last surface goes"
    );
    assert_eq!(
        entry.made.load(Ordering::Relaxed),
        3,
        "one surface per thread"
    );
    assert_eq!(entry.loan.ended_on().len(), 3, "each ended");
}

/// A resize lends the surface to the main thread, which sets its layer, and takes it back: the
/// image submitted meanwhile waits in its ring and is presented at the return, counted late,
/// never lost. Fault seen failing: the notices drained while the surface is lent (the image lost
/// for want of a surface).
#[test]
fn apple_surface_loan_round_trip() {
    let rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, handle) = rig.present(&entry, &stop);
    rig.running(&shared);
    let resized = [SIZE[0] * 2, SIZE[1] * 2];
    if let Some(ring) = entry.notices.get() {
        ring.push(t3dd_platform::WindowNotice::Resized {
            id: window,
            size_px: resized,
            scale: 1.0,
        });
    }
    shared.push_notice_for_tests(ImageSubmitted {
        image: FrameIndex(1),
        shown: true,
    });
    shared.wake();
    assert!(
        until_within(PATIENCE, LOOK, &mut || {
            rig.client.wake_loop();
            shared.output().is_some_and(|(_, size)| size == resized)
                && shared.in_flight.waiting() == 0
        }),
        "the surface came back at its new size and the image went"
    );
    let _ = stopped(&stop, &shared, handle);
}

/// The image submitted while the surface is lent is kept: presented at the return, counted late.
/// Fault seen failing: the notices drained while the surface is lent.
#[test]
fn surface_loan_keeps_the_rendered_image() {
    let rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, handle) = rig.present(&entry, &stop);
    rig.running(&shared);
    shared.push_notice_for_tests(ImageSubmitted {
        image: FrameIndex(1),
        shown: true,
    });
    if let Some(ring) = entry.notices.get() {
        ring.push(t3dd_platform::WindowNotice::Resized {
            id: window,
            size_px: [SIZE[0] + 1, SIZE[1] + 1],
            scale: 1.0,
        });
    }
    shared.wake();
    assert!(
        until_within(PATIENCE, LOOK, &mut || {
            rig.client.wake_loop();
            shared.in_flight.waiting() == 0
        }),
        "the image went"
    );
    let counters = &shared.counters;
    let presented = crate::counters::OutputCounters::read(&counters.presented);
    let lost: u64 = crate::counters::LostReason::ALL
        .iter()
        .map(|reason| counters.lost(*reason))
        .sum();
    assert_eq!((presented, lost), (1, 0), "the image presented, never lost");
    assert_eq!(
        crate::counters::OutputCounters::read(&counters.loan_delayed),
        1,
        "presented at the return of the surface, late"
    );
    let _ = stopped(&stop, &shared, handle);
}

/// A thread of presentation asked to stop without a wake ends within the bound of its wait.
/// Fault seen failing: a park without a bound (the thread never ends).
#[test]
fn every_present_wait_is_bounded() {
    let rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, handle) = rig.present(&entry, &stop);
    rig.running(&shared);
    stop.store(true, Ordering::Release);
    assert!(
        until_within(PATIENCE, LOOK, &mut || handle.is_finished()),
        "ended within its bound, unwoken"
    );
    let _ = handle.join();
}

/// The work of a thread of presentation on an image allocates nothing once its output is made:
/// an image acquired, presented by a copy, counted. Played on the thread of the test with the
/// surface the loan made, the surface taken from its thread. Fault seen failing: a list made per
/// image in `present_one`.
#[test]
fn present_loop_allocates_nothing() {
    let rig = Rig::new();
    let window = rig.window();
    let entry = rig.entry(window);
    let shared = Arc::new(OutputShared::new(window));
    let parts = rig.parts(&entry, &shared);
    // A surface of the reference made on the thread of the test, as the main thread makes one.
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    let mut surface = device
        .create_surface(
            t3dd_gpu::SurfaceTarget::Offscreen,
            &t3dd_gpu::SurfaceDesc {
                name: parts.name,
                extent: SIZE,
                format: crate::thread::SDR_FORMAT,
                color_space: t3dd_gpu::SurfaceColorSpace::Srgb,
                extended_range: false,
                opaque: true,
                wants: t3dd_gpu::FinalPath::Copy,
                images: None,
                present_mode: None,
            },
        )
        .unwrap_or_else(|error| panic!("a surface: {error}"));
    let mut output = None;
    crate::thread::make_output_for_tests(&parts, &device, SIZE, &mut output);
    drop(device);
    let notice = |image| ImageSubmitted {
        image: FrameIndex(image),
        shown: true,
    };
    // Warmed: the first images take what the reference keeps.
    for image in 0..4 {
        let _ = crate::thread::present_one(&parts, &mut surface, notice(image));
    }
    let ours = allocation_counter::measure(|| {
        for image in 4..12 {
            let _ = crate::thread::present_one(&parts, &mut surface, notice(image));
        }
    });
    // The same calls of the card alone: what the backend of reference allocates for itself (its
    // execution on the processor), which a shipped game never takes.
    let output = output.unwrap_or_else(|| panic!("an output"));
    let card = allocation_counter::measure(|| {
        for image in 12..20 {
            let Some(device) = rig.access.enter() else {
                return;
            };
            if let Ok(Some(acquired)) = surface.acquire(&device, PERIOD) {
                let _ = surface.present(
                    &device,
                    FrameIndex(image),
                    output,
                    acquired,
                    t3dd_gpu::FinalStep::Copy {
                        last_write: crate::thread::COPY_WRITE,
                    },
                    None,
                );
            }
        }
    });
    assert_eq!(
        ours.count_total, card.count_total,
        "the work on an image allocates nothing past what the card does"
    );
    assert!(
        crate::counters::OutputCounters::read(&shared.counters.presented) >= 8,
        "the images were presented"
    );
    drop(surface);
}

//! The tests of the surfaces of the windows (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/031-presentation-plan-de-tests-et-de-mesures.md` §12, lot
//! `presentation-L1`): the reference loop of the windows on a thread of its own, which stands for
//! the main thread; a device of the reference backend, its watcher started; the line of the main
//! thread registered with the loop; a thread of presentation started by hand on the case of a
//! window. Every wait is bounded.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle, ThreadId};

use t3dd_alloc::MemoryAccount;
use t3dd_base::test_support::{
    TEST_INNER_WAIT_LIMIT, TEST_PAUSE, TEST_WAIT_LIMIT, allocations_of, until_within,
};
use t3dd_base::{FrameIndex, MonotonicClock, NanoDuration, Rate};
use t3dd_collections::NameId;
use t3dd_gpu::conformance::open_reference;
use t3dd_gpu::test_support::watched_device;
use t3dd_gpu::{GpuDevice, ImageAccess};
use t3dd_module::EngineEnd;
use t3dd_platform::conformance::{
    NativeLog, NativeOp, OwnedEvent, ReferenceBackend, ask_leave, one_display, test_client,
};
use t3dd_platform::{
    DisplayInfo, PumpOutlets, PumpProducers, WindowClient, WindowId, WindowMode, WindowPump,
    WindowSettings, WindowSpec,
};
use t3dd_render_graph::test_support::{CURRENT, image_by_hand};
use t3dd_render_graph::{OutputHooks, OutputImage};
use t3dd_tasks::{NativeThreads, NodeSpec, Scheduler, SchedulerConfig};
use t3dd_topology::test_support::one_level_machine;

use crate::handoff::{Handoff, PresentLine, WindowEntry};
use crate::loan::LoanState;
use crate::settings::{InFlightChoice, PresentBaseSettings};
use crate::stage::{
    DrawnOutput, ImageSubmitted, OutputShared, OutputState, PresentStage, ReadFault,
};
use crate::thread::{LostImages, PresentThreadParts, ThreadEnd, run};

/// Fixed (test): the size of the windows of the tests, in pixels.
pub(crate) const SIZE: [u32; crate::PAIR] = [64, 48];
/// Fixed (test): the size the system gives a window of the tests at a resize: twice `SIZE`.
const RESIZED: [u32; crate::PAIR] = [SIZE[0] * 2, SIZE[1] * 2];
/// Fixed (test): the cadence of the display of the tests.
pub(crate) const HZ: u32 = 60;
/// Fixed (test): the most textures a test makes to fill the table of a device: past the table of
/// the default settings.
const TEXTURES_AT_MOST: u32 = 1 << 20;
/// Fixed (test): the images presented before the allocations are measured.
const WARMED: u64 = 4;
/// Fixed (test): the images whose work is measured run up to this one; the card alone is
/// measured from it.
const MEASURED_FROM: u64 = 12;
/// Fixed (test): the end of the images of the card alone.
const MEASURED_TO: u64 = 20;
/// Fixed (test): the longest sleep of a thread of presentation in the tests that see whether it is
/// woken: above the bound of every wait of those tests (`ASLEEP_WAIT`), so that a wait gives up
/// before the thread turns by itself, and only a wake makes it turn. The highest that
/// `present.rest_wake_ms` admits.
const LONG_REST_MS: u32 = 60_000;

/// Fixed (test): the bound of every wait of a test whose thread of presentation may sleep
/// `LONG_REST_MS` (`Rig::until`, `joined` — the end of the thread at `Presenting::stopped` —, the
/// gate closed): the bound of an inner wait, strictly below that sleep, so that the end of the
/// sleep never brings a fact only a wake should bring, and a lost wake fails the wait.
const ASLEEP_WAIT: Duration = TEST_INNER_WAIT_LIMIT;

// A thread asleep never turns by itself before a wait of its test gives up: `Rig::until`,
// `joined` and the wait of the gate closed all take `ASLEEP_WAIT`.
const _: () = assert!(LONG_REST_MS as u128 > ASLEEP_WAIT.as_millis());
/// Fixed (test): the time a thread at rest is watched.
const AT_REST: Duration = Duration::from_millis(300);
/// Fixed (test): the most turns a thread at rest takes in `AT_REST`: the turn it was in, and one.
const TURNS_AT_REST: u64 = 2;
/// Fixed (test): the looks a thread waiting for the case is watched.
const LOOKS_WAITING: u32 = 20;
/// Fixed (test): the periods of an acquisition set while an output runs.
const ACQUIRE_PERIODS: u32 = 7;

/// The period of the display of the tests, at `HZ`.
pub(crate) fn period() -> NanoDuration {
    period_at(HZ)
}

/// The period of a cadence of `hz` on no display: of `hz` itself.
pub(crate) fn period_at(hz: u32) -> NanoDuration {
    crate::source::period_of(None, Rate::whole(hz))
}

/// The account the tests make their memory under.
pub(crate) fn test_account() -> MemoryAccount {
    t3dd_alloc::declare_account("present.test").unwrap_or_else(|error| panic!("{error}"))
}

/// The name the tests give what they make.
pub(crate) fn test_name() -> NameId {
    t3dd_collections::intern("present.test").unwrap_or_else(|error| panic!("{error}"))
}

/// The window the tests open.
pub(crate) fn window_spec() -> WindowSpec {
    WindowSpec {
        title: "present".into(),
        size_px: Some(SIZE),
        mode: WindowMode::Windowed,
        decorations: true,
        header: t3dd_platform::WindowHeader::System,
        ime: false,
        placement: t3dd_platform::WindowPlacement::default(),
    }
}

/// An end of the engine that does nothing: the tests ask the loop to leave themselves.
pub(crate) struct NoEnd;

impl EngineEnd for NoEnd {
    fn ask_stop(&self) {}
    fn stop_and_wait(&self) {}
}

/// The reference loop of the windows on a thread of its own, standing for the main thread.
pub(crate) struct ReferenceLoop {
    pub(crate) main: JoinHandle<()>,
    pub(crate) main_id: ThreadId,
    pub(crate) client: WindowClient,
    /// What the system of the loop says, as its events.
    pub(crate) events: Sender<OwnedEvent>,
}

/// Starts the reference loop on `display`, writing what it does natively to `log`.
pub(crate) fn reference_loop(log: NativeLog, display: DisplayInfo) -> ReferenceLoop {
    let sized = |count: usize| NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN);
    let client = test_client(sized(4), sized(16), sized(2), sized(64));
    let loop_client = client.clone();
    let (ready, started) = channel();
    let main = thread::spawn(move || {
        let (backend, events, _passages) = ReferenceBackend::new(log, vec![display]);
        let _ = ready.send((thread::current().id(), events));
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
        let _ = pump.run(&NoEnd);
    });
    let (main_id, events) = started
        .recv_timeout(TEST_WAIT_LIMIT)
        .unwrap_or_else(|error| panic!("the loop starts: {error}"));
    ReferenceLoop {
        main,
        main_id,
        client,
        events,
    }
}

/// The reference loop on a thread of its own, the line registered, a device of the reference.
struct Rig {
    client: WindowClient,
    /// What the system of the reference loop says, as its events.
    events: Sender<OwnedEvent>,
    handoff: Arc<Handoff>,
    log: NativeLog,
    main: Option<JoinHandle<()>>,
    main_id: ThreadId,
    access: ImageAccess,
    // Dropped after the threads that present: their gate leaves first. Taken by a test that
    // makes the device unreachable: its watcher ends with it and closes its gate.
    device: Option<Arc<GpuDevice>>,
    _scheduler: Scheduler,
}

/// A thread of presentation, and what stops it.
struct Presenting {
    stop: Arc<AtomicBool>,
    shared: Arc<OutputShared>,
    handle: JoinHandle<ThreadEnd>,
}

impl Presenting {
    /// Stops the thread, waking it, and its end, within the patience of the tests.
    fn stopped(self) -> ThreadEnd {
        self.stop.store(true, Ordering::Release);
        self.shared.wake();
        joined(self.handle).unwrap_or_else(|| panic!("the thread ends"))
    }
}

/// The native window the reference loop made last.
pub(crate) fn last_native(log: &NativeLog) -> t3dd_platform::NativeWindowId {
    log.ops()
        .iter()
        .rev()
        .find_map(|(op, _)| match op {
            NativeOp::Created(id) => Some(*id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a native window made"))
}

/// A texture of `size` the tests make on a device, in the format an output prefers.
pub(crate) fn test_texture_desc(size: [u32; crate::PAIR]) -> t3dd_gpu::TextureDesc {
    test_texture_desc_in(size, crate::test_support::SDR_FORMAT)
}

/// A texture of `size` in `format` the tests make on a device, copied from and copied into.
pub(crate) fn test_texture_desc_in(
    size: [u32; crate::PAIR],
    format: t3dd_gpu::TextureFormat,
) -> t3dd_gpu::TextureDesc {
    t3dd_gpu::TextureDesc::one_level(
        size,
        format,
        t3dd_gpu::TextureUsage::COPY_SOURCE.with(t3dd_gpu::TextureUsage::COPY_DESTINATION),
        test_account(),
        test_name(),
    )
}

/// The texels of an image of `SIZE` in `format`, a pattern no clear writes.
pub(crate) fn pattern_in(format: t3dd_gpu::TextureFormat) -> Vec<u8> {
    /// Fixed (test): the bytes after which the pattern begins again: a prime, so that no row
    /// repeats the one above.
    const PATTERN_TURN: u64 = 251;
    let bytes = u64::from(SIZE[0]) * u64::from(SIZE[1]) * format.texel_bytes();
    (0..bytes)
        .map(|at| u8::try_from(at % PATTERN_TURN).unwrap_or(0))
        .collect()
}

/// The images of `counters` presented, and lost for any reason.
pub(crate) fn presented_and_lost(counters: &crate::counters::OutputCounters) -> (u64, u64) {
    let lost = crate::counters::LostReason::ALL
        .iter()
        .map(|reason| counters.lost(*reason))
        .sum();
    (
        crate::counters::OutputCounters::read(&counters.presented),
        lost,
    )
}

/// The end of the thread of `handle`, once it finished within `ASLEEP_WAIT`, below the sleep of
/// a thread of presentation asleep (`LONG_REST_MS`): a stop whose wake is lost fails here, and is
/// never caught by the end of that sleep; `None` when it did not finish (left behind, never waited
/// for without a bound) or panicked.
pub(crate) fn joined<T>(handle: JoinHandle<T>) -> Option<T> {
    if !until_within(ASLEEP_WAIT, TEST_PAUSE, &mut || handle.is_finished()) {
        return None;
    }
    handle.join().ok()
}

impl Rig {
    fn new() -> Self {
        Self::on(crate::handoff::SurfaceThread::OF_THE_TARGET)
    }

    /// The rig, its surfaces made, resized and destroyed on `surface_thread`.
    fn on(surface_thread: crate::handoff::SurfaceThread) -> Self {
        Self::on_device(surface_thread, &|| open_reference().map(Some))
            .unwrap_or_else(|| panic!("the reference backend has its adapter"))
    }

    /// The rig on the device `open` gives; `None` when it gives none (no adapter at the floor).
    fn on_device(
        surface_thread: crate::handoff::SurfaceThread,
        open: &dyn Fn() -> Result<Option<GpuDevice>, t3dd_gpu::GpuError>,
    ) -> Option<Self> {
        let (scheduler, device) = watched_device(
            &SchedulerConfig::for_tests(1, 1),
            &one_level_machine(t3dd_topology::test_support::TEST_CORES),
            open,
        )
        .unwrap_or_else(|error| panic!("the device of the rig: {error}"))?;
        let access = device
            .image_access()
            .unwrap_or_else(|error| panic!("the gate: {error}"));
        let log = NativeLog::default();
        let started = reference_loop(log.clone(), one_display());
        let handoff = Arc::new(Handoff::with_surface_thread(test_name(), surface_thread));
        started
            .client
            .register_line(Box::new(PresentLine::new(Arc::clone(&handoff))))
            .unwrap_or_else(|error| panic!("the line: {error}"));
        Some(Self {
            client: started.client,
            events: started.events,
            handoff,
            log,
            main: Some(started.main),
            main_id: started.main_id,
            access,
            device: Some(device),
            _scheduler: scheduler,
        })
    }

    /// Waits until `done`, waking the loop at each look, at most `ASLEEP_WAIT`: below the sleep of
    /// a thread asleep (`LONG_REST_MS`), so that a fact that only a wake brings is never brought by
    /// the end of that sleep.
    fn until(&self, mut done: impl FnMut() -> bool) -> bool {
        until_within(ASLEEP_WAIT, TEST_PAUSE, &mut || {
            self.client.wake_loop();
            done()
        })
    }

    /// A window, open.
    fn window(&self) -> WindowId {
        let id = self
            .client
            .request_create(&window_spec())
            .unwrap_or_else(|error| panic!("a window: {error}"));
        assert!(
            self.until(|| self.client.window(id).is_ok_and(|view| view.created)),
            "the window opens"
        );
        id
    }

    /// The entry of `window`, presenting on the device of the rig.
    fn entry(&self, window: WindowId) -> Arc<WindowEntry> {
        let entry = self.handoff.entry_for_tests(window, false);
        entry.present_with(Some(self.access.clone()), None);
        entry
    }

    /// A thread of presentation on `entry`.
    fn present(&self, entry: &Arc<WindowEntry>) -> Presenting {
        self.present_under(entry, &PresentBaseSettings::default())
    }

    /// A thread of presentation on `entry`, under `base`.
    fn present_under(&self, entry: &Arc<WindowEntry>, base: &PresentBaseSettings) -> Presenting {
        let presenting = self.present_unwoken(entry, base);
        // The case starts the way back to the loop: wake it once the case is taken.
        self.client.wake_loop();
        presenting
    }

    /// A thread of presentation on `entry`, under `base`, the loop left as it is: nothing but the
    /// thread wakes it.
    fn present_unwoken(&self, entry: &Arc<WindowEntry>, base: &PresentBaseSettings) -> Presenting {
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(OutputShared::new(entry.loan.window()));
        shared.apply(base);
        let parts = self.parts(entry, &shared);
        let asked = Arc::clone(&stop);
        let handle = thread::spawn(move || run(&parts, &|| asked.load(Ordering::Acquire), &|_| {}));
        Presenting {
            stop,
            shared,
            handle,
        }
    }

    /// A window open, its entry, and a thread of presentation on it, presenting.
    fn presenting(&self) -> (WindowId, Arc<WindowEntry>, Presenting) {
        let window = self.window();
        let entry = self.entry(window);
        let presenting = self.present(&entry);
        self.running(&presenting.shared);
        (window, entry, presenting)
    }

    /// As `presenting`, its sleep above the bound of the waits of the test (`LONG_REST_MS`): the
    /// thread turns only when woken.
    fn presenting_asleep(&self) -> (WindowId, Arc<WindowEntry>, Presenting) {
        let window = self.window();
        let entry = self.entry(window);
        let presenting = self.present_under(
            &entry,
            &PresentBaseSettings {
                rest_wake_ms: LONG_REST_MS,
                ..PresentBaseSettings::default()
            },
        );
        self.running(&presenting.shared);
        (window, entry, presenting)
    }

    /// Waits until `shared` presents.
    fn running(&self, shared: &OutputShared) {
        assert!(
            self.until(|| shared.state() == OutputState::Running),
            "the output presents, its state {:?}",
            shared.state()
        );
    }

    /// The thread on which the surface that `presenting` presents ends, by the rule of the rig.
    fn owner_of(&self, presenting: &Presenting) -> ThreadId {
        match self.handoff.surface_thread() {
            crate::handoff::SurfaceThread::Main => self.main_id,
            crate::handoff::SurfaceThread::Presenter => presenting.handle.thread().id(),
        }
    }

    /// Waits until the surface of `entry` is gone.
    fn surface_gone(&self, entry: &WindowEntry) -> bool {
        self.until(|| entry.loan.state() == LoanState::None)
    }

    /// A window open, its entry, and an output on it no thread presents.
    fn output(&self) -> (Arc<WindowEntry>, Arc<OutputShared>) {
        let window = self.window();
        (self.entry(window), Arc::new(OutputShared::new(window)))
    }

    /// As `output`, with what a thread of presentation on it is given.
    fn output_parts(&self) -> (Arc<WindowEntry>, Arc<OutputShared>, PresentThreadParts) {
        let (entry, shared) = self.output();
        let parts = self.parts(&entry, &shared);
        (entry, shared, parts)
    }

    /// The stage of the output `shared` on `entry`, at the period of the display of the tests, and
    /// the image of its graph: the contribution of the module, as it deposits it.
    fn stage(
        &self,
        entry: &Arc<WindowEntry>,
        shared: &Arc<OutputShared>,
    ) -> (Arc<OutputImage>, PresentStage) {
        let (image, outcome) = self.image_of(shared);
        (image, self.stage_of(entry, shared, outcome))
    }

    /// The image of the graph of the output `shared`, and how each of its images ends.
    fn image_of(
        &self,
        shared: &Arc<OutputShared>,
    ) -> (Arc<OutputImage>, t3dd_render_graph::OutputOutcome) {
        let device = self.device.as_ref().unwrap_or_else(|| panic!("the device"));
        let contribution = crate::graph::output_contribution(shared)
            .unwrap_or_else(|error| panic!("the contribution: {error}"));
        image_by_hand(device, contribution, &[CURRENT; 2], SIZE)
    }

    /// The stage of the output `shared` on `entry`, whose images end as `outcome` says, at the
    /// period of the display of the tests.
    fn stage_of(
        &self,
        entry: &Arc<WindowEntry>,
        shared: &Arc<OutputShared>,
        outcome: t3dd_render_graph::OutputOutcome,
    ) -> PresentStage {
        shared.set_period(period());
        PresentStage::new(
            Arc::clone(shared),
            Arc::clone(entry),
            self.access.clone(),
            outcome,
        )
    }

    /// A surface of the reference made offscreen on `device` at the size of the windows of the
    /// tests, as the main thread makes one.
    fn offscreen_surface(&self, device: &GpuDevice) -> t3dd_gpu::GpuSurface {
        device
            .create_surface(
                t3dd_gpu::SurfaceTarget::Offscreen,
                &self
                    .handoff
                    .surface_desc(SIZE, crate::thread::SDR_PREFERENCE[0]),
            )
            .unwrap_or_else(|error| panic!("a surface: {error}"))
    }

    /// What a thread of presentation on `entry` and `shared` is given.
    fn parts(&self, entry: &Arc<WindowEntry>, shared: &Arc<OutputShared>) -> PresentThreadParts {
        shared.set_period(period());
        PresentThreadParts {
            shared: Arc::clone(shared),
            clock: t3dd_base::MonotonicClock::start(),
            loan: Arc::clone(&entry.loan),
            access: self.access.clone(),
            entry: Arc::clone(entry),
            handoff: Arc::clone(&self.handoff),
            client: self.client.clone(),
            account: test_account(),
            name: test_name(),
            hdr_changed: None,
            mode_changed: None,
            service: None,
        }
    }

    /// The holders of the window `window` the loop wrote last.
    fn holders(&self, window: WindowId) -> u32 {
        self.client.window(window).map_or(0, |view| view.holders)
    }

    /// The holders of each window the loop destroyed, at its destruction.
    fn held_at_destruction(&self) -> Vec<u32> {
        self.log
            .ops()
            .iter()
            .filter_map(|(op, _)| match op {
                NativeOp::HeldAtDestruction(_, holders) => Some(*holders),
                _ => None,
            })
            .collect()
    }

    /// Whether the loop destroyed a window.
    fn destroyed(&self) -> bool {
        self.log
            .ops()
            .iter()
            .any(|(op, _)| matches!(op, NativeOp::Destroyed(_)))
    }

    /// Gives the native window made last the size `RESIZED`, as the system does.
    fn resize_doubled(&self) {
        self.events
            .send(OwnedEvent::Resized {
                window: last_native(&self.log),
                size_px: RESIZED,
            })
            .unwrap_or_else(|error| panic!("the size said: {error}"));
    }

    /// Asks the loop to leave and waits for it.
    fn leave(&mut self) {
        ask_leave(&self.client);
        if let Some(main) = self.main.take() {
            joined(main).unwrap_or_else(|| panic!("the loop ends"));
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

/// The engine stops with a surface presenting: its surface goes first, on the main thread, then
/// the window, whose only holder is then the main thread. Fault seen failing: `close` of the loop
/// without `release` (the window destroyed while its surface still holds it: two holders at its
/// destruction).
#[test]
fn shutdown_releases_surfaces_before_windows() {
    shutdown_releases_surfaces_before_windows_on(crate::handoff::SurfaceThread::Main);
}

/// Off Apple, the engine stops with a surface presenting: its thread ends its surface, then the
/// window is destroyed, the main thread its only holder. Fault seen failing: the surface ended by
/// its thread without the case given back to `none` (the closing never ends).
#[test]
fn off_apple_shutdown_releases_surfaces_before_windows() {
    shutdown_releases_surfaces_before_windows_on(crate::handoff::SurfaceThread::Presenter);
}

/// The test of the shutdown, the surfaces made and ended on `surface_thread`.
fn shutdown_releases_surfaces_before_windows_on(surface_thread: crate::handoff::SurfaceThread) {
    let mut rig = Rig::on(surface_thread);
    let (window, entry, presenting) = rig.presenting();
    // The loop writes the holders at its next batch after the surface is made.
    assert!(
        rig.until(|| rig.holders(window) == 2),
        "the main thread and the surface hold it: {}",
        rig.holders(window)
    );
    rig.leave();
    let ended = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
        presenting.handle.is_finished()
    });
    // Stopped whatever happened, so that a failure never leaves a thread behind.
    let end = presenting.stopped();
    assert!(ended, "the closing of the window ended its thread");
    assert_eq!(end, ThreadEnd::Asked);
    assert_eq!(
        rig.held_at_destruction(),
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
    surface_destroyed_on(crate::handoff::SurfaceThread::Main);
}

/// Off Apple, a surface ends on its thread of presentation, stopped, the window kept. Fault: the
/// surface parked for the main thread (ended there).
#[test]
fn off_apple_surface_destroyed_on_its_thread() {
    surface_destroyed_on(crate::handoff::SurfaceThread::Presenter);
}

/// The test of the end of a surface, on `surface_thread`.
fn surface_destroyed_on(surface_thread: crate::handoff::SurfaceThread) {
    let rig = Rig::on(surface_thread);
    let (_, entry, presenting) = rig.presenting();
    let owner = rig.owner_of(&presenting);
    let _ = presenting.stopped();
    assert!(rig.surface_gone(&entry), "the surface goes");
    assert_eq!(entry.loan.ended_on(), [owner], "ended on its thread");
}

/// `present` stopped keeps its windows: the surface goes, the window stays open, held by the main
/// thread alone. Fault seen failing: the stop that closes the window (`release` asked by the stop
/// of the thread).
#[test]
fn present_stop_keeps_windows() {
    let rig = Rig::new();
    let (window, _entry, presenting) = rig.presenting();
    let _ = presenting.stopped();
    assert!(
        rig.until(|| rig.holders(window) == 1),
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
    failed_present_thread_ends_its_surface_on(crate::handoff::SurfaceThread::Main);
}

/// Off Apple, a thread of presentation that panics ends its surface itself, by its guard, and gives
/// the case back; the output says it failed. Fault: the guard without `end_home` (the case never
/// given back, no thread presents on the window again).
#[test]
fn off_apple_failed_present_thread_ends_its_surface() {
    failed_present_thread_ends_its_surface_on(crate::handoff::SurfaceThread::Presenter);
}

/// The test of the surface of a thread that panics, on `surface_thread`.
fn failed_present_thread_ends_its_surface_on(surface_thread: crate::handoff::SurfaceThread) {
    let rig = Rig::on(surface_thread);
    let (_, entry, presenting) = rig.presenting();
    let owner = rig.owner_of(&presenting);
    let shared = &presenting.shared;
    let late = image_submitted(shared, 2);
    // A panic in the thread: its notice of an image with no output to present it into.
    shared.panic_at_next_notice();
    shared.push_notice_for_tests(image_submitted(shared, 1));
    shared.wake();
    assert!(
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || presenting
            .handle
            .is_finished()),
        "the thread ends"
    );
    assert!(
        presenting.handle.join().is_err(),
        "the thread ended on its panic"
    );
    assert!(rig.surface_gone(&entry), "the surface goes");
    assert_eq!(entry.loan.ended_on(), [owner]);
    // The panic leaves no output behind, and says the output failed (G3).
    assert_eq!(shared.state(), OutputState::Failed, "the output failed");
    assert!(shared.output().is_none(), "its output destroyed");
    // Neither the notice in hand as the thread ended, nor the one of an image recorded since, is
    // waited for by the other outputs of the device (request 195). Faults seen failing: one of the two
    // counted for ever.
    assert_eq!(shared.in_flight.waiting(), 0, "the one in hand");
    shared.push_notice_for_tests(late);
    assert_eq!(shared.in_flight.waiting(), 0, "in flight for nobody");
}

/// A surface given back whose output cannot be made at its new size (G2): the thread fails, and the
/// surface it took back goes to the main thread, never ends on the thread that presents. Fault
/// seen failing: the surface taken back held outside the guard during the steps that may fail
/// (ended on the thread of presentation by the `?`).
#[test]
fn a_surface_back_that_fails_ends_on_the_main_thread() {
    a_surface_resized_that_fails_ends_on(crate::handoff::SurfaceThread::Main);
}

/// Off Apple, a surface made again at a new size whose output cannot be made: the thread fails, and
/// ends its surface itself. Fault: the surface held outside the guard during the steps that may
/// fail (the case never given back).
#[test]
fn off_apple_a_surface_resized_that_fails_ends_on_its_thread() {
    a_surface_resized_that_fails_ends_on(crate::handoff::SurfaceThread::Presenter);
}

/// The test of the output refused at a new size, the surface of `surface_thread`.
fn a_surface_resized_that_fails_ends_on(surface_thread: crate::handoff::SurfaceThread) {
    let rig = Rig::on(surface_thread);
    let (window, entry, presenting) = rig.presenting();
    let owner = rig.owner_of(&presenting);
    // The table of the textures of the device filled: the output of the new size is refused.
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    let desc = test_texture_desc([1, 1]);
    let mut made = 0_u32;
    while made < TEXTURES_AT_MOST && device.create_texture(&desc, None).is_ok() {
        made += 1;
    }
    assert!(made < TEXTURES_AT_MOST, "the table of the textures filled");
    drop(device);
    resized_by_the_system(&entry, window, [SIZE[0] + 1, SIZE[1] + 1]);
    presenting.shared.wake();
    assert!(
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || presenting
            .handle
            .is_finished()),
        "the thread ends on the output refused: {:?} {:?} {:?}",
        presenting.shared.output(),
        presenting.shared.state(),
        entry.loan.state()
    );
    let shared = Arc::clone(&presenting.shared);
    let end = presenting.stopped();
    assert!(matches!(end, ThreadEnd::Failed(_)), "{end:?}");
    assert!(rig.surface_gone(&entry), "the surface goes");
    assert_eq!(entry.loan.ended_on(), [owner], "on its thread");
    assert_eq!(shared.state(), OutputState::Failed);
}

/// A new thread on a window whose older surface is not destroyed yet waits for it: never two
/// surfaces on one window, and the new one is made after the older one went. The race of two
/// askers on one case is `loan::tests::a_creation_raced_by_many_threads_is_taken_once`. Fault
/// seen failing: the guard of the surface that drops it on its thread instead of giving it to the
/// case (the surface before ends there, not on the main thread before the next is made).
#[test]
fn restart_never_makes_two_surfaces_on_one_window() {
    restart_never_makes_two_surfaces_on(crate::handoff::SurfaceThread::Main);
}

/// As `restart_never_makes_two_surfaces_on_one_window`, the surfaces made and ended by their
/// threads of presentation (all systems but Apple's): the next thread waits on the case of the
/// window, said `releasing`, and makes its surface once the one before ended its own. Fault seen
/// failing: the creation made without a look at the case nor its exchange (two surfaces on the
/// window).
#[test]
fn off_apple_restart_never_makes_two_surfaces_on_one_window() {
    restart_never_makes_two_surfaces_on(crate::handoff::SurfaceThread::Presenter);
}

/// The test of the two surfaces, on `surface_thread`.
fn restart_never_makes_two_surfaces_on(surface_thread: crate::handoff::SurfaceThread) {
    let waiting = match surface_thread {
        crate::handoff::SurfaceThread::Main => OutputState::Creating,
        crate::handoff::SurfaceThread::Presenter => OutputState::Releasing,
    };
    let rig = Rig::on(surface_thread);
    // The first presents; each next one starts while the one before still holds its surface, so
    // the two threads overlap on the case of the window.
    let (window, entry, mut presenting) = rig.presenting();
    for turn in 1..=2_u64 {
        let next = rig.present(&entry);
        // The next thread waits for the case, said by its state, which it writes as it finds
        // the case held: no surface made beside the one that presents, on a few looks.
        assert!(
            rig.until(|| next.shared.state() == waiting),
            "the next thread waits for the case: {:?}",
            next.shared.state()
        );
        for _ in 0..LOOKS_WAITING {
            assert_eq!(entry.made.load(Ordering::Relaxed), turn, "one surface");
            assert!(rig.holders(window) <= 2, "never two surfaces");
            assert_eq!(next.shared.state(), waiting);
            rig.client.wake_loop();
            thread::sleep(TEST_PAUSE);
        }
        let _ = presenting.stopped();
        rig.running(&next.shared);
        assert_eq!(
            entry.made.load(Ordering::Relaxed),
            turn + 1,
            "the next made after"
        );
        assert_eq!(
            entry.loan.ended_on().len(),
            usize::try_from(turn).unwrap_or(usize::MAX),
            "the one before ended first"
        );
        assert!(
            rig.until(|| rig.holders(window) == 2),
            "the main thread and one surface"
        );
        presenting = next;
    }
    let _ = presenting.stopped();
    assert!(rig.surface_gone(&entry), "the last surface goes");
    assert_eq!(
        entry.made.load(Ordering::Relaxed),
        3,
        "one surface per thread"
    );
    assert_eq!(entry.loan.ended_on().len(), 3, "each ended");
}

/// Pushes the size `size_px` the system gives `window` into the ring of the notices of `entry`.
fn resized_by_the_system(entry: &WindowEntry, window: WindowId, size_px: [u32; crate::PAIR]) {
    entry
        .notices
        .get()
        .unwrap_or_else(|| panic!("the ring of the notices of the window"))
        .push(t3dd_platform::WindowNotice::Resized {
            id: window,
            size_px,
            scale: 1.0,
        });
}

/// The notice of an image submitted, drawn into the output `shared` holds now.
#[track_caller]
fn image_submitted(shared: &OutputShared, image: u64) -> ImageSubmitted {
    let (output, _) = shared.output().unwrap_or_else(|| panic!("an output"));
    ImageSubmitted {
        stage: shared.stage.load(Ordering::Relaxed),
        image: FrameIndex(image),
        shown: Some(DrawnOutput {
            texture: output,
            left: t3dd_gpu::OutputLastWrite::COPY_WRITE,
        }),
    }
}

/// An output made again between the notice of an image and its presentation has received nothing:
/// the image is counted lost, never an empty output presented for it; the next one, drawn into the
/// new output, is presented. Fault seen failing: the output there now presented whatever the image
/// drew into (request 98).
#[test]
fn an_output_made_again_after_the_notice_is_never_presented() {
    let rig = Rig::new();
    let (_, shared, parts) = rig.output_parts();
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    let mut surface = rig.offscreen_surface(&device);
    let mut output = None;
    let mut lost = LostImages::default();
    crate::thread::make_output_for_tests(&parts, &device, SIZE, &mut output);
    let drawn = image_submitted(&shared, 1);
    crate::thread::make_output_for_tests(&parts, &device, SIZE, &mut output);
    drop(device);
    let presented = crate::thread::present_one(&parts, &mut surface, drawn, &mut lost);
    assert_eq!(presented, None);
    assert_eq!(presented_and_lost(&shared.counters), (0, 1));
    let recreating = crate::counters::LostReason::Recreating;
    assert_eq!(shared.counters.lost(recreating), 1);
    assert!(
        shared.take_image_asked_for_tests(),
        "another asked in its place"
    );
    let drawn = image_submitted(&shared, 2);
    assert!(crate::thread::present_one(&parts, &mut surface, drawn, &mut lost).is_some());
    assert_eq!(presented_and_lost(&shared.counters), (1, 1));
}

/// A presentation refused because another thread submits on the queue of the images is tried again,
/// the image of the layer kept: presented once the queue is let go, no image lost. Past
/// `present.queue_retry_periods` it is lost, and another image is asked in its place. Faults seen
/// failing: the first refusal taken as an image lost; no image asked for the one lost (request 189, request 197).
#[test]
fn a_presentation_on_a_queue_held_is_tried_again() {
    /// The periods waited: far past the time the queue is held.
    const PATIENT: u32 = 1_000;
    /// The time the queue is held: many tries.
    const HELD: Duration = Duration::from_millis(5);
    let rig = Rig::new();
    let (_, shared, parts) = rig.output_parts();
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    let mut surface = rig.offscreen_surface(&device);
    let mut output = None;
    let mut lost = LostImages::default();
    crate::thread::make_output_for_tests(&parts, &device, SIZE, &mut output);
    let reference = device
        .realization()
        .downcast_ref::<t3dd_gpu::reference::ReferenceDevice>()
        .unwrap_or_else(|| panic!("the reference device"));
    let main = device.queues().native(t3dd_gpu::QueueRole::Main);
    let hold = |held| reference.hold_token(main, held);
    let mut base = PresentBaseSettings {
        queue_retry_periods: PATIENT,
        queue_retry_pause_us: 250,
        ..PresentBaseSettings::default()
    };
    shared.apply(&base);
    assert_eq!(parts.bounds().queue_pause, Duration::from_micros(250));
    hold(true);
    let presented = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(HELD);
            hold(false);
        });
        crate::thread::present_one(&parts, &mut surface, image_submitted(&shared, 1), &mut lost)
    });
    assert!(presented.is_some(), "presented once the queue is free");
    assert_eq!(presented_and_lost(&shared.counters), (1, 0));
    assert!(
        !shared.take_image_asked_for_tests(),
        "none lost, none asked"
    );

    base.queue_retry_periods = 1;
    shared.apply(&base);
    hold(true);
    let presented =
        crate::thread::present_one(&parts, &mut surface, image_submitted(&shared, 2), &mut lost);
    hold(false);
    assert_eq!(presented, None, "the bound reached");
    assert_eq!(presented_and_lost(&shared.counters), (1, 1));
    assert!(
        shared.take_image_asked_for_tests(),
        "another asked in its place"
    );
    let presented =
        crate::thread::present_one(&parts, &mut surface, image_submitted(&shared, 3), &mut lost);
    assert!(presented.is_some(), "the layer kept its image");
}

/// An image lost is asked again at once while the losses are recent; once they lasted
/// `present.rest_wake_ms`, one image is asked per such sleep, and one presented starts afresh. Fault
/// to see failing: another image asked at once for each one lost (a card that refuses every image
/// has a scene at rest drawn whole at each refresh).
#[test]
fn images_lost_without_end_are_asked_once_per_rest() {
    const REST: Duration = Duration::from_secs(1);
    let start = std::time::Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut lost = LostImages::default();
    assert!(lost.lost(at(0), REST) && lost.lost(at(999), REST), "recent");
    assert!(!lost.due(|| at(5_000)), "nothing was put off");
    assert!(!lost.lost(at(1_000), REST), "they lasted");
    assert!(!lost.due(|| at(1_999)), "not before the end of the rest");
    assert!(lost.due(|| at(2_000)), "asked then");
    assert!(!lost.due(|| at(9_000)), "once");
    assert!(!lost.lost(at(2_010), REST), "lost again, put off again");
    lost.presented();
    assert!(!lost.due(|| at(9_000)), "presented: nothing is owed");
    assert!(lost.lost(at(9_000), REST), "the next loss is a first one");
    // A window hidden after its loss: nothing was due for a long time.
    assert!(lost.lost(at(20_000), REST), "a loss alone, not a row");
}

/// Makes the output of `shared` at `size` before its surface follows, so that an image drawn into
/// it still fits once the surface is back.
#[track_caller]
fn output_made_at(
    rig: &Rig,
    entry: &Arc<WindowEntry>,
    shared: &Arc<OutputShared>,
    size: [u32; crate::PAIR],
) {
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    crate::thread::make_output_for_tests(&rig.parts(entry, shared), &device, size, &mut None);
}

/// What the thread of presentation says of each image: one presented is known by its number and told
/// to who follows, and its instants are given; one lost is neither known nor told. Fault seen
/// failing: the number not noted as the image is presented.
#[test]
fn an_image_presented_is_known_and_told_one_lost_is_not() {
    const SHOWN: u64 = 7;
    const LOST: u64 = 8;
    let rig = Rig::new();
    let (_, _, presenting) = rig.presenting();
    let shared = &presenting.shared;
    let told = |of: u64| {
        core::iter::from_fn(|| shared.events.next())
            .any(|event| matches!(event, crate::ImageEvent::Presented { image, .. } if image == of))
    };
    shared.events.follow();
    assert!(!shared.was_presented(SHOWN));
    shared.push_notice_for_tests(image_submitted(shared, SHOWN));
    shared.wake();
    assert!(rig.until(|| shared.in_flight.waiting() == 0), "it went");
    assert_eq!(presented_and_lost(&shared.counters), (1, 0));
    assert!(shared.was_presented(SHOWN), "known");
    assert!(told(SHOWN), "told");
    // Drawn into an output that is not there any more.
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    let texture = device
        .create_texture(&test_texture_desc(SIZE), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    drop(device);
    let mut lost = image_submitted(shared, LOST);
    if let Some(drawn) = &mut lost.shown {
        drawn.texture = texture;
    }
    shared.push_notice_for_tests(lost);
    shared.wake();
    assert!(
        rig.until(
            || presented_and_lost(&shared.counters) == (1, 1) && shared.in_flight.waiting() == 0
        ),
        "the image lost"
    );
    assert!(!shared.was_presented(LOST));
    assert!(shared.was_presented(SHOWN), "the one before stays");
    assert!(!told(LOST));
    // The surface reads the instant of an image as it acquires one after it.
    let mut next = LOST;
    assert!(
        rig.until(|| {
            next += 1;
            shared.push_notice_for_tests(image_submitted(shared, next));
            shared.wake();
            shared.events.an_instant_was_given()
        }),
        "the instants given"
    );
    let _ = presenting.stopped();
}

/// A resize lends the surface to the main thread, which sets its layer, and takes it back: the
/// image submitted meanwhile waits in its ring and is presented at the return, counted late,
/// never lost. Fault seen failing: the notices drained while the surface is lent (the image lost
/// for want of a surface).
#[test]
fn apple_surface_loan_round_trip() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Main);
    let (window, entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    output_made_at(&rig, &entry, shared, RESIZED);
    resized_by_the_system(&entry, window, RESIZED);
    shared.push_notice_for_tests(image_submitted(shared, 1));
    shared.wake();
    assert!(
        rig.until(|| shared.output().is_some_and(|(_, size)| size == RESIZED)
            && shared.in_flight.waiting() == 0),
        "the surface came back at its new size and the image went"
    );
    assert_eq!(
        presented_and_lost(&shared.counters),
        (1, 0),
        "the image presented on the surface back, never lost"
    );
    let _ = presenting.stopped();
}

/// The image submitted while the surface is lent is kept: presented at the return, counted late.
/// Fault seen failing: the notices drained while the surface is lent.
#[test]
fn surface_loan_keeps_the_rendered_image() {
    a_resize_keeps_the_rendered_image(crate::handoff::SurfaceThread::Main);
}

/// Off Apple, a resize lends nothing: the thread makes its surface again itself, and presents the
/// image submitted meanwhile, never lost, never late. Fault: a resize taken for a loan
/// whatever the rule (the image counted late).
#[test]
fn off_apple_a_resize_keeps_the_rendered_image() {
    a_resize_keeps_the_rendered_image(crate::handoff::SurfaceThread::Presenter);
}

/// The test of the image submitted during a resize, the surface of `surface_thread`.
fn a_resize_keeps_the_rendered_image(surface_thread: crate::handoff::SurfaceThread) {
    let rig = Rig::on(surface_thread);
    // It turns only when woken, never between the notice and the size pushed below, so that the
    // image is always presented at the return of the surface.
    let (window, entry, presenting) = rig.presenting_asleep();
    let shared = &presenting.shared;
    // The size first, then the image: whatever wakes the thread between them, the image finds
    // the surface lent.
    let asked = [SIZE[0] + 1, SIZE[1] + 1];
    output_made_at(&rig, &entry, shared, asked);
    resized_by_the_system(&entry, window, asked);
    shared.push_notice_for_tests(image_submitted(shared, 1));
    shared.wake();
    assert!(
        rig.until(|| shared.in_flight.waiting() == 0),
        "the image went"
    );
    assert_eq!(
        presented_and_lost(&shared.counters),
        (1, 0),
        "the image presented, never lost"
    );
    assert_eq!(
        crate::counters::OutputCounters::read(&shared.counters.loan_delayed),
        u64::from(surface_thread == crate::handoff::SurfaceThread::Main),
        "late only at the return of a surface lent"
    );
    let _ = presenting.stopped();
}

/// A resize lends the surface to the main thread, which sets its layer, and takes it back at its
/// new size, its output made again: the image drawn at the size before has no place in it and is
/// counted lost, once; the next one is presented. Fault seen failing: the output made again
/// presented for the image before it, empty (request 98).
#[test]
fn a_resize_loses_the_image_of_the_size_before() {
    let rig = Rig::new();
    let (window, entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    resized_by_the_system(&entry, window, RESIZED);
    shared.push_notice_for_tests(image_submitted(shared, 1));
    shared.wake();
    assert!(
        rig.until(|| shared.output().is_some_and(|(_, size)| size == RESIZED)
            && shared.in_flight.waiting() == 0),
        "the surface came back at its new size and the image went"
    );
    assert_eq!(presented_and_lost(&shared.counters), (0, 1));
    shared.push_notice_for_tests(image_submitted(shared, 2));
    shared.wake();
    assert!(
        rig.until(|| presented_and_lost(&shared.counters) == (1, 1)),
        "the next image presented"
    );
    let _ = presenting.stopped();
}

/// A thread of presentation asked to stop without a wake ends within the bound of its wait.
/// Fault seen failing: a park without a bound (the thread never ends).
#[test]
fn every_present_wait_is_bounded() {
    let rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting();
    presenting.stop.store(true, Ordering::Release);
    assert!(
        joined(presenting.handle).is_some(),
        "ended within its bound, unwoken"
    );
}

/// An image of a form on trial that the card did not run whole for a reason that passes proves
/// nothing and blames nothing: another is asked, as many times as a form may lose images, never
/// without end; a whole one proves the form. Fault seen failing: another image asked at each (a
/// window still that draws for ever while a resource is not resident).
#[test]
fn a_form_on_trial_asks_a_bounded_number_of_images() {
    use t3dd_frame::conductor::{ImageReport, OutputStage};
    use t3dd_gpu::ImageShortfall;

    /// Fixed (test): the number of the form.
    const FORM: u64 = 7;
    let rig = Rig::new();
    let (entry, shared, _) = rig.output_parts();
    let (_, outcome) = rig.image_of(&shared);
    let mut stage = rig.stage_of(&entry, &shared, outcome.clone());
    let copies = t3dd_settings::PublishedCopies::default();
    let mut now = t3dd_base::Nanos(0);
    // Whether the image after one the card fell short of so is asked by the stage itself.
    let mut asks = |short: Option<ImageShortfall>| {
        now = now.saturating_add(period());
        outcome.gathered_for_tests(FORM).taken_back_for_tests(short);
        stage.image_done(
            &ImageReport {
                image: 0,
                launched: now,
                returned: now,
                gpu_ns: None,
                settings_applied: 0,
                failed: false,
                consumer_fault: false,
            },
            &copies,
        );
        now = now.saturating_add(period());
        stage
            .image_due(now)
            .unwrap_or_else(|| panic!("an image due at its refresh"))
            .redraw
    };
    let mut asked = 0;
    for short in [ImageShortfall::NotResidentYet, ImageShortfall::PathBlocked].repeat(4) {
        asked += u32::from(asks(Some(short)));
    }
    assert_eq!(asked, outcome.bound());
    assert_eq!(shared.take_given_up_form(), None);
    assert_eq!(shared.take_proved_form(), None);
    assert!(!asks(None));
    assert_eq!(shared.take_proved_form(), Some(FORM));
}

/// Plays the images of a form through `stage`, each ended as told: `None` whole, else what the
/// card was not given.
fn play_images(
    stage: &mut PresentStage,
    outcome: &t3dd_render_graph::OutputOutcome,
    form: u64,
    images: &[Option<t3dd_gpu::ImageShortfall>],
) {
    use t3dd_frame::conductor::{ImageReport, OutputStage};
    for short in images {
        outcome
            .gathered_for_tests(form)
            .taken_back_for_tests(*short);
        stage.image_done(
            &ImageReport {
                image: 0,
                launched: t3dd_base::Nanos(0),
                returned: t3dd_base::Nanos(0),
                gpu_ns: None,
                settings_applied: 0,
                failed: false,
                consumer_fault: false,
            },
            &t3dd_settings::PublishedCopies::default(),
        );
    }
}

/// A form put back in force after a rejection was proved before, under another number: an object
/// gone for good never gives it up (P1.21 (k)). Fault that turns it red: the number of the form
/// proved compared alone (the output fails, the window that showed empties).
#[test]
fn a_form_put_back_in_force_is_not_on_trial() {
    use t3dd_gpu::ImageShortfall::ObjectGone;
    let rig = Rig::new();
    let (entry, shared, _) = rig.output_parts();
    let (_, outcome) = rig.image_of(&shared);
    let mut stage = rig.stage_of(&entry, &shared, outcome.clone());
    let gone = [Some(ObjectGone); 4];
    play_images(&mut stage, &outcome, 1, &gone);
    assert_eq!(shared.take_given_up_form(), Some(1), "on trial: given up");
    shared.say_restored(2);
    play_images(&mut stage, &outcome, 2, &gone);
    assert_eq!(shared.take_given_up_form(), None, "proved before: kept");
}

/// A form given up that loses another image before the point of service, otherwise, keeps the loss
/// it was given up by; one that drew since says the new one. Faults that turn it red: each loss
/// noted (the image the system asked hides the fault); the first kept for ever.
#[test]
fn a_form_given_up_keeps_the_loss_it_was_given_up_by() {
    use t3dd_gpu::ImageShortfall::{Faulty, ObjectGone};
    use t3dd_render_graph::ImageLoss;
    let rig = Rig::new();
    let (entry, shared, _) = rig.output_parts();
    let (_, outcome) = rig.image_of(&shared);
    let mut stage = rig.stage_of(&entry, &shared, outcome.clone());
    let row = |short| vec![Some(short); usize::try_from(outcome.bound()).unwrap_or(0) + 1];
    play_images(&mut stage, &outcome, 1, &row(Faulty));
    assert_eq!(outcome.given_up_by(1), Some(ImageLoss::CommandFault));
    play_images(&mut stage, &outcome, 1, &row(ObjectGone));
    assert_eq!(outcome.last().lost, Some(ImageLoss::Incomplete));
    assert!(outcome.names_gone_objects(), "given up again");
    assert_eq!(outcome.given_up_by(1), Some(ImageLoss::CommandFault));
    assert_eq!(shared.take_given_up_form(), Some(1));
    play_images(&mut stage, &outcome, 1, &[None]);
    play_images(&mut stage, &outcome, 2, &row(ObjectGone));
    assert_eq!(outcome.given_up_by(2), Some(ImageLoss::Incomplete));
    assert_eq!(outcome.given_up_by(1), None, "another form");
}

/// A form given up that draws before the point of service reads it is given up no more. Fault that
/// turns it red: the word left (a window that draws well fails).
#[test]
fn a_form_that_draws_after_all_is_not_given_up() {
    use t3dd_gpu::ImageShortfall::Faulty;
    let rig = Rig::new();
    let (entry, shared, _) = rig.output_parts();
    let (_, outcome) = rig.image_of(&shared);
    let mut stage = rig.stage_of(&entry, &shared, outcome.clone());
    play_images(&mut stage, &outcome, 1, &[Some(Faulty), Some(Faulty)]);
    play_images(&mut stage, &outcome, 1, &[None]);
    assert_eq!(shared.take_given_up_form(), None);
    assert_eq!(shared.take_proved_form(), Some(1));
}

/// The stage of a graph opened again asks an image for the image shown, whose producer gives it
/// once. Fault that turns it red: the word of `show` left taken by the images lost (a window at
/// rest stays empty).
#[test]
fn a_stage_posed_again_asks_for_the_image_shown() {
    use t3dd_frame::conductor::OutputStage;
    let rig = Rig::new();
    let (entry, shared, _) = rig.output_parts();
    // Each stage is a new one, asked at its first refresh.
    let asks = |now: u64| {
        let (_, mut stage) = rig.stage(&entry, &shared);
        stage
            .image_due(t3dd_base::Nanos(now * period().0))
            .is_some_and(|request| request.redraw)
    };
    assert!(!asks(1), "nothing shown: nothing asked");
    let shown = rig
        .access
        .enter()
        .unwrap_or_else(|| panic!("the device"))
        .create_texture(&test_texture_desc([1, 1]), None)
        .unwrap_or_else(|error| panic!("the image shown: {error}"));
    shared.show(Some((shown, [1, 1], crate::test_support::SDR_FORMAT)));
    assert!(asks(2));
    assert!(asks(3), "the word of `show` taken by the image before");
}

/// The nodes of no owner: the graph of an image without those of the module.
struct NoHooks;

impl OutputHooks for NoHooks {
    fn head(&self, _image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        Vec::new()
    }

    fn before_submit(&self, _image: &Arc<OutputImage>) -> Option<NodeSpec> {
        None
    }

    fn after_submit(&self, _image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        Vec::new()
    }
}

/// A scheduler whose graphs the thread of the test plays: no worker of frame, and the service never
/// helping it, so that the thread attached runs every node of a graph as it waits for its run.
fn scheduler_of_the_test() -> Scheduler {
    let config = SchedulerConfig {
        service_helps_frame: t3dd_tasks::Choice::Off,
        ..SchedulerConfig::for_tests(0, 1)
    };
    Scheduler::start_with(
        &config,
        &one_level_machine(t3dd_topology::test_support::TEST_CORES),
        Box::new(NativeThreads),
    )
    .unwrap_or_else(|error| panic!("a scheduler: {error}"))
}

/// The thread of the test, attached to `scheduler`.
fn attached(scheduler: &Scheduler) -> t3dd_tasks::AttachedThread {
    scheduler
        .attach_current_thread(
            t3dd_tasks::AttachedRole::Participant("test"),
            t3dd_tasks::CoreOccupancy::Sleeping,
        )
        .unwrap_or_else(|error| panic!("the test attached: {error}"))
}

/// The graph of the images of `form`, with the nodes of `hooks`, installed on `scheduler`.
fn installed(
    scheduler: &Scheduler,
    form: &Arc<OutputImage>,
    hooks: &dyn OutputHooks,
) -> t3dd_tasks::GraphSlot {
    let compiler = scheduler.graph_compiler();
    let bound = t3dd_render_graph::image_graph(&compiler, form, hooks, crate::MODULE_NAME)
        .unwrap_or_else(|code| panic!("the graph of the image: {code}"));
    let graph = scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a place of graph: {error}"));
    if let Err(refused) = scheduler.install_graph(graph, bound) {
        panic!("the graph installed: {}", refused.error);
    }
    graph
}

/// One run of `graph` to its end on the thread `me`: whether it ran.
fn ran_once(me: &mut t3dd_tasks::AttachedThread, graph: t3dd_tasks::GraphSlot) -> bool {
    use t3dd_tasks::{Band, RunOutcome, RunWait, VersionBase};
    let done = me
        .run_graph(graph, Band::Frame, VersionBase(0))
        .ok()
        .and_then(|ticket| me.wait(ticket).ok());
    matches!(done, Some(RunWait::Finished(RunOutcome::Done)))
}

/// `the_card_copies_the_image_shown_byte_for_byte` (P1.19): on the card of Metal, without a window
/// nor a surface, the graph of a window copies the image shown into its output byte for byte: the
/// same bytes the copy made before the graph gave. The second half, the output into the image of
/// the layer, is `the_layer_holds_the_image_presented_byte_for_byte` (`t3dd_metal_bridge`,
/// `tests/surface.rs`). Said skipped without an adapter at the floor. Fault seen failing: the copy
/// of the graph one row less.
#[cfg(target_os = "macos")]
#[test]
fn the_card_copies_the_image_shown_byte_for_byte() {
    use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, ServedCard, open_auto_device};
    /// Fixed (test): the bytes of a reading back: above those of an image of `SIZE`.
    const CHUNK: u32 = 1 << 16;
    let Some(rig) = Rig::on_device(crate::handoff::SurfaceThread::OF_THE_TARGET, &|| {
        open_auto_device(
            &t3dd_gpu_metal::REALIZATION,
            &t3dd_gpu::DeviceOptions::default(),
        )
    }) else {
        eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
        return;
    };
    let (_entry, shared, parts) = rig.output_parts();
    let device = rig.device.as_ref().unwrap_or_else(|| panic!("the device"));
    let mut output = None;
    crate::thread::make_output_for_tests(&parts, device, SIZE, &mut output);
    let output = output.unwrap_or_else(|| panic!("the output"));
    let shown = device
        .create_texture(&test_texture_desc(SIZE), None)
        .unwrap_or_else(|error| panic!("the image shown: {error}"));
    let card = ServedCard::of(Arc::clone(device), "present.test", CHUNK, TEST_WAIT_LIMIT)
        .unwrap_or_else(|error| panic!("the card served by hand: {error}"));
    let format = crate::test_support::SDR_FORMAT;
    let pattern = pattern_in(format);
    card.write_texture(shown, SIZE, &pattern)
        .unwrap_or_else(|error| panic!("the image shown written: {error}"));
    card.write_texture(output, SIZE, &vec![u8::MAX; pattern.len()])
        .unwrap_or_else(|error| panic!("the output written: {error}"));
    shared.show(Some((shown, SIZE, format)));
    let (form, _outcome) = rig.image_of(&shared);
    let scheduler = scheduler_of_the_test();
    let mut me = attached(&scheduler);
    let graph = installed(&scheduler, &form, &NoHooks);
    assert!(ran_once(&mut me, graph), "the image of the graph ran");
    drop(me);
    assert_eq!(form.counts.images_lost.load(Ordering::Relaxed), 0);
    let held = card
        .read_texture(output, SIZE, format)
        .unwrap_or_else(|error| panic!("the output read back: {error}"));
    assert!(
        held == pattern,
        "the output holds the image shown, byte for byte"
    );
    scheduler.stop();
}

/// The conductor's side of an image allocates nothing in steady state: the image due, the graph
/// of the image (the head, the plan, the copy into the output, the lend, the encoding, the
/// submission, the take back, the notice), another image shown each time, the image done, the
/// images in flight read — beyond what the nodes of the graph and of the card allocate alone, the
/// same graph without the head and the notice of the module, measured the same way. Both graphs run
/// on the thread of the test, attached to a scheduler without a worker of frame, which runs every
/// node: each node of the module notes a run elsewhere, and none is seen. Fault seen failing: a
/// list made per image in the notice.
#[test]
fn the_image_path_of_the_conductor_allocates_nothing() {
    use t3dd_frame::conductor::{ImageReport, OutputStage};
    use t3dd_tasks::{AttachedThread, GraphSlot};

    let rig = Rig::new();
    let (entry, shared, parts) = rig.output_parts();
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    let mut output = None;
    crate::thread::make_output_for_tests(&parts, &device, SIZE, &mut output);
    let shown = device
        .create_texture(&test_texture_desc(SIZE), None)
        .unwrap_or_else(|error| panic!("the image shown: {error}"));
    // Given again before each image: its copy is recorded each time.
    let show = || shared.show(Some((shown, SIZE, crate::test_support::SDR_FORMAT)));
    drop(device);
    let (form, mut stage) = rig.stage(&entry, &shared);
    let scheduler = scheduler_of_the_test();
    let mut me = attached(&scheduler);
    // Each node of the module notes a run off this thread.
    let _ = shared.nodes_on.set(thread::current().id());
    let hooks = crate::graph::PresentHooks::new(&shared);
    let graph = installed(&scheduler, &form, &hooks);
    let card_graph = installed(&scheduler, &form, &NoHooks);
    let run = |me: &mut AttachedThread, graph: GraphSlot| u64::from(ran_once(me, graph));
    let copies = t3dd_settings::PublishedCopies::default();
    let mut now = t3dd_base::Nanos(0);
    let mut due = 0_u64;
    let mut ran = 0_u64;
    let mut image =
        |me: &mut AttachedThread, stage: &mut PresentStage, now: &mut t3dd_base::Nanos| {
            *now = now.saturating_add(period());
            show();
            if stage.image_due(*now).is_none() {
                return;
            }
            due += 1;
            ran += run(me, graph);
            let _ = shared.next_notice();
            shared.in_flight.notice_handled(None);
            stage.image_done(
                &ImageReport {
                    image: due,
                    launched: *now,
                    returned: *now,
                    gpu_ns: None,
                    settings_applied: 0,
                    failed: false,
                    consumer_fault: false,
                },
                &copies,
            );
        };
    for _ in 0..WARMED {
        image(&mut me, &mut stage, &mut now);
    }
    let ours = allocations_of!(|| {
        for _ in WARMED..MEASURED_FROM {
            image(&mut me, &mut stage, &mut now);
        }
    });
    let mut card_ran = 0_u64;
    for _ in 0..WARMED {
        show();
        card_ran += run(&mut me, card_graph);
    }
    let card = allocations_of!(|| {
        for _ in WARMED..MEASURED_FROM {
            show();
            card_ran += run(&mut me, card_graph);
        }
    });
    assert_eq!(due, MEASURED_FROM, "an image due at each refresh");
    assert_eq!(ran, MEASURED_FROM, "each image of the graph ran to its end");
    assert_eq!(
        card_ran, MEASURED_FROM,
        "each run of the card ran to its end"
    );
    assert_eq!(
        shared.nodes_elsewhere.load(Ordering::Relaxed),
        0,
        "every node of the module ran on the thread of the test"
    );
    assert_eq!(
        crate::counters::OutputCounters::read(&shared.counters.format_mismatch),
        0,
        "each image shown in the format of the output"
    );
    assert_eq!(
        form.counts.images_lost.load(Ordering::Relaxed),
        0,
        "each copy recorded, none refused"
    );
    assert_eq!(
        ours, card,
        "the path of the conductor allocates beyond the card"
    );
    drop(me);
    scheduler.stop();
}

/// The version of the list and another display given the window, moving together, make one read:
/// the flag is taken with the version, nothing waits at the next turn; a read refused waits its
/// delay, which the flag taken with the version never bypasses. Fault seen failing: the flag left
/// for the next turn by a look that stops at the version (a second read, the delay bypassed).
#[test]
fn a_version_and_another_display_together_make_one_read() {
    let handoff = Handoff::new(test_name());
    let window = WindowId::from_raw(t3dd_base::test_support::handle_at(0));
    let entry = handoff.entry_for_tests(window, false);
    let mut watch = crate::thread::RangeWatch::new(1);
    entry.note_other_display();
    assert!(watch.due(2, &entry), "a read waits");
    watch.read();
    assert!(!watch.due(2, &entry), "nothing at the next turn");
    entry.note_other_display();
    assert!(watch.due(3, &entry), "a read waits again");
    watch.wait(Duration::from_secs(60));
    assert!(!watch.due(3, &entry), "the delay holds");
}

/// Following the displays allocates nothing once its buffers are warmed: the version that moves,
/// the read of the range of the display of the window (`hdr_of`: the display of the window read
/// without its title, the list into the buffer kept), the range compared equal, and a read of the
/// capabilities into the lists kept (`reread`), its range changing at every other round. Fault
/// seen failing: the description of the window read whole (its title copied at each read).
#[test]
fn following_the_displays_allocates_nothing() {
    let rig = Rig::new();
    let (entry, _, parts) = rig.output_parts();
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    let mut surface = rig.offscreen_surface(&device);
    drop(device);
    let mut displays = Vec::new();
    let range = crate::thread::hdr_of(&parts, &mut displays);
    let plain = range.caps();
    assert!(
        plain.is_some(),
        "the range of the display of the window read"
    );
    let lit = plain.map(|hdr| t3dd_platform::HdrCaps {
        current_headroom: Some(2.0),
        ..hdr
    });
    let mut reference =
        crate::thread::Capabilities::of(surface.formats(), surface.present_modes(), plain);
    let mut scratch = crate::thread::Capabilities::of(&[], &[], None);
    let mut watch = crate::thread::RangeWatch::new(0);
    // Warmed: the buffer of the list and the lists of the capabilities at their size.
    for hdr in [lit, plain] {
        let read = crate::thread::reread(&parts, &mut surface, &mut reference, &mut scratch, hdr);
        assert!(read.is_ok(), "a read: {read:?}");
    }
    assert!(
        !crate::thread::hdr_of(&parts, &mut displays).differs_from(&reference),
        "the range read equal to the one held"
    );
    let mut rounds = 0_u64;
    let counted = allocations_of!(|| {
        for version in 1..=WARMED {
            if !watch.due(version, &entry) {
                continue;
            }
            // The range of the display, compared with the one held (equal after a plain round).
            let range = crate::thread::hdr_of(&parts, &mut displays);
            let compared = range.differs_from(&reference);
            let hdr = if version % 2 == 0 { lit } else { plain };
            let read =
                crate::thread::reread(&parts, &mut surface, &mut reference, &mut scratch, hdr);
            if range.caps().is_some() && read.is_ok() {
                rounds += 1;
            }
            core::hint::black_box(compared);
            watch.read();
        }
    });
    assert_eq!(rounds, WARMED, "each round looked, compared and read");
    assert_eq!(counted, 0, "following the displays allocates");
    drop(surface);
}

/// The work of a thread of presentation on an image allocates nothing once its output is made:
/// an image acquired, presented by a copy, counted. Played on the thread of the test with the
/// surface the loan made, the surface taken from its thread. Fault seen failing: a list made per
/// image in `present_one`.
#[test]
fn present_loop_allocates_nothing() {
    let rig = Rig::new();
    let (_, shared, parts) = rig.output_parts();
    // A surface of the reference made on the thread of the test, as the main thread makes one.
    let device = rig.access.enter().unwrap_or_else(|| panic!("the device"));
    let mut surface = rig.offscreen_surface(&device);
    let mut output = None;
    let mut lost = LostImages::default();
    crate::thread::make_output_for_tests(&parts, &device, SIZE, &mut output);
    drop(device);
    // Warmed: the first images take what the reference keeps.
    for image in 0..WARMED {
        let _ = crate::thread::present_one(
            &parts,
            &mut surface,
            image_submitted(&shared, image),
            &mut lost,
        );
    }
    let ours = allocations_of!(|| {
        for image in WARMED..MEASURED_FROM {
            let _ = crate::thread::present_one(
                &parts,
                &mut surface,
                image_submitted(&shared, image),
                &mut lost,
            );
        }
    });
    // The same calls of the card alone: what the backend of reference allocates for itself (its
    // execution on the processor), which a shipped game never takes.
    let output = output.unwrap_or_else(|| panic!("an output"));
    let mut card_presented = 0_u64;
    let card = allocations_of!(|| {
        for image in MEASURED_FROM..MEASURED_TO {
            let Some(device) = rig.access.enter() else {
                return;
            };
            if let Ok(Some(acquired)) = surface.acquire(&device, parts.shared.period())
                && surface
                    .present(
                        &device,
                        FrameIndex(image),
                        output,
                        acquired,
                        t3dd_gpu::FinalStep::Copy {
                            last_write: t3dd_gpu::OutputLastWrite::COPY_WRITE,
                        },
                        None,
                    )
                    .is_ok()
            {
                card_presented += 1;
            }
        }
    });
    assert_eq!(
        card_presented,
        MEASURED_TO - MEASURED_FROM,
        "the card alone presented each image"
    );
    assert_eq!(
        ours, card,
        "the work on an image allocates nothing past what the card does"
    );
    assert_eq!(
        crate::counters::OutputCounters::read(&shared.counters.presented),
        MEASURED_FROM,
        "every image warmed and measured was presented"
    );
    drop(surface);
}

/// A notice of its window wakes the thread of presentation at once: its sleep set above the bound
/// of the waits of the test, the size the system gives the window reaches its surface and its output.
/// Fault seen failing: the line that pushes the notice into the ring without waking the thread
/// (the size waits for the end of its sleep).
#[test]
fn a_notice_of_its_window_wakes_the_thread() {
    let rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting_asleep();
    rig.resize_doubled();
    let shared = Arc::clone(&presenting.shared);
    assert!(
        rig.until(|| shared.output().is_some_and(|(_, size)| size == RESIZED)),
        "the output at the size the system gave"
    );
    let _ = presenting.stopped();
}

/// A thread of presentation at rest sleeps: nothing to present, it turns at most once more in
/// `AT_REST`. Fault seen failing: its sleep bounded by the bound of an acquisition (a turn every
/// two periods of the display, at rest).
#[test]
fn a_thread_at_rest_sleeps() {
    let rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting_asleep();
    let shared = &presenting.shared;
    let before = shared.turns.load(Ordering::Relaxed);
    thread::sleep(AT_REST);
    let turns = shared.turns.load(Ordering::Relaxed) - before;
    assert!(turns <= TURNS_AT_REST, "{turns} turns at rest");
    let _ = presenting.stopped();
}

/// The display of the tests with the headroom `headroom` now.
fn lit(headroom: f32) -> DisplayInfo {
    DisplayInfo {
        hdr: t3dd_platform::HdrCaps {
            current_headroom: Some(headroom),
            ..one_display().hdr
        },
        ..one_display()
    }
}

/// Two displays side by side: the display of the tests in a high range, then one of the standard
/// range beside it.
fn high_then_plain_displays() -> [DisplayInfo; 2] {
    let high = t3dd_platform::HdrCaps {
        current_headroom: Some(2.0),
        potential_headroom: Some(4.0),
        peak_nits: Some(1_000.0),
    };
    [
        DisplayInfo {
            hdr: high,
            ..one_display()
        },
        beside(t3dd_platform::HdrCaps::default()),
    ]
}

/// A second display of the tests, beside the first on the desktop, of the range `hdr`.
fn beside(hdr: t3dd_platform::HdrCaps) -> DisplayInfo {
    let first = one_display();
    DisplayInfo {
        key: t3dd_platform::DisplayKey(first.key.0 + 1),
        position_px: [
            i32::try_from(first.size_px[0]).unwrap_or(i32::MAX),
            first.position_px[1],
        ],
        hdr,
        ..first
    }
}

impl Rig {
    /// Gives the displays `displays` as the system does, notified: read in the same passage.
    /// Waits until the loop wrote them: the version of the list moved, so that a test counts the
    /// turns of a thread only once there is a change to see.
    fn give_displays(&self, displays: Vec<DisplayInfo>) {
        let before = self.client.displays().version();
        self.events
            .send(OwnedEvent::Displays(displays))
            .unwrap_or_else(|error| panic!("the displays: {error}"));
        assert!(
            self.until(|| self.client.displays().version() != before),
            "the displays written"
        );
    }

    /// Moves the native window `window` to `position_px`, as the system does.
    fn move_window(&self, window: t3dd_platform::NativeWindowId, position_px: [i32; crate::PAIR]) {
        self.events
            .send(OwnedEvent::Moved {
                window,
                position_px,
            })
            .unwrap_or_else(|error| panic!("the move: {error}"));
    }

    /// Waits until the thread of `shared` turned `turns` times more.
    fn turned(&self, shared: &OutputShared, turns: u64) -> bool {
        let from = shared.turns.load(Ordering::Relaxed);
        self.until(|| shared.turns.load(Ordering::Relaxed) >= from + turns)
    }
}

/// The headroom of the high range of the display, alone changed (the brightness), is followed by
/// the output that presents on it at its next turn, without a wake from anyone: the thread sees
/// the version of the list of the displays move and reads the range of its display again, once,
/// the change counted; nothing is read while the list stays the same. Fault seen failing: the
/// thread that reads the range only when a command asks it (the headroom changed and never read).
#[test]
fn the_output_follows_a_change_of_the_headroom_alone() {
    let rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    let ([_, _], reads_before, changes_before) = shared.capabilities();
    // At rest, nothing changed: no read.
    thread::sleep(AT_REST);
    assert_eq!(
        shared.capabilities().1,
        reads_before,
        "nothing read at rest"
    );
    rig.give_displays(vec![lit(2.0)]);
    assert!(
        rig.until(|| shared.capabilities().2 > changes_before),
        "the headroom followed: {:?}",
        shared.capabilities()
    );
    assert_eq!(shared.capabilities().1, reads_before + 1, "read once");
    let _ = presenting.stopped();
}

/// Another display that changes reads nothing of the surface: the thread reads the range of its
/// own display, the same, and stops there. Fault seen failing: the capabilities read again at
/// every move of the version of the list.
#[test]
fn another_display_that_changes_reads_nothing() {
    let rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    let (_, reads_before, _) = shared.capabilities();
    rig.give_displays(vec![one_display(), beside(one_display().hdr)]);
    assert!(rig.turned(shared, 2), "the thread turned");
    rig.give_displays(vec![
        one_display(),
        beside(t3dd_platform::HdrCaps {
            current_headroom: Some(3.0),
            ..one_display().hdr
        }),
    ]);
    assert!(rig.turned(shared, 2), "the thread turned again");
    assert_eq!(shared.capabilities().1, reads_before, "nothing read");
    let _ = presenting.stopped();
}

/// A change of its display seen while its window is written by the loop (`window.busy`) is not
/// taken as seen: the range is read once the window reads again. Fault seen failing: the version
/// taken as seen whatever the read gave (the headroom never followed).
#[test]
fn a_change_seen_while_the_window_is_busy_is_read_later() {
    let rig = Rig::new();
    let (window, _entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    let (_, reads_before, changes_before) = shared.capabilities();
    rig.client.hold_window_write_for_tests(window);
    rig.give_displays(vec![lit(2.0)]);
    assert!(rig.turned(shared, 2), "the thread turned");
    let read_while_busy = shared.capabilities().1;
    rig.client.hold_window_write_for_tests(window);
    assert_eq!(read_while_busy, reads_before, "nothing read while busy");
    assert!(
        rig.until(|| shared.capabilities().2 > changes_before),
        "the headroom followed once the window reads: {:?}",
        shared.capabilities()
    );
    let _ = presenting.stopped();
}

/// A window moved by the system onto another display reads the profile of that display, the list
/// of the displays the same: the output of a window passed from a display of high range to one of
/// the standard range follows. Fault seen failing: only the version of the list followed (the
/// window moved, nothing read).
#[test]
fn a_window_moved_to_another_display_follows_its_range() {
    let rig = Rig::new();
    let displays = high_then_plain_displays();
    rig.give_displays(displays.to_vec());
    assert!(
        rig.until(|| {
            let mut displays = Vec::new();
            rig.client.displays().read(&mut displays);
            displays.len() == 2
        }),
        "two displays"
    );
    let (_, _entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    let (_, _, changes_before) = shared.capabilities();
    rig.move_window(last_native(&rig.log), displays[1].position_px);
    rig.client.wake_loop();
    assert!(
        rig.until(|| shared.capabilities().2 > changes_before),
        "the range of the other display followed: {:?}",
        shared.capabilities()
    );
    let _ = presenting.stopped();
}

/// A read caused by the displays alone that the card refuses for a moment is made again later,
/// never a failure of the output; the same refusal of a read the command asks fails it. Fault
/// seen failing: every refused read a failure (the output failed at a change of brightness).
#[test]
fn a_refused_read_caused_by_the_displays_is_made_again_later() {
    let rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    let (_, _, changes_before) = shared.capabilities();
    shared.set_read_fault(ReadFault::Refused);
    rig.give_displays(vec![lit(2.0)]);
    assert!(rig.turned(shared, 2), "the thread turned");
    assert_eq!(shared.state(), OutputState::Running, "not failed");
    shared.set_read_fault(ReadFault::None);
    assert!(
        rig.until(|| shared.capabilities().2 > changes_before),
        "read again later: {:?}",
        shared.capabilities()
    );
    // The command keeps its failure.
    shared.set_read_fault(ReadFault::Refused);
    shared.ask_reread();
    assert!(
        rig.until(|| presenting.handle.is_finished()),
        "the read the command asked ends the thread"
    );
    match presenting.stopped() {
        ThreadEnd::Failed(_) => {}
        ThreadEnd::Asked => panic!("the read the command asked fails the output"),
    }
}

/// A read caused by the displays alone that finds the surface carrying no format of the standard
/// range any more fails the output, as the command's would: only a refused read is borne. Fault
/// seen failing: every error of a read caused by the displays borne (the output presenting on a
/// surface it can no longer configure).
#[test]
fn a_read_of_the_displays_that_finds_no_standard_format_fails_the_output() {
    let rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    shared.set_read_fault(ReadFault::NoStandardFormat);
    rig.give_displays(vec![lit(2.0)]);
    assert!(
        rig.until(|| presenting.handle.is_finished()),
        "the output fails"
    );
    match presenting.stopped() {
        ThreadEnd::Failed(code) => assert_eq!(code, crate::codes::FORMAT_NOT_CARRIED),
        ThreadEnd::Asked => panic!("a format no longer carried fails the output"),
    }
}

/// A refusal that lasts is tried again once per `present.rest_wake_ms`, never at each turn of the
/// thread: woken twenty times, it tries once. Fault seen failing: a try at each turn.
#[test]
fn a_lasting_refusal_is_not_tried_at_each_turn() {
    let rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting();
    let shared = &presenting.shared;
    shared.set_read_fault(ReadFault::Refused);
    let before = shared.read_attempts.load(Ordering::Relaxed);
    rig.give_displays(vec![lit(2.0)]);
    assert!(
        rig.until(|| shared.read_attempts.load(Ordering::Relaxed) > before),
        "tried once"
    );
    let started = std::time::Instant::now();
    for _ in 0..20 {
        shared.wake();
        assert!(rig.turned(shared, 1), "the thread turned");
    }
    // One more try allowed per rest bound passed meanwhile.
    let rests =
        u64::try_from(started.elapsed().as_millis() / u128::from(shared.rest_wake_ms().max(1)))
            .unwrap_or(u64::MAX);
    let tries = shared.read_attempts.load(Ordering::Relaxed) - before;
    assert!(tries <= 1 + rests, "{tries} tries in {rests} rests");
    let _ = presenting.stopped();
}

/// A change of display that comes while the ring of the notices is full is never lost: the flag
/// beside the ring carries it. Fault seen failing: the change carried by the ring (lost, counted,
/// the range never followed).
#[test]
fn a_change_of_display_beside_a_full_ring_is_followed() {
    let rig = Rig::new();
    let displays = high_then_plain_displays();
    rig.give_displays(displays.to_vec());
    let (_, entry, presenting) = rig.presenting_asleep();
    let shared = &presenting.shared;
    let (_, _, changes_before) = shared.capabilities();
    let native = last_native(&rig.log);
    // The thread asleep reads no notice: twenty foci fill the ring.
    for turn in 0..20 {
        rig.events
            .send(OwnedEvent::Focus {
                window: native,
                focused: turn % 2 == 0,
            })
            .unwrap_or_else(|error| panic!("a focus: {error}"));
    }
    rig.move_window(native, displays[1].position_px);
    assert!(
        rig.until(|| entry.notices.get().is_some_and(|ring| ring.lost() > 0)),
        "the ring full"
    );
    assert!(
        rig.until(|| {
            shared.wake();
            shared.capabilities().2 > changes_before
        }),
        "the range of the other display followed: {:?}",
        shared.capabilities()
    );
    let _ = presenting.stopped();
}

/// A surface made while its window is written by the loop reads no range then; the range is read
/// at a next turn once the window reads, the display the same. Fault seen failing: the range of a
/// new window left unread until the displays change.
#[test]
fn a_surface_made_while_its_window_is_busy_reads_its_range_after() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Main);
    let window = rig.window();
    let entry = rig.entry(window);
    rig.client.hold_window_write_for_tests(window);
    let presenting = rig.present(&entry);
    let shared = &presenting.shared;
    rig.running(shared);
    let reads_while_busy = shared.capabilities().1;
    rig.client.hold_window_write_for_tests(window);
    assert_eq!(reads_while_busy, 0, "nothing read while busy");
    assert!(
        rig.until(|| {
            shared.wake();
            shared.capabilities().1 > 0
        }),
        "the range read once the window reads: {:?}",
        shared.capabilities()
    );
    let _ = presenting.stopped();
}

/// Off Apple, a thread of presentation reads its window before it makes its surface: written by the
/// loop then, nothing is made, and the surface is made at a next turn once the window reads. Fault:
/// the case not given back when the window does not read (no surface ever made).
#[test]
fn off_apple_a_surface_waits_for_its_busy_window() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Presenter);
    let window = rig.window();
    let entry = rig.entry(window);
    rig.client.hold_window_write_for_tests(window);
    let presenting = rig.present(&entry);
    let shared = &presenting.shared;
    for _ in 0..LOOKS_WAITING {
        shared.wake();
        assert_eq!(
            entry.made.load(Ordering::Relaxed),
            0,
            "nothing made while busy"
        );
        thread::sleep(TEST_PAUSE);
    }
    rig.client.hold_window_write_for_tests(window);
    rig.running(shared);
    assert_eq!(entry.made.load(Ordering::Relaxed), 1, "one surface");
    let _ = presenting.stopped();
}

/// A thread that found its window written by the loop, off Apple, is woken by the next batch: its
/// surface is made at once, never at the end of its sleep. Fault this test is made to see: the hold
/// of the window given back with the case, the batch left with nothing to do and the thread asleep.
#[test]
fn off_apple_a_busy_window_is_read_again_without_the_end_of_the_sleep() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Presenter);
    let window = rig.window();
    let entry = rig.entry(window);
    rig.client.hold_window_write_for_tests(window);
    let presenting = rig.present_under(
        &entry,
        &PresentBaseSettings {
            rest_wake_ms: LONG_REST_MS,
            ..PresentBaseSettings::default()
        },
    );
    let shared = &presenting.shared;
    // The turn without a hold, then the one woken with it, which finds the window busy.
    assert!(
        rig.until(|| shared.turns.load(Ordering::Relaxed) >= 2),
        "the thread woken with its hold"
    );
    for _ in 0..LOOKS_WAITING {
        thread::sleep(TEST_PAUSE);
    }
    assert_eq!(
        entry.made.load(Ordering::Relaxed),
        0,
        "nothing made while busy"
    );
    rig.client.hold_window_write_for_tests(window);
    rig.running(shared);
    assert_eq!(entry.made.load(Ordering::Relaxed), 1, "one surface");
    let _ = presenting.stopped();
}

/// A read of the capabilities asked while the device is not reachable is asked again without a
/// wake: the thread sleeps on, the read kept for its next natural turn. The device is made
/// unreachable for good as the test lets it go: its watcher ends with it and closes its gate. Fault seen failing: the
/// read asked again by `ask_reread`, which wakes the thread itself (the thread turns without end
/// and holds a core while the device is away).
#[test]
fn a_read_asked_while_the_device_is_away_never_spins_the_thread() {
    let mut rig = Rig::new();
    let (_, _entry, presenting) = rig.presenting_asleep();
    let shared = &presenting.shared;
    drop(rig.device.take());
    assert!(
        until_within(ASLEEP_WAIT, TEST_PAUSE, &mut || rig
            .access
            .enter()
            .is_none()),
        "the gate closed"
    );
    shared.ask_reread();
    let before = shared.turns.load(Ordering::Relaxed);
    thread::sleep(AT_REST);
    let turns = shared.turns.load(Ordering::Relaxed) - before;
    assert!(
        turns <= TURNS_AT_REST,
        "{turns} turns while the device is away"
    );
    assert!(shared.take_reread(), "the read still asked");
    let _ = presenting.stopped();
}

/// An image refused for want of news is a rest: the next one that leaves says so, and the one after
/// an image that came back does not.
#[test]
fn the_image_after_a_refusal_follows_a_rest() {
    use t3dd_frame::conductor::{ImageReport, OutputStage};

    let rig = Rig::new();
    let (entry, shared) = rig.output();
    let (_, mut stage) = rig.stage(&entry, &shared);
    shared.events.follow();
    let turn = |image: u64| t3dd_base::Nanos(image * period().0);
    let after_rest = |shared: &OutputShared| {
        core::iter::from_fn(|| shared.events.next())
            .any(|event| matches!(event, crate::ImageEvent::AfterRest { .. }))
    };
    assert!(stage.image_due(turn(1)).is_some());
    // Nothing new: the conductor launched none. The next one leaves.
    assert!(stage.image_due(turn(2)).is_some());
    shared.events.note_submitted(1);
    assert!(after_rest(&shared), "after a refusal");
    stage.image_done(
        &ImageReport {
            image: 1,
            launched: turn(2),
            returned: turn(2),
            gpu_ns: None,
            settings_applied: 0,
            failed: false,
            consumer_fault: false,
        },
        &t3dd_settings::PublishedCopies::default(),
    );
    assert!(stage.image_due(turn(3)).is_some());
    shared.events.note_submitted(2);
    assert!(!after_rest(&shared), "after an image");
}

/// The cadence of a screen is said when a display says one, never the setting that stands for it.
#[test]
fn a_cadence_of_fallback_is_no_cadence_of_a_screen() {
    let (_, shared) = Rig::new().output();
    assert_eq!(shared.screen_period(), None);
    shared.set_screen_says(true);
    assert_eq!(shared.screen_period(), Some(shared.period()));
}

/// `present.images_in_flight` and `present.acquire_timeout_periods` are taken while the output
/// runs: the stage made under one image in flight lets a second leave once two are applied, and
/// the bound of an acquisition follows. Fault seen failing: the images in flight read once, as the
/// stage is made (the second image never leaves until the module starts again).
#[test]
fn the_images_in_flight_are_taken_while_the_output_runs() {
    use t3dd_frame::conductor::OutputStage;

    let rig = Rig::new();
    let (entry, shared) = rig.output();
    let (_, mut stage) = rig.stage(&entry, &shared);
    shared.push_notice_for_tests(ImageSubmitted {
        stage: shared.stage.load(Ordering::Relaxed),
        image: FrameIndex(1),
        shown: None,
    });
    let first = t3dd_base::Nanos(period().0);
    assert!(stage.image_due(first).is_none(), "one in flight, under one");
    shared.apply(&PresentBaseSettings {
        images_in_flight: InFlightChoice::Two,
        acquire_timeout_periods: ACQUIRE_PERIODS,
        ..PresentBaseSettings::default()
    });
    let next = first.saturating_add(period());
    assert!(stage.image_due(next).is_some(), "a second, under two");
    let parts = rig.parts(&entry, &shared);
    assert_eq!(
        parts.acquire_bound(),
        NanoDuration(period().0 * u64::from(ACQUIRE_PERIODS))
    );
}

/// A refresh that finds an image in flight waits for its end, not for the next refresh: the image
/// leaves as soon as the conductor looks again, once, and the conductor is woken by the notice
/// handled. Fault seen failing: the refresh dropped (the image leaves a whole period later: half
/// the rate). Faults not posed yet: the conductor not woken; the same refresh served twice.
#[test]
fn a_refresh_held_by_an_image_in_flight_leaves_at_its_end() {
    use t3dd_frame::conductor::{OutputStage, WakeHandle};

    let rig = Rig::new();
    let (entry, shared) = rig.output();
    let (_, mut stage) = rig.stage(&entry, &shared);
    // This thread plays the conductor: a wake lets its next park return at once.
    shared.set_conductor(
        WakeHandle::of_current_thread(),
        t3dd_base::MonotonicClock::start(),
    );
    shared.push_notice_for_tests(ImageSubmitted {
        stage: shared.stage.load(Ordering::Relaxed),
        image: FrameIndex(1),
        shown: None,
    });
    let quarter = NanoDuration(period().0 / 4);
    let first = t3dd_base::Nanos(period().0);
    assert!(stage.image_due(first).is_none(), "one in flight");
    // Its notice handled, the thread of presentation wakes the conductor.
    thread::park_timeout(core::time::Duration::ZERO);
    shared.in_flight.notice_handled(None);
    shared.wake_held_stage();
    let parked = std::time::Instant::now();
    thread::park_timeout(ASLEEP_WAIT);
    assert!(parked.elapsed() < ASLEEP_WAIT, "the conductor woken");
    let at_end = first.saturating_add(quarter);
    assert!(stage.image_due(at_end).is_some(), "the refresh held leaves");
    assert!(
        stage.image_due(at_end.saturating_add(quarter)).is_none(),
        "one image per refresh"
    );
}

/// The work of an image ends at its notice, not at its return, which the conductor reads late when
/// nothing wakes it: a light image read back a whole period later is not a long one. An image whose
/// notice never left says no work. Fault not posed yet: the return taken for the end.
#[test]
fn the_work_of_an_image_ends_at_its_notice() {
    use t3dd_frame::conductor::{ImageReport, WakeHandle};

    let rig = Rig::new();
    let (_, shared) = rig.output();
    let clock = t3dd_base::MonotonicClock::start();
    shared.set_conductor(WakeHandle::of_current_thread(), clock);
    let launched = clock.now();
    shared.push_notice_for_tests(ImageSubmitted {
        stage: shared.stage.load(Ordering::Relaxed),
        image: FrameIndex(1),
        shown: None,
    });
    let submitted = clock.now();
    let report = |launched: t3dd_base::Nanos, returned: t3dd_base::Nanos| ImageReport {
        image: 1,
        launched,
        returned,
        gpu_ns: None,
        settings_applied: 0,
        failed: false,
        consumer_fault: false,
    };
    let returned = submitted.saturating_add(period());
    let work = shared
        .processor_work(&report(launched, returned))
        .unwrap_or_else(|| panic!("the work of an image whose notice left"));
    assert!(work <= submitted.0 - launched.0, "{work}");
    let after = t3dd_base::Nanos(submitted.0 + 1);
    assert_eq!(shared.processor_work(&report(after, returned)), None);
}

/// A stage made again starts the rule of `auto` from one image, and says so. Fault not posed yet:
/// what the stage before it said, kept.
#[test]
fn a_stage_made_again_starts_auto_from_one() {
    let rig = Rig::new();
    let (entry, shared) = rig.output();
    shared.say_auto_for_tests(crate::settings::InFlightReason::AutoTwoLate);
    assert_eq!(shared.in_flight_effective().0, 2);
    let (_, _stage) = rig.stage(&entry, &shared);
    assert_eq!(
        shared.in_flight_effective(),
        (1, crate::settings::InFlightReason::AutoOne)
    );
}

/// `auto` goes to two images in flight once images are late again and again, on the stage: the
/// image that waited leaves beside the one in flight. Fault seen failing: a switch at the first
/// image late. Fault not posed yet: the images in flight not given to the rule.
#[test]
fn images_late_again_and_again_take_two_images() {
    use t3dd_frame::conductor::OutputStage;

    let rig = Rig::new();
    let (entry, shared) = rig.output();
    let (_, mut stage) = rig.stage(&entry, &shared);
    shared.push_notice_for_tests(ImageSubmitted {
        stage: shared.stage.load(Ordering::Relaxed),
        image: FrameIndex(1),
        shown: None,
    });
    let rules = crate::settings::PresentInFlightSettings::default();
    let start = NanoDuration::from_millis(u64::from(rules.hysteresis_ms)).0 + period().0;
    let mut refreshes = (0..).map(|turn: u64| t3dd_base::Nanos(start + turn * period().0));
    let held = refreshes
        .by_ref()
        .take_while(|now| stage.image_due(*now).is_none())
        .count();
    // Each refresh finds the image late; the one that completes the count is served.
    assert_eq!(
        held + 1,
        usize::try_from(rules.auto_late_images).unwrap_or(0)
    );
    assert_eq!(
        shared.in_flight_effective(),
        (2, crate::settings::InFlightReason::AutoTwoLate)
    );
}

/// The images in flight are held one under the images of the layer of the surface, and a surface
/// made with fewer images than `present.images_in_flight` now asks is made again by its thread at
/// a turn without an image waiting; then the images in flight it asks are taken. Fault seen
/// failing: two images in flight taken at once on a layer of two images (an acquisition then
/// waits for the card), the surface never made again.
#[test]
fn more_images_in_flight_make_the_surface_again() {
    let rig = Rig::new();
    let (_, entry, presenting) = rig.presenting_asleep();
    let shared = &presenting.shared;
    // One image in flight first, on a layer of two: `auto` asks a layer for its most.
    let one = PresentBaseSettings {
        images_in_flight: InFlightChoice::One,
        rest_wake_ms: LONG_REST_MS,
        ..PresentBaseSettings::default()
    };
    let made = entry.made.load(Ordering::Relaxed);
    shared.apply(&one);
    rig.handoff
        .set_layer_images(one.layer_images.images(one.images_in_flight.most_images()));
    shared.wake();
    assert!(
        rig.until(|| entry.made.load(Ordering::Relaxed) == made + 1
            && shared.state() == OutputState::Running),
        "a surface of two images"
    );
    let before = entry.made.load(Ordering::Relaxed);
    let two = PresentBaseSettings {
        images_in_flight: InFlightChoice::Two,
        rest_wake_ms: LONG_REST_MS,
        ..PresentBaseSettings::default()
    };
    shared.apply(&two);
    rig.handoff
        .set_layer_images(two.layer_images.images(two.images_in_flight.most_images()));
    assert_eq!(
        shared.in_flight_limit(),
        1,
        "one under the two images of its layer"
    );
    let _asked_before = shared.take_image_asked_for_tests();
    shared.wake();
    assert!(
        rig.until(|| entry.made.load(Ordering::Relaxed) == before + 1
            && shared.state() == OutputState::Running),
        "the surface made again"
    );
    // At rest nothing else asks one: the window would show nothing.
    assert!(
        shared.take_image_asked_for_tests(),
        "an image asked for the surface made again"
    );
    assert_eq!(shared.in_flight_limit(), 2, "two, on a layer of three");
    let _ = presenting.stopped();
}

/// Off Apple, the thread of presentation makes its surface itself, from the hold the line parks,
/// presents, and ends it itself as it stops, the window kept: the main thread and the surface
/// hold the window while it presents, the main thread alone after, even while the life still
/// presents on the window (an output failed, its thread ended): no hold is parked for a thread
/// that ended. Faults seen failing: the surface made through the case of the loan as under Apple
/// (made and ended on the main thread); a hold parked again once the thread ended (two holders).
#[test]
fn off_apple_the_present_thread_makes_and_ends_its_surface() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Presenter);
    let (window, entry, presenting) = rig.presenting();
    assert_eq!(entry.made.load(Ordering::Relaxed), 1, "one surface");
    assert!(
        rig.until(|| rig.holders(window) == 2),
        "the main thread and the surface hold the window: {}",
        rig.holders(window)
    );
    let presenter = presenting.handle.thread().id();
    let _ = presenting.stopped();
    assert!(rig.surface_gone(&entry), "the surface goes");
    assert_eq!(
        entry.loan.ended_on(),
        [presenter],
        "ended on its thread of presentation"
    );
    assert!(
        rig.until(|| rig.holders(window) == 1),
        "the main thread alone holds the window kept"
    );
    assert!(rig.client.window(window).is_ok(), "the window kept");
}

/// Off Apple, a batch of the line that writes the state of the surface while the thread of
/// presentation makes it reads the holders of that moment: the hold taken from the line and the
/// clone the surface keeps, three with the main thread. Once the surface is made and the hold
/// taken let go, the next batch writes the holders again: two. Played by hand, the thread's steps
/// at the moments a loaded machine gives them. Fault seen failing: the holders written only when
/// the state changes (three for ever, `present.status` and `window.list` saying a holder that is
/// gone; the two tests of the surfaces made off Apple failed so, rarely, under load).
#[test]
fn off_apple_the_holders_are_written_again_once_the_surface_is_made() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Presenter);
    let window = rig.window();
    let entry = rig.entry(window);
    entry.presented_by(thread::current());
    let mut taken = None;
    assert!(
        rig.until(|| {
            if let crate::handoff::CaseTake::Taken(hold) = entry.take_case_and_hold() {
                taken = Some(hold);
            }
            taken.is_some()
        }),
        "the line parks a hold of the window, taken"
    );
    let taken = taken.unwrap_or_else(|| panic!("a hold"));
    // The clone the surface keeps, made while the hold taken is held.
    let surface_hold = taken.clone();
    assert!(
        rig.until(|| rig.holders(window) == 3),
        "a batch reads the holders while the surface is made: {}",
        rig.holders(window)
    );
    drop(taken);
    entry.holders_changed();
    assert!(
        rig.until(|| rig.holders(window) == 2),
        "the main thread and the surface, written again: {}",
        rig.holders(window)
    );
    drop(surface_hold);
    entry.loan.end_home(None);
    entry.presenter_ended(thread::current().id());
    assert!(
        rig.until(|| rig.holders(window) == 1),
        "the main thread alone once the case is given back"
    );
}

/// Off Apple, a thread of presentation that gives the case back alone, its window written by the
/// loop, then ends before a batch parks another hold: the next batch writes the main thread as the
/// one holder. Fault seen failing: the holders not written again as the case is given back (two for
/// ever, `window.list` saying a holder that is gone).
#[test]
fn off_apple_the_holders_are_written_again_once_the_case_alone_is_given_back() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Presenter);
    let window = rig.window();
    let entry = rig.entry(window);
    entry.presented_by(thread::current());
    assert!(
        rig.until(|| rig.holders(window) == 2),
        "the main thread and the hold parked"
    );
    // The last batch asked ends: none reads the case while it is taken.
    for _ in 0..LOOKS_WAITING {
        thread::sleep(TEST_PAUSE);
    }
    let crate::handoff::CaseTake::Taken(hold) = entry.take_case_and_hold() else {
        panic!("the hold parked, taken");
    };
    entry.presenter_ended(thread::current().id());
    entry.give_case_back(hold);
    assert!(
        rig.until(|| rig.holders(window) == 1),
        "the main thread alone: {}",
        rig.holders(window)
    );
}

/// Off Apple, a thread of presentation started after the last batch of the loop, the loop at
/// rest: the thread wakes the loop itself so that the line parks a hold of the window for it, and
/// its surface comes, nothing else waking the loop. Fault seen failing: the thread that finds no
/// hold parked and waits for a batch nobody asks (the loop asleep, no surface ever made).
#[test]
fn off_apple_a_thread_started_with_the_loop_at_rest_makes_its_surface() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Presenter);
    let window = rig.window();
    let entry = rig.handoff.entry_for_tests(window, false);
    // The wakes of the opening served: the loop at rest before a life presents on the window.
    thread::sleep(AT_REST);
    entry.present_with(Some(rig.access.clone()), None);
    let presenting = rig.present_unwoken(&entry, &PresentBaseSettings::default());
    let shared = Arc::clone(&presenting.shared);
    // Looked at without a wake of the loop: only the thread wakes it.
    assert!(
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || shared.state()
            == OutputState::Running),
        "the surface made, the output presenting: {:?}",
        shared.state()
    );
    assert_eq!(entry.made.load(Ordering::Relaxed), 1, "one surface");
    let _ = presenting.stopped();
}

/// Off Apple, a size the system gives makes the chain again on the thread of presentation, at the
/// size asked, its output with it, without a loan to the main thread. Fault seen failing: the
/// layer lent to the main thread as under Apple (the loan never served: the size never taken).
#[test]
fn off_apple_a_resize_makes_the_chain_again_on_its_thread() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Presenter);
    let (_, entry, presenting) = rig.presenting();
    rig.resize_doubled();
    let shared = Arc::clone(&presenting.shared);
    assert!(
        rig.until(|| shared.output().is_some_and(|(_, made)| made == RESIZED)),
        "the output at the size asked: {:?}",
        shared.output()
    );
    assert_eq!(shared.state(), OutputState::Running);
    assert_eq!(entry.made.load(Ordering::Relaxed), 1, "the same surface");
    assert!(entry.loan.ended_on().is_empty(), "none ended");
    let _ = presenting.stopped();
}

/// Off Apple, the closing of a window never waits for its surface: while a thread still holds
/// the surface of the window, the window is « closing » and the loop goes on serving (another
/// window opens), and a surface still there past `window.surface_release_warn_ms` is said slow;
/// once the thread gives its case back, the window is destroyed, the main thread its only holder.
/// Faults seen failing: the closing that waits for the surface on the main thread as under Apple
/// (the loop stops: the next window never opens); the closing that does not wait never watched
/// (no slow release said); the loop given no passage at the next warning (nothing waking it, the
/// slow release never said).
#[test]
fn off_apple_a_closing_never_waits_for_its_surface() {
    let rig = Rig::on(crate::handoff::SurfaceThread::Presenter);
    let window = rig.window();
    let entry = rig.entry(window);
    // A thread of presentation that holds the case and does not answer yet.
    assert!(entry.loan.take_home(), "the case held");
    rig.client
        .request_destroy(window)
        .unwrap_or_else(|error| panic!("the closing: {error}"));
    let next = rig.window();
    assert!(rig.client.window(next).is_ok(), "the next opened meanwhile");
    assert!(
        !rig.destroyed(),
        "the first still « closing » while the loop serves"
    );
    // Still held past `window.surface_release_warn_ms`: said slow, the closing going on, the
    // loop not woken by the test: the closing gives it its next passage.
    assert!(
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || rig
            .handoff
            .slow_releases
            .load(Ordering::Relaxed)
            >= 1),
        "the slow release said"
    );
    assert!(!rig.destroyed(), "still « closing »");
    entry.loan.end_home(None);
    rig.client.wake_loop();
    assert!(
        rig.until(|| rig.destroyed()),
        "destroyed once its surface went"
    );
    assert_eq!(
        rig.held_at_destruction(),
        [1],
        "the main thread its only holder"
    );
}

/// An image given to show asks the next image due as new, once: the
/// conductor launches an image only for something new, and an image a producer gives after the
/// first image of its window would never be presented.
#[test]
fn an_image_given_to_show_asks_the_next_image() {
    use t3dd_frame::conductor::OutputStage;

    let rig = Rig::new();
    let (entry, shared) = rig.output();
    let (_, mut stage) = rig.stage(&entry, &shared);
    let mut now = t3dd_base::Nanos(period().0);
    let mut redraw = |stage: &mut PresentStage| {
        now = now.saturating_add(period());
        stage
            .image_due(now)
            .unwrap_or_else(|| panic!("an image due at each refresh"))
            .redraw
    };
    assert!(!redraw(&mut stage), "nothing new before an image is given");
    let shown = rig
        .access
        .enter()
        .unwrap_or_else(|| panic!("the device"))
        .create_texture(&test_texture_desc([1, 1]), None)
        .unwrap_or_else(|error| panic!("the image shown: {error}"));
    shared.show(Some((shown, [1, 1], crate::test_support::SDR_FORMAT)));
    assert!(redraw(&mut stage), "the image given asks the next image");
    assert!(!redraw(&mut stage), "once");
    shared.show(None);
    assert!(!redraw(&mut stage), "nothing shown asks nothing");
}

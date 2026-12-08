//! The conformance suite of the loop (`docs/design/presentation.md` §3.20; 16.17 (n) (3);
//! amendment 8 points 55 and 60): what every realisation of `WindowBackend` plays, behind an
//! option the tests alone turn on, absent from a shipped game. It reads only what the contract
//! gives — `next_turn_due`, the clock of the engine, the windows of the system asked and the
//! records of the ring of the window — and, from inside the crate, the passages due the writer of
//! the tests counts.
//!
//! It holds the reference realisation (`ReferenceBackend`): a loop on the calling thread that
//! sleeps until the nearest turn asked or a wake, takes the requests at the end of each passage,
//! then reads the turn again; the windows of the system it makes are numbers, their operations
//! written down with the thread that made them (`NativeLog`).

use core::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::Thread;
use std::time::Duration;

use t3dd_base::{NanoDuration, Nanos};

use crate::backend::{
    LoopWaker, NativeWindowId, NativeWindows, PlatformEvent, PumpHost, PumpReport, WindowBackend,
    WindowError,
};
use crate::client::{PumpShared, WindowChange, WindowClient, WindowSpec};
use crate::display::{DisplayInfo, DisplayReadOutcome, DisplaySource, DisplayTable};

/// A client of a loop of the tests: `windows` slots, `requests` places, `displays` displays.
pub fn test_client(
    windows: NonZeroUsize,
    requests: NonZeroUsize,
    displays: NonZeroUsize,
) -> WindowClient {
    WindowClient {
        shared: Arc::new(PumpShared::new(windows, requests, displays)),
    }
}

/// Asks the loop of `client` to leave, as the facade does once the engine stopped.
pub fn ask_leave(client: &WindowClient) {
    client.shared.ask_leave();
}

/// Asks the loop of `client` to close every window, as the stop of the module does
/// (`module.disable window`).
pub fn ask_close_all(client: &WindowClient) {
    client.shared.ask_close_all();
}

/// What the reference realisation did with a window of the system, and on which thread.
#[derive(Clone, PartialEq, Debug)]
pub enum NativeOp {
    /// Created.
    Created(NativeWindowId),
    /// Changed.
    Changed(NativeWindowId, WindowChange),
    /// Destroyed.
    Destroyed(NativeWindowId),
}

/// The operations on the windows of the system, each with the thread that made it.
#[derive(Clone, Default)]
pub struct NativeLog(Arc<Mutex<Vec<(NativeOp, std::thread::ThreadId)>>>);

impl NativeLog {
    /// Writes `op`, made on the calling thread.
    fn write(&self, op: NativeOp) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((op, std::thread::current().id()));
    }

    /// The operations written so far.
    pub fn ops(&self) -> Vec<(NativeOp, std::thread::ThreadId)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The windows of the system of the reference realisation: numbers, and the displays given.
pub struct ReferenceNatives {
    next: u64,
    log: NativeLog,
    displays: Vec<DisplayInfo>,
}

impl ReferenceNatives {
    /// Windows written into `log`, on the displays `displays`.
    pub fn new(log: NativeLog, displays: Vec<DisplayInfo>) -> Self {
        Self {
            next: 1,
            log,
            displays,
        }
    }
}

impl NativeWindows for ReferenceNatives {
    fn create(&mut self, _spec: &WindowSpec) -> Result<NativeWindowId, WindowError> {
        let id = NativeWindowId(self.next);
        self.next += 1;
        self.log.write(NativeOp::Created(id));
        Ok(id)
    }

    fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError> {
        self.log.write(NativeOp::Changed(id, *change));
        Ok(())
    }

    fn destroy(&mut self, id: NativeWindowId) {
        self.log.write(NativeOp::Destroyed(id));
    }

    fn displays(&mut self) -> &mut dyn DisplaySource {
        self
    }
}

impl DisplaySource for ReferenceNatives {
    fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome {
        out.clear();
        for display in &self.displays {
            out.push(*display);
        }
        if self.displays.is_empty() {
            DisplayReadOutcome::NoDisplay
        } else {
            DisplayReadOutcome::Read
        }
    }

    fn notifies_changes(&self) -> bool {
        false
    }
}

/// What wakes the reference loop: an unpark of its thread, its wakes counted.
pub struct ThreadWaker {
    thread: Thread,
    wakes: AtomicU64,
}

impl LoopWaker for ThreadWaker {
    fn wake(&self) {
        self.wakes.fetch_add(1, Ordering::Relaxed);
        self.thread.unpark();
    }
}

/// An event the test hands the reference loop.
#[derive(Clone, PartialEq, Debug)]
pub enum OwnedEvent {
    /// A key.
    Key {
        /// The window.
        window: NativeWindowId,
        /// Its usage.
        code: u16,
        /// Pressed or released.
        down: bool,
        /// Written by the system itself.
        synthetic: bool,
    },
    /// A focus.
    Focus {
        /// The window.
        window: NativeWindowId,
        /// Whether it has it.
        focused: bool,
    },
}

/// The reference realisation of the loop: on the thread that made it.
pub struct ReferenceBackend {
    waker: Arc<ThreadWaker>,
    events: Receiver<OwnedEvent>,
    natives: ReferenceNatives,
    /// The passages of the loop.
    passages: Arc<AtomicU64>,
}

impl ReferenceBackend {
    /// The loop of the calling thread, its windows written into `log`, on `displays`; the sender
    /// of its events, and the count of its passages.
    pub fn new(
        log: NativeLog,
        displays: Vec<DisplayInfo>,
    ) -> (Self, Sender<OwnedEvent>, Arc<AtomicU64>) {
        let (send, events) = channel();
        let passages = Arc::new(AtomicU64::new(0));
        let backend = Self {
            waker: Arc::new(ThreadWaker {
                thread: std::thread::current(),
                wakes: AtomicU64::new(0),
            }),
            events,
            natives: ReferenceNatives::new(log, displays),
            passages: Arc::clone(&passages),
        };
        (backend, send, passages)
    }
}

impl WindowBackend for ReferenceBackend {
    fn waker(&self) -> Arc<dyn LoopWaker> {
        Arc::clone(&self.waker) as Arc<dyn LoopWaker>
    }

    fn run(mut self: Box<Self>, host: &mut dyn PumpHost) -> Result<PumpReport, WindowError> {
        let mut report = PumpReport::default();
        loop {
            self.passages.fetch_add(1, Ordering::Relaxed);
            while let Ok(event) = self.events.try_recv() {
                report.events += 1;
                let now = host.now();
                match event {
                    OwnedEvent::Key {
                        window,
                        code,
                        down,
                        synthetic,
                    } => host.on_event(
                        &PlatformEvent::Key {
                            window,
                            code,
                            down,
                            repeat: false,
                            synthetic,
                        },
                        now,
                    ),
                    OwnedEvent::Focus { window, focused } => {
                        host.on_event(&PlatformEvent::Focus { window, focused }, now);
                    }
                }
            }
            // The order of a passage: the requests, then the turn read again.
            host.take_requests(&mut self.natives);
            if host.leave_asked() {
                host.exiting(&mut self.natives);
                return Ok(report);
            }
            match host.next_turn_due() {
                Some(at) => {
                    let ahead = at.0.saturating_sub(host.now().0);
                    std::thread::park_timeout(Duration::from_nanos(ahead));
                }
                None => std::thread::park(),
            }
        }
    }
}

/// Fixed (format): the time after a turn asked within which the suite takes its passage as come,
/// past which as never come. It tells a passage that came from one that never did, without
/// measuring a delay: shorter than `TURN_GAP`, which the suite sets itself, and long beside the
/// wake of a sleeping thread.
pub const TURN_LATE_LIMIT: NanoDuration = NanoDuration(400_000_000);

/// Fixed (format): the gap between two turns the suite asks one after the other.
pub const TURN_GAP: NanoDuration = NanoDuration(500_000_000);

/// The writer of the tests: counts the passages due, and asks the next of `remaining` turns,
/// `TURN_GAP` after each, writing when each came.
#[derive(Clone, Default)]
pub struct CountingWriter {
    /// The time each passage due came at.
    pub came: Arc<Mutex<Vec<Nanos>>>,
    /// The turns still to ask after a passage due.
    pub remaining: Arc<AtomicU64>,
}

impl crate::pump::TurnWriter for CountingWriter {
    fn served(&mut self, _window: crate::client::WindowId, now: Nanos) -> Option<Nanos> {
        self.came
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(now);
        let left = self.remaining.load(Ordering::Relaxed);
        if left == 0 {
            return None;
        }
        self.remaining.store(left - 1, Ordering::Relaxed);
        Some(now.saturating_add(TURN_GAP))
    }
}

#[cfg(test)]
mod tests {
    use core::num::{NonZeroU16, NonZeroUsize};
    use core::time::Duration;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, PoisonError};

    use t3dd_base::MonotonicClock;
    use t3dd_base::Nanos;
    use t3dd_base::test_support::until_within;
    use t3dd_collections::intern;
    use t3dd_input::settings::Background;
    use t3dd_input::{
        AXIS_CODES, BUTTON_CODES, BoardShape, FocusRules, InputKind, InputRecord, InputRings,
        InputShared, ProducerKind, RecordFlags, RingSizes, StampRules,
    };
    use t3dd_module::EngineEnd;
    use t3dd_tasks::DedicatedClass;

    use super::{
        CountingWriter, NativeLog, NativeOp, ReferenceBackend, ReferenceNatives, TURN_GAP,
        TURN_LATE_LIMIT,
    };
    use crate::backend::{NativeWindowId, PlatformEvent, PumpHost};
    use crate::client::{PumpShared, WindowChange, WindowClient, WindowId, WindowMode, WindowSpec};
    use crate::pump::{
        PumpCore, PumpOutlets, PumpProducers, RunningHost, WindowPump, WindowSettings,
    };
    use crate::settings::ClosePolicy;
    use crate::window::compact;

    /// The pause between two looks of a wait of a test.
    const LOOK_PAUSE: Duration = Duration::from_millis(1);

    /// Counts the requests of the loop to stop the engine.
    #[derive(Default)]
    struct CountingEnd {
        asked: AtomicU32,
    }

    impl EngineEnd for CountingEnd {
        fn ask_stop(&self) {
            self.asked.fetch_add(1, Ordering::Relaxed);
        }

        fn stop_and_wait(&self) {
            self.asked.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn sized(count: usize) -> NonZeroUsize {
        NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN)
    }

    fn settings() -> WindowSettings {
        WindowSettings {
            pump_class: DedicatedClass::Critical,
            max: sized(4),
            request_capacity: sized(16),
            display_max: sized(2),
            read_retries: 4,
            close_policy: ClosePolicy::Stop,
            initial_size_permille: 750,
        }
    }

    fn client() -> WindowClient {
        WindowClient {
            shared: Arc::new(PumpShared::new(sized(4), sized(16), sized(2))),
        }
    }

    /// The rings of the input, and the ring of the window opened.
    fn rings() -> (InputRings, PumpProducers) {
        let sizes = RingSizes {
            records: sized(256),
            touch_points: NonZeroU16::new(4).unwrap_or(NonZeroU16::MIN),
        };
        let shared = Arc::new(InputShared::new(
            BoardShape {
                slots: NonZeroU16::new(16).unwrap_or(NonZeroU16::MIN),
                button_codes: NonZeroU16::new(BUTTON_CODES).unwrap_or(NonZeroU16::MIN),
                axes: NonZeroU16::new(AXIS_CODES).unwrap_or(NonZeroU16::MIN),
            },
            StampRules::new(false, 50),
            FocusRules {
                release: true,
                background: Background::Ignore,
            },
            sizes,
            0,
        ));
        let mut rings = InputRings::new(shared, sizes);
        let Some(ring) = rings.open_producer(ProducerKind::Window) else {
            panic!("the ring of the window opens");
        };
        (rings, PumpProducers::of_ring(ring))
    }

    /// Every record the boundary takes now.
    fn drained(rings: &mut InputRings) -> Vec<InputRecord> {
        let mut out = Vec::new();
        rings.drain(Nanos(u64::MAX), &mut |record| out.push(*record));
        out
    }

    fn spec() -> WindowSpec {
        WindowSpec {
            title: intern("test").unwrap_or_else(|_| panic!("a title interned")),
            size_px: Some([640, 480]),
            mode: WindowMode::Windowed,
            decorations: true,
            ime: false,
        }
    }

    /// A loop driven by hand, with the ring of the window.
    struct Driven {
        core: PumpCore,
        client: WindowClient,
        rings: InputRings,
        natives: ReferenceNatives,
        log: NativeLog,
        end: CountingEnd,
        clock: MonotonicClock,
        ids: Vec<WindowId>,
    }

    impl Driven {
        /// The loop, its `count` windows created.
        fn new(count: usize) -> Self {
            let client = client();
            let (rings, producers) = rings();
            let clock = MonotonicClock::start();
            let core = PumpCore::new(
                Arc::clone(&client.shared),
                producers,
                PumpOutlets::default(),
                &settings(),
                clock,
            );
            let log = NativeLog::default();
            let mut driven = Self {
                core,
                client,
                rings,
                natives: ReferenceNatives::new(log.clone(), Vec::new()),
                log,
                end: CountingEnd::default(),
                clock,
                ids: Vec::new(),
            };
            for _ in 0..count {
                let Ok(id) = driven.client.request_create(&spec()) else {
                    panic!("a window is asked");
                };
                driven.ids.push(id);
            }
            driven.turn();
            // The attaches of the devices of the window, taken.
            drained(&mut driven.rings);
            driven
        }

        fn turn(&mut self) {
            let mut host = RunningHost {
                core: &mut self.core,
                end: &self.end,
            };
            host.take_requests(&mut self.natives);
        }

        fn event(&mut self, event: &PlatformEvent<'_>) {
            let now = self.clock.now();
            let mut host = RunningHost {
                core: &mut self.core,
                end: &self.end,
            };
            host.on_event(event, now);
        }

        /// The window of the system the reference realisation gave the window `at`.
        fn native(at: usize) -> NativeWindowId {
            NativeWindowId(u64::try_from(at).unwrap_or(0) + 1)
        }

        fn key(&mut self, window: usize, code: u16, down: bool, synthetic: bool) {
            self.event(&PlatformEvent::Key {
                window: Self::native(window),
                code,
                down,
                repeat: false,
                synthetic,
            });
        }

        fn focus(&mut self, window: usize, focused: bool) {
            self.event(&PlatformEvent::Focus {
                window: Self::native(window),
                focused,
            });
        }
    }

    /// The fronts of keys in `records`: (code, down, synthetic, window).
    fn fronts(records: &[InputRecord]) -> Vec<(u16, bool, bool, u32)> {
        records
            .iter()
            .filter(|record| record.kind == InputKind::Key)
            .map(|record| {
                (
                    record.code,
                    record.pressed().unwrap_or(false),
                    record.flags.0 & RecordFlags::SYNTHETIC.0 != 0,
                    record.window,
                )
            })
            .collect()
    }

    #[test]
    fn winit_synthetic_keys_are_ignored() {
        let mut driven = Driven::new(1);
        driven.focus(0, true);
        driven.key(0, 0x04, true, true);
        driven.key(0, 0x04, false, true);
        assert!(fronts(&drained(&mut driven.rings)).is_empty());
        assert_eq!(
            driven
                .client
                .shared
                .counts
                .synthetic_keys
                .load(Ordering::Relaxed),
            2
        );
        // A key of the player passes.
        driven.key(0, 0x04, true, false);
        assert_eq!(fronts(&drained(&mut driven.rings)).len(), 1);
    }

    #[test]
    fn pump_event_path_allocates_nothing() {
        // The events of the input, a loss and a gain of the focus, and a passage without a
        // request: nothing allocated on the main thread.
        let mut driven = Driven::new(1);
        driven.focus(0, true);
        let window = Driven::native(0);
        for round in 0..4_u32 {
            let counted = allocation_counter::measure(|| {
                driven.key(0, 0x04, true, false);
                driven.key(0, 0x04, false, false);
                driven.key(0, 0x04, true, true);
                driven.event(&PlatformEvent::MouseButton {
                    window,
                    button: 0,
                    down: true,
                });
                driven.event(&PlatformEvent::Motion { delta: [1.0, -1.0] });
                driven.event(&PlatformEvent::Wheel {
                    window,
                    delta: [0.0, 1.0],
                });
                driven.event(&PlatformEvent::Text { window, text: "a" });
                driven.focus(0, false);
                driven.focus(0, true);
                driven.turn();
            });
            assert_eq!(counted.count_total, 0, "round {round}");
            drained(&mut driven.rings);
        }
    }

    #[test]
    fn focus_loss_releases_held_keys() {
        let mut driven = Driven::new(1);
        let window = compact(driven.ids[0]);
        driven.focus(0, true);
        driven.key(0, 0x04, true, false);
        driven.key(0, 0x05, true, false);
        drained(&mut driven.rings);
        driven.focus(0, false);
        let released = fronts(&drained(&mut driven.rings));
        assert_eq!(
            released,
            vec![(0x04, false, true, window), (0x05, false, true, window)]
        );
    }

    #[test]
    fn focus_order_between_two_windows_keeps_presses() {
        // The system tells the new window's gain before the old one's loss, or after: either way
        // a window keeps the focus, and a press after both is written.
        for gain_first in [true, false] {
            let mut driven = Driven::new(2);
            driven.focus(0, true);
            if gain_first {
                driven.focus(1, true);
                driven.focus(0, false);
            } else {
                driven.focus(0, false);
                driven.focus(1, true);
            }
            drained(&mut driven.rings);
            driven.key(1, 0x06, true, false);
            assert_eq!(
                fronts(&drained(&mut driven.rings)),
                vec![(0x06, true, false, compact(driven.ids[1]))],
                "gain first: {gain_first}"
            );
        }
    }

    #[test]
    fn window_conformance() {
        // At a loss of the focus: the bit of the focus written before `focus_lost`, so that the
        // releases are written and no press passes after; the releases carry the window.
        let mut driven = Driven::new(1);
        let window = compact(driven.ids[0]);
        driven.focus(0, true);
        driven.key(0, 0x07, true, false);
        driven.focus(0, false);
        driven.key(0, 0x08, true, false);
        driven.key(0, 0x07, false, false);
        let records = fronts(&drained(&mut driven.rings));
        assert_eq!(records.first(), Some(&(0x07, true, false, window)));
        assert_eq!(records.get(1), Some(&(0x07, false, true, window)));
        assert!(records.iter().all(|front| front.0 != 0x08));
        // Back with the focus, a press is written again.
        driven.focus(0, true);
        driven.key(0, 0x08, true, false);
        assert!(fronts(&drained(&mut driven.rings)).contains(&(0x08, true, false, window)));
    }

    #[test]
    fn window_visibility_requests_reach_the_system() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        for change in [
            WindowChange::Visible(false),
            WindowChange::Minimized(true),
            WindowChange::Maximized(true),
            WindowChange::Focus,
            WindowChange::Visible(true),
        ] {
            assert!(driven.client.request_change(id, &change).is_ok());
        }
        driven.turn();
        let native = Driven::native(0);
        let changes = driven
            .log
            .ops()
            .into_iter()
            .filter(|(op, _)| matches!(op, NativeOp::Changed(at, _) if *at == native))
            .count();
        assert_eq!(changes, 5);
        let Ok(view) = driven.client.window(id) else {
            panic!("the window is read");
        };
        assert!(view.visible && view.minimized && view.maximized);
    }

    #[test]
    fn stale_window_handle_refused_by_the_client() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        assert!(driven.client.request_destroy(id).is_ok());
        driven.turn();
        let refused = driven.client.request_change(id, &WindowChange::Focus);
        assert_eq!(
            refused.map_err(|error| error.code()),
            Err(crate::codes::STALE_HANDLE)
        );
    }

    /// Runs a pump with the reference realisation on a thread of its own, the main thread of the
    /// test: the thread, and the count of its passages.
    fn running(
        client: &WindowClient,
        log: NativeLog,
        writer: Option<CountingWriter>,
        clock: MonotonicClock,
    ) -> (
        std::thread::JoinHandle<bool>,
        std::thread::ThreadId,
        Arc<std::sync::atomic::AtomicU64>,
    ) {
        let (ready_send, ready) = std::sync::mpsc::channel();
        let loop_client = client.clone();
        let main = std::thread::spawn(move || {
            let (backend, _events, passages) = ReferenceBackend::new(log, Vec::new());
            let Ok(mut pump) = WindowPump::new(
                None,
                Box::new(backend),
                PumpProducers::none(),
                &loop_client,
                PumpOutlets::default(),
                &settings(),
                clock,
            ) else {
                panic!("the pump is made");
            };
            if let Some(writer) = writer {
                pump.write_turns_with(writer);
            }
            let _told = ready_send.send((std::thread::current().id(), passages));
            pump.run(&CountingEnd::default()).is_ok()
        });
        let Ok((id, passages)) = ready.recv() else {
            panic!("the loop starts");
        };
        (main, id, passages)
    }

    #[test]
    fn window_native_destroyed_on_main_thread() {
        // The destruction a client asks from another thread is made on the thread of the loop.
        let log = NativeLog::default();
        let client = client();
        let (main, main_id, _passages) =
            running(&client, log.clone(), None, MonotonicClock::start());
        let Ok(id) = client.request_create(&spec()) else {
            panic!("a window is asked");
        };
        let limit = Duration::from_nanos(TURN_LATE_LIMIT.0);
        assert!(until_within(limit, LOOK_PAUSE, &mut || {
            client.window(id).is_ok_and(|view| view.created)
        }));
        assert!(client.request_destroy(id).is_ok());
        assert!(until_within(limit, LOOK_PAUSE, &mut || client
            .window(id)
            .is_err()));
        client.shared.ask_leave();
        assert!(main.join().unwrap_or(false));
        let ops = log.ops();
        assert!(matches!(ops.last(), Some((NativeOp::Destroyed(_), thread)) if *thread == main_id));
    }

    #[test]
    fn pump_runs_no_engine_task() -> Result<(), Box<dyn std::error::Error>> {
        // The loop attaches its thread in the role `Main`, at its class, listed while it runs and
        // gone when it leaves; it never takes a task of the engine.
        let scheduler = t3dd_tasks::test_support::test_scheduler(
            &t3dd_topology::CpuTopology::given_one_level(4)?,
        )?;
        let opener = scheduler.task_opener();
        let client = client();
        let loop_client = client.clone();
        let (ready_send, ready) = std::sync::mpsc::channel();
        let main = std::thread::spawn(move || {
            let attached = opener
                .attach_main(
                    t3dd_topology::ThreadClass::Critical,
                    t3dd_tasks::CoreOccupancy::Sleeping,
                )
                .ok();
            let attached_now = attached.is_some();
            let (backend, _events, _passages) =
                ReferenceBackend::new(NativeLog::default(), Vec::new());
            let Ok(pump) = WindowPump::new(
                attached,
                Box::new(backend),
                PumpProducers::none(),
                &loop_client,
                PumpOutlets::default(),
                &settings(),
                MonotonicClock::start(),
            ) else {
                panic!("the pump is made");
            };
            let _told = ready_send.send(attached_now);
            pump.run(&CountingEnd::default()).is_ok()
        });
        assert!(ready.recv()?, "the main thread is attached");
        let is_main = |record: &t3dd_tasks::ThreadRecord| {
            record.kind == t3dd_tasks::ThreadKind::Attached(t3dd_tasks::AttachedRole::Main)
        };
        assert!(scheduler.thread_list().iter().any(is_main));
        client.shared.ask_leave();
        assert!(main.join().unwrap_or(false));
        assert!(!scheduler.thread_list().iter().any(is_main));
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_leave_asked_before_the_loop_starts_makes_it_leave_at_once() {
        let client = client();
        client.shared.ask_leave();
        let (backend, _events, passages) = ReferenceBackend::new(NativeLog::default(), Vec::new());
        let Ok(pump) = WindowPump::new(
            None,
            Box::new(backend),
            PumpProducers::none(),
            &client,
            PumpOutlets::default(),
            &settings(),
            MonotonicClock::start(),
        ) else {
            panic!("the pump is made");
        };
        assert!(pump.run(&CountingEnd::default()).is_ok());
        assert_eq!(passages.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_close_asked_stops_the_engine_under_the_policy_stop() {
        let mut driven = Driven::new(1);
        let window = Driven::native(0);
        driven.event(&PlatformEvent::CloseRequested { window });
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
        driven
            .client
            .shared
            .close_stops
            .store(false, Ordering::Relaxed);
        driven.event(&PlatformEvent::CloseRequested { window });
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
        // The stop of the module closes every window through the loop, never waiting.
        driven.client.shared.ask_close_all();
        driven.turn();
        assert!(driven.client.window(driven.ids[0]).is_err());
    }

    #[test]
    fn pump_wakes_at_the_turn_asked_and_waits_at_rest() {
        let client = client();
        let writer = CountingWriter::default();
        writer.remaining.store(3, Ordering::Relaxed);
        let came = Arc::clone(&writer.came);
        let clock = MonotonicClock::start();
        let (main, _main_id, passages) =
            running(&client, NativeLog::default(), Some(writer), clock);
        let Ok(id) = client.request_create(&spec()) else {
            panic!("a window is asked");
        };
        let first = clock.now().saturating_add(TURN_GAP);
        assert!(client.ask_turn_for_tests(id, first).is_ok());
        let span = Duration::from_nanos(TURN_GAP.0.saturating_mul(6));
        assert!(
            until_within(span, LOOK_PAUSE, &mut || {
                came.lock().unwrap_or_else(PoisonError::into_inner).len() >= 4
            }),
            "four passages due"
        );
        let times = came.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let mut asked_at = first;
        for at in &times {
            assert!(*at >= asked_at, "never before its time");
            assert!(
                at.0 - asked_at.0 <= TURN_LATE_LIMIT.0,
                "within the late limit"
            );
            asked_at = at.saturating_add(TURN_GAP);
        }
        // At rest: no time kept, no passage.
        let at_rest = passages.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_nanos(TURN_GAP.0));
        assert_eq!(passages.load(Ordering::Relaxed), at_rest);
        assert_eq!(came.lock().unwrap_or_else(PoisonError::into_inner).len(), 4);
        client.shared.ask_leave();
        assert!(main.join().unwrap_or(false));
    }
}

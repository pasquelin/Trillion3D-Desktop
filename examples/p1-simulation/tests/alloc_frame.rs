//! Criterion C-2, the guard of the whole process (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/017-core-plan-de-tests-et-de-mesures.md` §12): once warmed up, an
//! image of the example allocates nothing of the global heap, on any thread, its world playing the
//! module of the game, `demo`, whose swarm is born and ends at every step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
//! amendment 71). The counting allocator of `t3dd_alloc` is the global allocator of this program; a
//! window opens at a service of the main track and is read at the next, so that it spans a whole
//! cycle of the conductor — the step, the image, the lot of service. The services of the background
//! (the reading of the pressure, the probe of the throttling, whose verdicts change a fact) are
//! turned off by setting for this test only. A window that allocates is noted — its rank, its
//! length, its bytes, the instants of its opening and its closing on the clock of the journal —
//! without an allocation; the records written between them are read once the run ended, out of
//! every window, and named in the failure (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 35 point 9).

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use p1_simulation::world_demo;
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{Folder, Served, ask_stop, nothing_at_stop, present, run_to_its_stop, started};

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): the images run before the first window, past the start and the first image.
const WARM_UP: u32 = 120;

/// Fixed (test): the images measured, each in a window of its own.
const MEASURED: u32 = 120;

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// The images measured that allocated.
static ALLOCATING: AtomicU32 = AtomicU32::new(0);

/// The most bytes one image allocated.
static WORST: AtomicUsize = AtomicUsize::new(0);

/// The window open since the last service, and the instant it opened on the clock of the
/// journal.
static WINDOW: Mutex<Option<(AllocationWindow, t3dd_base::Nanos)>> = Mutex::new(None);

/// A window that allocated: its rank, its bytes, and the instants of its opening and of its
/// closing on the clock of the journal.
#[derive(Clone, Copy, Debug)]
struct Allocating {
    rank: u32,
    bytes: usize,
    opened: t3dd_base::Nanos,
    closed: t3dd_base::Nanos,
}

/// The windows that allocated, in places reserved before the run: noting one allocates nothing.
static NOTED: Mutex<[Option<Allocating>; MEASURED as usize]> =
    Mutex::new([None; MEASURED as usize]);

/// At each service: closes the window of the image that ends and opens the next, once warmed up;
/// asks the stop once every image is measured.
fn measure(commands: &Registry) {
    let service = SERVICES.fetch_add(1, Ordering::Relaxed);
    if service < WARM_UP {
        return;
    }
    let mut window = WINDOW.locked();
    if let Some((closed, opened)) = window.take() {
        let bytes = closed.allocated_bytes();
        if bytes > 0 {
            let rank = service - WARM_UP - 1;
            ALLOCATING.fetch_add(1, Ordering::Relaxed);
            WORST.fetch_max(bytes, Ordering::Relaxed);
            let noted = Allocating {
                rank,
                bytes,
                opened,
                closed: t3dd_journal::shared_clock().now(),
            };
            if let Some(place) = NOTED
                .locked()
                .get_mut(usize::try_from(rank).unwrap_or(usize::MAX))
            {
                *place = Some(noted);
            }
        }
    }
    if service < WARM_UP + MEASURED {
        *window = Some((
            AllocationWindow::open(&COUNTING_ALLOCATOR),
            t3dd_journal::shared_clock().now(),
        ));
    } else if service == WARM_UP + MEASURED {
        drop(window);
        ask_stop(commands);
    }
}

/// The module of the tests, which measures.
static SERVED: Served = Served(measure, nothing_at_stop);

/// Its entry.
static ENTRY: PresentModule = present(&SERVED);

/// The module of the game: births and ends at every step, what C-2 asks of the world.
static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

/// The modules of the engine of the test: the game's, then the module of the tests.
static PRESENT: [&PresentModule; 2] = [&GAME, &ENTRY];

#[test]
fn an_image_in_steady_state_allocates_nothing() {
    let folder = Folder::new();
    let (engine, commands) = started(
        &folder,
        &PRESENT,
        &[
            // A span of the movers within the warm-up: the swarm has its size before the first
            // image measured, each step then ending as many movers as it makes.
            "--set=demo.lifespan_steps=30",
            "--set=memory.pressure.poll_interval_ms=0",
            "--set=task.throttle.probe=off",
        ],
    );
    drop(commands);
    run_to_its_stop(engine);
    assert!(
        SERVICES.load(Ordering::Relaxed) > WARM_UP + MEASURED,
        "every image was measured"
    );
    let said: Vec<String> = NOTED
        .locked()
        .iter()
        .flatten()
        .map(|noted| {
            let written = records_between(noted.opened, noted.closed);
            let records = if written.is_empty() {
                String::from("no record")
            } else {
                written.join(" | ")
            };
            format!(
                "window {} of {} ns: {} bytes; {records}",
                noted.rank,
                noted.closed.0.saturating_sub(noted.opened.0),
                noted.bytes
            )
        })
        .collect();
    assert_eq!(
        ALLOCATING.load(Ordering::Relaxed),
        0,
        "images of {MEASURED} allocated, at most {} bytes in one: {said:?}",
        WORST.load(Ordering::Relaxed)
    );
}

/// The records of the journal written from `opened` to `closed`, as lines.
fn records_between(opened: t3dd_base::Nanos, closed: t3dd_base::Nanos) -> Vec<String> {
    struct Lines(Vec<String>, t3dd_base::Nanos, t3dd_base::Nanos);
    impl t3dd_journal::JournalSink for Lines {
        fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
            if entry.instant() < self.1 || entry.instant() > self.2 {
                return;
            }
            let mut line = String::new();
            let _written = entry.write_line(&mut line);
            self.0.push(line);
        }

        fn gap(&mut self, _gap: &t3dd_journal::JournalGap) {}
    }
    let mut lines = Lines(Vec::new(), opened, closed);
    t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut lines);
    lines.0
}

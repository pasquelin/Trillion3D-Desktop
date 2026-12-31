//! The output stage of trial (spec 343, point 2): the module of the game deposits it once at its
//! service, it draws at the cadence the project of the example gives `frame.output.rate_hz`, and
//! each of its images leaves the fingerprint of the movers it showed.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};

use p1_simulation::{output_stage, world_demo};
use t3dd_base::{HostKind, HostSet, Rate};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{Folder, Served, ask_stop, nothing_at_stop, present, run_to_its_stop, started};

/// The images the test waits for: a second of images at the cadence of the project.
const WANTED_IMAGES: u64 = 120;

/// The services after which the test gives up: some thirty seconds of steps at 120 a second.
const GIVE_UP_AFTER: u32 = 3_600;

/// The cadence the project of the example gives the stage.
const PROJECT_RATE: Rate = Rate::whole(120);

/// The services of the module of the tests.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// Asks the stop once the stage showed the images wanted, or once the test gives up.
fn watch(commands: &Registry) {
    let service = SERVICES.fetch_add(1, Ordering::Relaxed);
    let shown = output_stage::last_served().map_or(0, |shared| shared.images_shown());
    if shown >= WANTED_IMAGES || service >= GIVE_UP_AFTER {
        ask_stop(commands);
    }
}

static SERVED: Served = Served(watch, nothing_at_stop);

static ENTRY: PresentModule = present(&SERVED);

static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

static PRESENT: [&PresentModule; 2] = [&GAME, &ENTRY];

#[test]
fn the_game_module_deposits_the_stage_which_prints_its_images() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &[]);
    drop(commands);
    run_to_its_stop(engine);
    let shared = output_stage::last_served()
        .unwrap_or_else(|| panic!("the module of the game deposited the stage of trial"));
    assert_eq!(shared.cadence(), Some(PROJECT_RATE));
    assert!(
        shared.images_shown() >= WANTED_IMAGES,
        "the stage showed {} images",
        shared.images_shown()
    );
    assert_eq!(shared.boxes_missing(), 0);
    let mut before = None;
    let mut with_movers = 0_u64;
    let empty = t3dd_collections::ContentHasher::new().finish();
    while let Some(print) = shared.next_print() {
        if let Some(before) = before {
            assert!(print.image > before, "the fingerprints follow their images");
        }
        before = Some(print.image);
        if print.newest_step.is_some() && print.hash != empty {
            with_movers += 1;
        }
    }
    assert!(before.is_some(), "the ring kept fingerprints");
    assert!(with_movers > 0, "an image showed movers");
}

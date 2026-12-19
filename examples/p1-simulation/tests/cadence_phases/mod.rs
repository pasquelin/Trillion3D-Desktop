//! What the tests of the cadence of the output share (spec 343, point 2): phases played at the
//! services of the module of the tests, each waiting for the stage `main` to be as it wants, as
//! `frame.status` says it, then writing its value of `frame.output.rate_hz`.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use t3dd_command::Registry;

use crate::common::{answer, ask_stop};

/// Fixed (test): the services after which a test gives up.
const GIVE_UP_AFTER: u32 = 7_200;

/// Fixed (test): how many times its bound of steps pending the main track plays while a phase
/// holds, before the test concludes that the stage stays as it is.
const BOUNDS_HELD: u64 = 2;

/// What a phase waits for before it writes its value.
#[derive(Clone, Copy)]
pub enum Wanted {
    /// The stage `main` held, or held away (`false`), while the main track plays `BOUNDS_HELD`
    /// times its bound: any other sight fails the test.
    Holds(bool),
    /// The stage `main` drew an image.
    Drawing,
    /// No stage any more.
    Gone,
}

/// A phase: what it waits for, then the arguments of `setting.set` it writes, if any; the last
/// asks the stop instead.
pub type Phase = (Wanted, Option<&'static str>);

/// The phases passed.
static PHASE: AtomicU32 = AtomicU32::new(0);

/// The steps played when the phase that holds began; `u64::MAX` before.
static HELD_FROM: AtomicU64 = AtomicU64::new(u64::MAX);

/// Whether a phase that holds saw the stage otherwise.
static BROKEN: AtomicBool = AtomicBool::new(false);

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// What `frame.status` says: the steps played by the main track, its bound of steps pending, and
/// the images of the stage `main` (`None` without a stage).
fn status(commands: &Registry) -> Option<(u64, u64, Option<u64>)> {
    let status = answer(commands, "frame.status", "{}")?;
    let track = &status["result"]["tracks"][0];
    let played = track["steps_played"].as_str()?.parse().ok()?;
    let bound = track["max_pending_ticks"].as_u64()?;
    let images = status["result"]["outputs"]
        .as_array()?
        .iter()
        .find(|output| output["name"] == "main")
        .and_then(|output| output["images"].as_str()?.parse().ok());
    Some((played, bound, images))
}

/// At each service: once the stage is as the phase of `phases` wants, writes its value.
pub fn play(commands: &Registry, phases: &[Phase]) {
    if SERVICES.fetch_add(1, Ordering::Relaxed) >= GIVE_UP_AFTER {
        return ask_stop(commands);
    }
    let phase = PHASE.load(Ordering::Relaxed);
    let Some(&(wanted, write)) = phases.get(usize::try_from(phase).unwrap_or(usize::MAX)) else {
        // The stop is asked: the services before it change nothing.
        return;
    };
    let Some((played, bound, images)) = status(commands) else {
        return;
    };
    let reached = match wanted {
        Wanted::Holds(present) => {
            if images.is_some() != present {
                BROKEN.store(true, Ordering::Relaxed);
            }
            let from = match HELD_FROM.load(Ordering::Relaxed) {
                u64::MAX => {
                    HELD_FROM.store(played, Ordering::Relaxed);
                    played
                }
                from => from,
            };
            played >= from.saturating_add(bound.saturating_mul(BOUNDS_HELD))
        }
        Wanted::Drawing => images.is_some_and(|images| images > 0),
        Wanted::Gone => images.is_none(),
    };
    if !reached {
        return;
    }
    HELD_FROM.store(u64::MAX, Ordering::Relaxed);
    PHASE.store(phase + 1, Ordering::Relaxed);
    if usize::try_from(phase + 1).is_ok_and(|next| next == phases.len()) {
        return ask_stop(commands);
    }
    // Played at the next boundary: the answer is not waited for.
    if let Some(write) = write {
        let _answer = answer(commands, "setting.set", write);
    }
}

/// Fails unless every phase of `phases` passed and none that holds saw the stage otherwise.
pub fn assert_played(phases: &[Phase]) {
    assert!(
        !BROKEN.load(Ordering::Relaxed),
        "a phase that holds saw the stage otherwise"
    );
    assert_eq!(
        PHASE.load(Ordering::Relaxed),
        u32::try_from(phases.len()).unwrap_or(u32::MAX),
        "every phase passed"
    );
}

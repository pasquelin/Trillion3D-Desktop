//! What the tests of the crate and its programs of tests share, and nothing the crate ships:
//! declared by `lib.rs` under `cfg(any(test, all(feature = "test-support", debug_assertions)))`
//! (docs/regles/07-conventions-rust.md): the declaration of a family of the tests, a stage
//! drawn only when the system asks it, a lot of steps a test plays on its own thread, and a stage
//! never due (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md
//! A47); for the tests of the crate alone, the one channel of a fresh registry they
//! publish into.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use t3dd_alloc::declare_account;
use t3dd_base::{FrameIndex, NameKey, Nanos, Rate, TickIndex, TrackId};
use t3dd_ecs::World;
use t3dd_settings::PublishedCopies;

use crate::clock::{RateAnchor, SimStep};
use crate::conductor::{
    FrameSettings, ImageInput, ImageReport, ImageRequest, LotKind, OutputId, OutputRedraw,
    OutputStage, TrackLot, WakeHandle,
};
use crate::ring::{FrameRing, FrameSlot, RingOrder};
use crate::step::TrackBoundary;

#[cfg(test)]
use crate::publish::{ChannelRegistry, PublishChannel};

use crate::family::{
    FAMILY_BUDGET_DEFAULT_PERMILLE, Families, FamilyCadence, FamilyPasses, SystemFamily,
};
use crate::track::{DatedQueue, FrameError};

/// Fixed (test): the steps a second of the track of [`step_lot`].
const STEPS_PER_SECOND: u32 = 120;
/// Fixed (test): the places of the mailbox of the lot of [`step_lot`].
const MAILBOX_SLOTS: usize = 8;
/// Fixed (test): the steps the slot of the lot of [`step_lot`] holds.
const SLOT_STEPS: usize = 64;
/// Fixed (test): the slots of the ring the reserves of [`publishing_lot`] follow.
const RING_SLOTS: usize = 3;

/// The lot of steps of the track of the tests in `world`, at 120 steps a second, with a slot,
/// and the dated queue the conductor gives a lot of steps: the queue of the track, reserved at
/// its birth to the room of its list of returns. A test plays it on its own thread, where the
/// allocations are counted, on a scheduler without workers.
#[must_use]
pub fn step_lot(world: World) -> TrackLot {
    let rate = Rate::whole(STEPS_PER_SECOND);
    let track = TrackId::MAIN;
    let mut lot = TrackLot::new(
        track,
        world,
        TrackBoundary::new(FrameSettings::default().track_clock),
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        MAILBOX_SLOTS,
    );
    lot.queue = DatedQueue::with_capacity(lot.returns.free());
    lot.slot = Some(FrameSlot::new(track, SLOT_STEPS));
    lot
}

/// The input of the image `number` of the stage `stage`, its place then its generation, as the
/// conductor gives it to the graph of the image: with neither slot nor consumer.
#[must_use]
pub fn image_input((output, generation): (OutputId, u32), number: FrameIndex) -> Box<ImageInput> {
    let account = declare_account("frame.tests.image_input")
        .unwrap_or_else(|error| panic!("the account: {error:?}"));
    let room = (0, 0, (account, 0));
    let mut input = ImageInput::new(output, PublishedCopies::default(), MAILBOX_SLOTS, room);
    input.generation = generation;
    input.image = number;
    Box::new(input)
}

/// The lot of [`step_lot`], the reserves of its publication following a ring, as at the launch of
/// each lot.
///
/// # Errors
///
/// What the ring refuses.
pub fn publishing_lot(world: World) -> Result<TrackLot, FrameError> {
    let mut lot = step_lot(world);
    let steps = lot.slot.as_ref().map_or(0, FrameSlot::capacity);
    let order = RingOrder::new(0, 0);
    let mut ring = FrameRing::new(TrackId::MAIN, RING_SLOTS, steps, order)?;
    lot.reserves.follow_ring(&mut ring);
    Ok(lot)
}

/// Arms `lot` for `ticks` steps from `first`, as the conductor does at a launch.
pub fn arm(lot: &mut TrackLot, first: TickIndex, ticks: u32) {
    lot.prepare(LotKind::Step, true);
    lot.plan.first = first;
    lot.plan.ticks = ticks;
    if let Some(slot) = lot.slot.as_mut() {
        slot.restart(first);
    }
}

/// The wake handle of the calling thread, which raises `woken` before it unparks the thread: a
/// test that parks on it tells a wake of the handle from a park that ends without a cause.
pub fn flagged_wake_handle(woken: Arc<AtomicBool>) -> WakeHandle {
    WakeHandle::of_flagged_thread(woken)
}

/// Declares in `families` the family `name` of the tests, of `cadence` and `passes`, its budget by
/// default that of a family of `module`: the declaration the tests of the crate and its programs
/// of tests make, written once.
///
/// # Errors
///
/// As [`Families::declare`].
pub fn declare_test_family(
    families: &mut Families,
    module: t3dd_base::ModuleName,
    name: NameKey,
    cadence: FamilyCadence,
    passes: Option<FamilyPasses>,
) -> Result<(), FrameError> {
    families.declare(SystemFamily {
        name,
        cadence,
        default_budget: t3dd_settings::key_default!(module, FAMILY_BUDGET_DEFAULT_PERMILLE),
        passes,
    })
}

/// A stage of the tests drawn only when the system asks it, as a window redrawn on demand or an
/// editor at rest: it keeps its own mark of a request, as a stage of presentation does, and
/// counts the requests it receives. The one stage on demand of the tests of the crate and of the
/// crates that draw on the conductor
/// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md A47).
#[derive(Default)]
pub struct OnDemandStage {
    /// Whether the system asked an image not drawn yet.
    pending: bool,
    /// The requests of the system received.
    calls: Arc<AtomicU64>,
}

impl OnDemandStage {
    /// A stage nothing asked yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The count of the requests of the system the stage received, shared with the test.
    pub fn calls(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.calls)
    }
}

impl OutputStage for OnDemandStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        core::mem::take(&mut self.pending).then_some(ImageRequest {
            redraw: true,
            ..ImageRequest::at(now)
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        // Due at once while asked; otherwise only on news.
        self.pending.then_some(Nanos(0))
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}

    fn system_image_requested(&mut self) {
        self.pending = true;
        self.calls.fetch_add(1, Ordering::AcqRel);
    }
}

/// A stage of the tests never due, which draws by the rule it is given: what the tests that add,
/// remove and count stages add, an image never in the way. The one stage never due of the tests
/// of the crate (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md
/// A47).
pub struct NeverDueStage(pub OutputRedraw);

impl OutputStage for NeverDueStage {
    fn image_due(&mut self, _: Nanos) -> Option<ImageRequest> {
        None
    }

    fn next_due(&self) -> Option<Nanos> {
        None
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}

    fn redraw(&self) -> OutputRedraw {
        self.0
    }
}

/// The only channel of `u32` of a fresh registry, under the account `account`: the channel the
/// tests of the crate publish into, written once.
///
/// # Panics
///
/// When the account or the channel is refused: a test that cannot start.
#[cfg(test)]
#[must_use]
pub fn test_channel(account: &'static str) -> PublishChannel<u32> {
    // Not `t3dd_base::test_support::name_key`: an option of the tests turns on no other; a key
    // refused fails the build.
    const NAME: NameKey = match NameKey::new("test_channel") {
        Ok(name) => name,
        Err(_) => panic!("the key of the channel of the tests"),
    };
    let account = t3dd_alloc::declare_account(account)
        .unwrap_or_else(|error| panic!("an account: {error:?}"));
    ChannelRegistry::new(1)
        .declare::<u32>(NAME, t3dd_base::ModuleName("frame_test"), account)
        .unwrap_or_else(|error| panic!("a channel: {error:?}"))
}

//! What the tests of the crate and its programs of tests share, and nothing the crate ships:
//! declared by `lib.rs` under `cfg(any(test, all(feature = "test-support", debug_assertions)))`
//! (docs/regles/07-conventions-rust.md): the declaration of a family of the tests, a stage
//! drawn only when the system asks it, and a stage never due (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 47); for the
//! tests of the crate alone, the one channel of a fresh registry they publish into.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use t3dd_base::{NameKey, Nanos, Rate};
use t3dd_settings::PublishedCopies;

use crate::conductor::{ImageReport, ImageRequest, OutputRedraw, OutputStage, WakeHandle};

#[cfg(test)]
use crate::publish::{ChannelRegistry, PublishChannel};

use crate::family::{
    FAMILY_BUDGET_DEFAULT_PERMILLE, Families, FamilyCadence, FamilyPasses, SystemFamily,
};
use crate::track::FrameError;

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
/// crates that draw on the conductor (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 47).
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
/// of the crate (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 47).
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

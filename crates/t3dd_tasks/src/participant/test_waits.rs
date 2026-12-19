//! The waits of the tests of the scheduler, written once: those of the tests of this crate, and
//! the holds the aids shared with other crates give a worker (`005-ordonnanceur-de-taches/amendements/062-le-demarrage-rend-la-main-apres-la-premiere-prise.md`).
//! Under `cfg(any(test, all(feature = "test-support", debug_assertions)))`: no shipped build
//! holds them (docs/regles/07-conventions-rust.md).

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;

use crate::test_support::TEST_POLL;

/// Fixed (test): the bound of last resort of a hold of a worker (`wait_let_go`): the bound of a
/// whole test, `t3dd_base::test_support::TEST_RUN_LIMIT`, written here: under the option
/// `test-support` alone, which `wait_let_go` serves, the aids of `t3dd_base` are not there. Above
/// every wait of the test, so that a hold never lets go by itself before the test saw what it
/// must (`001-socle-du-moteur-et-reglages/amendements/069-les-aides-d-essai-restantes-ecrites-une-fois-nom-de-la-piste.md` point 2).
const HOLD_LIMIT: Duration = Duration::from_secs(120);

// The bound stays the value of `t3dd_base`: checked where its aids are there.
#[cfg(test)]
const _: () = assert!(HOLD_LIMIT.as_nanos() == t3dd_base::test_support::TEST_RUN_LIMIT.as_nanos());

/// The one wait of the tests of the crate: until `done`, `TEST_POLL` between two looks — the test
/// leaves the cores to what it waits for — at most `TEST_WAIT_LIMIT`: whether it came. Under
/// `cfg(test)` alone, where the `[dev-dependencies]` turn on the aids of `t3dd_base`: the option
/// `test-support` turns on nothing (docs/regles/07-conventions-rust.md).
#[cfg(test)]
pub(crate) fn until(mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_WAIT_LIMIT,
        TEST_POLL,
        &mut done,
    )
}

/// Holds the calling worker while `hold`, given by the thread that started its scheduler, is
/// set — never once its scheduler stops (`stopping`), so that a test that panics before it lets
/// the worker go never holds the stop. The test raises it by a guard (`Lift::holding`), which
/// lowers it as it falls. A hold never let go ends at the bound of a whole test (`HOLD_LIMIT`,
/// `TEST_POLL` between two looks): the worker then goes on, without a panic — it runs outside
/// every frontier —, and the test that forgot it fails on what it reads. Its own loop: under the
/// option `test-support` alone, the aids of `t3dd_base` (`held_while`) are not there.
pub(crate) fn wait_let_go(hold: Option<&AtomicBool>, stopping: &AtomicBool) {
    let Some(hold) = hold else {
        return;
    };
    let began = std::time::Instant::now();
    while hold.load(Ordering::Acquire)
        && !stopping.load(Ordering::Acquire)
        && began.elapsed() < HOLD_LIMIT
    {
        std::thread::sleep(TEST_POLL);
    }
}

/// The workers occupied by `occupant` that stay and are parked: past the last look of their
/// sleep, which a bit in the mask of the sleepers does not say — the bit is posed before that
/// look, which may still find work and take it.
#[cfg(test)]
pub(crate) fn parked_of(
    scheduler: &crate::Scheduler,
    occupant: crate::participant::Occupant,
) -> u32 {
    let shared = &scheduler.shared;
    let parked = shared.slots[..shared.worker_places]
        .iter()
        .filter(|slot| {
            slot.occupant() == occupant
                && !slot.state.departure_asked()
                && slot.state.parked.load(Ordering::Acquire)
        })
        .count();
    t3dd_base::saturated_u32(parked)
}

/// Every worker occupied by `occupant` that stays is parked.
#[cfg(test)]
pub(crate) fn staying_parked(
    scheduler: &crate::Scheduler,
    occupant: crate::participant::Occupant,
) -> bool {
    parked_of(scheduler, occupant) == scheduler.shared.occupants_staying(occupant)
}

/// Every worker of service of `scheduler` is asleep: its bit posed, and parked.
#[cfg(test)]
pub(crate) fn service_asleep(scheduler: &crate::Scheduler) -> bool {
    let shared = &scheduler.shared;
    let service = crate::participant::Occupant::ServiceWorker;
    shared.sleep.sleepers[crate::participant::Family::Service.rank()].count()
        == shared.occupants_staying(service)
        && staying_parked(scheduler, service)
}

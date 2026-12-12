//! What the programs of the publication, the interpolation and the cadence share: the track of
//! their slots, the account of their buffers, the clock of a step, the record of an entity the
//! processor interpolates, and the close of a step whose display sets published records.

use t3dd_alloc::{FrameBuffer, MemoryAccount, declare_account};
use t3dd_base::TickIndex;
use t3dd_frame::clock::{SimClock, SimInstant};
use t3dd_frame::publish::{TransformRecord, flags};
use t3dd_frame::ring::FrameSlot;
use t3dd_math::{Quat, Vec3, WorldPosition};

/// The track of the tests, read by every case.
pub use t3dd_base::test_support::TEST_TRACK as TRACK;

/// The account of the buffers of the tests.
pub fn account() -> MemoryAccount {
    declare_account("test.frame.l4").unwrap_or_else(|_| panic!("an account"))
}

/// The clock of step `tick`, the steps of `step_ns` nanoseconds of simulated time.
pub fn step_clock(tick: u64, step_ns: u64) -> SimClock {
    SimClock {
        tick: TickIndex(tick),
        start: SimInstant(tick * step_ns),
        end: SimInstant((tick + 1) * step_ns),
    }
}

/// The record of entity `instance` at `position`, turned by `rotation`, in the set the
/// processor interpolates, with the flags `extra` besides.
pub fn member_record(
    instance: u32,
    extra: u32,
    position: [f64; 3],
    rotation: Quat,
) -> TransformRecord {
    TransformRecord::new(
        instance,
        flags::CPU_MEMBER | extra,
        WorldPosition::from_array(position),
        rotation,
        Vec3::ONE,
    )
}

/// Closes the step of `clock` in `slot`, its display sets having published `records`, written
/// in `case` then exchanged against the lane of the slot.
pub fn close_step(
    slot: &mut FrameSlot,
    case: &mut FrameBuffer<TransformRecord>,
    clock: SimClock,
    records: impl IntoIterator<Item = TransformRecord>,
) {
    case.recycle();
    for record in records {
        case.push(record);
    }
    slot.publication_mut().sets_mut().exchange(case);
    assert!(slot.close_tick(clock).is_ok(), "the slot holds its steps");
}

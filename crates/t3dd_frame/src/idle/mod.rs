//! Sleep and wake of a track: what the closing of a step says of its sleep, the systems that
//! keep a track awake, a deadline asked in simulated time, the jump over the steps a track
//! slept through, and the wake of the engine's log armed while the loop rests.
//!
//! Written by the lot frame-L5 (`docs/design/frame.md` §3.10, amendments 3 and 8 point 12).
//!
//! - **A step that changed nothing ends the play.** At the last step of a lot, the closing
//!   node asks the write summary of the world whether the step wrote; the track falls asleep
//!   when it did not, no system that keeps it awake is present, nothing waits in its mailbox,
//!   and `frame.idle.sleep` is on. A dated entry still to apply sets the step it sleeps until.
//! - **Sleeping costs nothing.** An asleep track launches no lot; the conductor sleeps on its
//!   deadline or without one. Skipping the steps up to a deadline is playing them: none of
//!   them would have changed anything. The step number jumps and the simulated time moves on
//!   as if they were played, the real anchor kept; a sleep without a deadline takes a new
//!   anchor at its wake, as a pause does.
//! - **Nothing is lost at rest.** When no lot is in flight and no track plays, the loop arms
//!   the wake of the log before it sleeps: the first record written into an empty ring wakes
//!   it, and a record written while it arms is either seen by the arming or wakes it.
//! - **`frame.idle.verify`** plays the steps the sleep would skip, and says each one that
//!   wrote: an activation declared wrong shows there.

mod deadline;
mod decide;
mod rest;
mod wake;

pub use deadline::tick_after_duration;
pub(crate) use decide::{AwakeSystems, SleepRule};
pub(crate) use rest::Rest;
pub use rest::{JOURNAL_DRAIN, RestArming, arm_at_rest};
pub(crate) use wake::{due_to_wake, wake_track};

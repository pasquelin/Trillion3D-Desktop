//! Sleep and wake of a track: what the closing of a step says of its sleep, the systems that
//! keep a track awake, the jump over the steps a track slept through, and the wake of the
//! engine's log armed while the loop rests.
//!
//! `docs/design/frame.md` §3.10, amendments 3, 8 point 12 and 13 point 92.
//!
//! - **A step that changed nothing ends the play.** At the last step of a lot, the closing
//!   node asks the write summary of the world whether the step wrote; the track falls asleep
//!   when it did not, no system that keeps it awake is present, nothing waits in its mailbox,
//!   and `frame.idle.sleep` is on. A dated entry still to apply sets the step it sleeps until.
//! - **Sleeping costs nothing.** An asleep track launches no lot; the conductor sleeps on its
//!   deadline or without one. Skipping the steps up to a deadline is playing them: none of
//!   them would have changed anything. The step number jumps and the simulated time moves on
//!   as if they were played, the real anchor kept, with a deadline or without one: a sleep
//!   never changes the time of the game in real time.
//! - **Only where the jump is written.** A track falls asleep in `realtime` and
//!   `as_fast_as_possible` at a fixed step; in `lockstep`, `external` and at a variable step it
//!   stays awake, the sleeps it asked counted; a change of mode wakes an asleep track first.
//! - **Nothing is lost at rest.** When no lot is in flight and no track is awake, the loop
//!   arms the wake of the log before it sleeps: the first record written into an empty ring wakes
//!   it, and a record written while it arms is either seen by the arming or wakes it.
//! - **`frame.idle.verify`** plays the steps the sleep would skip, and says each one that
//!   wrote: an activation declared wrong shows there.
//! - **A system called back keeps its track awake.** The closing node does not read the
//!   deadline a system asks for (`WakeAt`): such a system keeps its track awake while its
//!   module is present, so that no call back is ever missed and no track sleeps past one.

mod decide;
mod rest;
mod wake;

pub(crate) use decide::{AwakeSystems, SleepRule};
pub(crate) use rest::Rest;
pub use rest::{RestArming, arm_at_rest, drains_refused};
pub use wake::jumps_slept_steps;
pub(crate) use wake::{due_to_wake, wake_to_pause, wake_track};

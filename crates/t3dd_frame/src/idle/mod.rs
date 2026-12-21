//! Sleep and wake of a track: what the closing of a step says of its sleep, the systems that
//! keep a track awake, the jump over the steps a track slept through, and the wake of the
//! engine's log armed while the loop rests.
//!
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7 node 10, §3.10.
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
//! - **In every mode of the clock.** `realtime` and `as_fast_as_possible` jump to the step
//!   slept until; under an external source the beats are followed as the track sleeps; in
//!   `lockstep` the steps of each turn not played are skipped at its image; at a variable step
//!   the sleep lasts until the next image of the phase master. A change of mode wakes an asleep
//!   track first.
//! - **Nothing is lost at rest.** When no lot is in flight and no track is awake, the loop
//!   arms the wake of the log before it sleeps: the first record written into an empty ring wakes
//!   it, and a record written while it arms is either seen by the arming or wakes it.
//! - **A system called back sleeps with its track.** The closing node reads the deadlines the
//!   systems asked for (`WakeAt`, `World::next_deadline`): the track sleeps until the earliest
//!   of them and of its next dated entry, and wakes on time for it.
//! - **The rest is each conductor's**: the process rests while none of its conductors plays.
//! - **`frame.idle.verify`** plays the steps the sleep would skip, and says each one that
//!   wrote with the systems that wrote there (`World::writers_in`), by the names of the nodes
//!   kept at the assembly, or, when none wrote, with each cause (`World::unnamed_writes_in`):
//!   the structure, an event, a resource of an exclusive node. An activation declared wrong
//!   shows there.

mod decide;
mod rest;
mod wake;

pub(crate) use decide::{AWAKE_NAMES_SAID, AwakeBy, AwakeSystems, ImagesWanted, SleepRule};
pub(crate) use rest::Rest;
pub use rest::{RestArming, arm_at_rest, at_rest, drains_refused, rest_turns};
pub(crate) use wake::{
    due_to_wake, skip_turn, sleeps_until, source_wakes, wake_to_pause, wake_track,
    wakes_with_images,
};

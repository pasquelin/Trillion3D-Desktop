//! A track put to sleep by hand, as its closing node would put it, which the tests of the
//! sleep and of the rest share. Included by the programs that use it, beside `l2_common`.

use t3dd_base::{TickIndex, TrackId};
use t3dd_frame::clock::TrackClock;
use t3dd_frame::track::TrackState;

use crate::l2_common::Rig;

/// Puts `track` asleep from its next step, until `until` if given: gives its clock.
pub fn put_to_sleep(rig: &mut Rig, track: TrackId, until: Option<TickIndex>) -> TrackClock {
    match rig.conductor.tracks_mut().get_mut(track) {
        Some(sim) => {
            sim.state = TrackState::Asleep {
                since: sim.clock.next_tick(),
                until,
            };
            sim.clock
        }
        None => panic!("no track {track}"),
    }
}

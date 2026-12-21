//! The trim of the world at node S5 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8):
//! asked by the demand of the lot of service, and only then. What the world still gives back
//! after a lot is read by trimming it again from the test, never from the journal.

use t3dd_alloc::TrimScope;
use t3dd_base::TrackId;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::step::StepSystem;

use super::trial::{Mark, SECOND, add_served_track, service_graph};
use crate::l2_common::trim::{leave_room, still_given_back};
use crate::l2_common::{Rig, TrimOnce, service_lots, wait_for, within};

/// The size of the test: the entities made then destroyed, so that the world keeps emptied
/// chunks well past its spare ones.
const ENTITIES: u64 = 100_000;

/// Makes then destroys `ENTITIES` entities in the world of `track`, at home: chunks emptied,
/// which the world keeps until it is trimmed.
fn empty_chunks(rig: &mut Rig, track: TrackId) {
    leave_room(&mut rig.home_lot(track).world, ENTITIES, |value| Mark {
        value,
    });
}

/// What the world of `track` still gives back when the test trims it.
fn given_back_now(rig: &mut Rig, track: TrackId) -> u64 {
    still_given_back(&mut rig.home_lot(track).world, TrimScope::All)
}

#[test]
fn world_trimmed_only_when_the_demand_asks_it() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let service = service_graph(&rig, ServiceTemplate::track());
        let (track, _) = add_served_track(
            &mut rig,
            "l3.trim",
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        let start = rig.conductor.time();
        // A lot of service without the trim, played: the world keeps its room.
        empty_chunks(&mut rig, track);
        let before = service_lots(&rig, track);
        rig.ask_service(track);
        rig.settle(start);
        assert_eq!(service_lots(&rig, track), before + 1);
        assert!(given_back_now(&mut rig, track) > 0);
        // A lot of service with the trim: the world gave its room back, nothing is left.
        empty_chunks(&mut rig, track);
        let mut facade = TrimOnce { track: Some(track) };
        wait_for("the lot of the trim came back", || {
            if let Err(error) = rig.conductor.cycle(&rig.scheduler, &mut facade, start) {
                panic!("a cycle failed: {error}");
            }
            facade.track.is_none() && rig.conductor.in_flight() == 0
        });
        assert_eq!(service_lots(&rig, track), before + 2);
        assert_eq!(given_back_now(&mut rig, track), 0);
    });
}

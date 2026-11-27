//! The trim of the world at node S5 (`docs/design/frame.md` §3.8, amendment 12 point 70 (b)):
//! asked by the demand of the lot of service, and only then. What the world still gives back
//! after a lot is read by trimming it again from the test, never from the journal.

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::TrackId;
use t3dd_ecs::{Component, ReflectedValues};
use t3dd_frame::conductor::{FrameSettings, LotKind, ServiceBundle, ServiceDemand, ServiceSource};
use t3dd_frame::service::ServiceTemplate;

use super::trial::{Mark, SECOND, add_served_track, core, service_graph};
use crate::l2_common::{Rig, wait_for, within};

/// The size of the test: the entities made then destroyed, so that the world keeps emptied
/// chunks well past its spare ones.
const ENTITIES: u64 = 100_000;

/// A facade that asks the trim of `track` once.
struct TrimOnce {
    track: Option<TrackId>,
}

impl ServiceSource for TrimOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if self.track == Some(track) {
            ServiceDemand::TRIM
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        if demand.contains(ServiceDemand::TRIM) {
            self.track = None;
        }
        ServiceBundle {
            track,
            demand,
            load: None,
        }
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}

/// Makes then destroys `ENTITIES` entities in the world of `track`, at home: chunks emptied,
/// which the world keeps until it is trimmed.
fn leave_room(rig: &mut Rig, track: TrackId) {
    let Some(lot) = rig.conductor.track_lot(track) else {
        panic!("the track is home");
    };
    let world = &mut lot.world;
    let mut made = Vec::new();
    for value in 0..ENTITIES {
        match world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark { value })])) {
            Ok(entity) => made.push(entity),
            Err(error) => panic!("an entity: {error}"),
        }
    }
    for entity in made {
        assert!(world.destroy_now(entity).is_ok());
    }
}

/// What the world of `track` still gives back when the test trims it.
fn still_given_back(rig: &mut Rig, track: TrackId) -> u64 {
    let Some(lot) = rig.conductor.track_lot(track) else {
        panic!("the track is home");
    };
    let mut report = TrimReport::new();
    assert!(lot.world.trim(TrimScope::All, &mut report).is_ok());
    report.total_bytes()
}

/// The lots of service `track` played.
fn service_lots(rig: &Rig, track: TrackId) -> u64 {
    rig.conductor
        .track_lots(track)
        .map_or(0, |(lots, _)| lots[LotKind::Service.rank()])
}

#[test]
fn world_trimmed_only_when_the_demand_asks_it() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let service = service_graph(&rig, ServiceTemplate::track());
        let (track, _) = add_served_track(&mut rig, "l3.trim", &[core(&SECOND)], false, service);
        let start = rig.conductor.time();
        // A lot of service without the trim, played: the world keeps its room.
        leave_room(&mut rig, track);
        let before = service_lots(&rig, track);
        rig.ask_service(track);
        rig.settle(start);
        assert_eq!(service_lots(&rig, track), before + 1);
        assert!(still_given_back(&mut rig, track) > 0);
        // A lot of service with the trim: the world gave its room back, nothing is left.
        leave_room(&mut rig, track);
        let mut facade = TrimOnce { track: Some(track) };
        wait_for("the lot of the trim came back", || {
            if let Err(error) = rig.conductor.cycle(&rig.scheduler, &mut facade, start) {
                panic!("a cycle failed: {error}");
            }
            facade.track.is_none() && rig.conductor.in_flight() == 0
        });
        assert_eq!(service_lots(&rig, track), before + 2);
        assert_eq!(still_given_back(&mut rig, track), 0);
    });
}

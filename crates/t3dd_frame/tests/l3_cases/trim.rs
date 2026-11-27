//! The trim of the world at node S5 (`docs/design/frame.md` §3.8, amendment 12 point 70 (b)):
//! asked by the demand of the lot of service, and only then.

use t3dd_base::TrackId;
use t3dd_ecs::{Component, ReflectedValues};
use t3dd_frame::conductor::{FrameSettings, ServiceBundle, ServiceDemand, ServiceSource};
use t3dd_frame::service::ServiceTemplate;

use super::trial::{Mark, SECOND, add_served_track, core};
use crate::l2_common::{Rig, wait_for, within};

/// Fixed (structure): the entities made then destroyed, so that the world keeps emptied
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

/// The bytes each line of the trim of a world says it gave back, after the record `after`.
struct Trimmed(Vec<u64>);

impl t3dd_journal::JournalSink for Trimmed {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok()
            && let Some(rest) = message.strip_prefix("frame.service_trimmed: the world gave back ")
            && let Some(bytes) = rest.split(' ').next().and_then(|text| text.parse().ok())
        {
            self.0.push(bytes);
        }
    }

    fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
}

/// The lines of the trim of a world after the record `after`, once what was written is
/// drained into the history.
fn trimmed_after(after: u64) -> Vec<u64> {
    let filter = t3dd_journal::JournalFilter {
        channel: Some("frame"),
        ..t3dd_journal::JournalFilter::ALL
    };
    let _ = t3dd_journal::drain();
    let mut found = Trimmed(Vec::new());
    let _ = t3dd_journal::read_after(after, &filter, &mut found);
    found.0
}

/// The last record of the journal so far.
fn journal_mark() -> u64 {
    struct Last(u64);
    impl t3dd_journal::JournalSink for Last {
        fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
            self.0 = self.0.max(entry.sequence());
        }

        fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
    }
    let _ = t3dd_journal::drain();
    let mut last = Last(0);
    let _ = t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut last);
    last.0
}

#[test]
fn world_trimmed_only_when_the_demand_asks_it() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let service = match ServiceTemplate::track().bound(&rig.scheduler) {
            Ok(graph) => graph,
            Err(error) => panic!("the graph of service: {error}"),
        };
        let (track, _) = add_served_track(&mut rig, "l3.trim", &[core(&SECOND)], false, service);
        // Chunks emptied, which the world keeps until it is trimmed.
        let Some(lot) = rig.conductor.track_lot(track) else {
            panic!("the track is home");
        };
        let mut made = Vec::new();
        for value in 0..ENTITIES {
            match lot
                .world
                .create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark { value })]))
            {
                Ok(entity) => made.push(entity),
                Err(error) => panic!("an entity: {error}"),
            }
        }
        for entity in made {
            assert!(lot.world.destroy_now(entity).is_ok());
        }
        let mark = journal_mark();
        let start = rig.conductor.time();
        // A lot of service without the trim: the world keeps its chunks.
        rig.ask_service(track);
        rig.settle(start);
        // A lot of service with the trim.
        let mut facade = TrimOnce { track: Some(track) };
        wait_for("the lot of the trim came back", || {
            if let Err(error) = rig.conductor.cycle(&rig.scheduler, &mut facade, start) {
                panic!("a cycle failed: {error}");
            }
            facade.track.is_none() && rig.conductor.in_flight() == 0
        });
        wait_for("the trim is in the journal", || {
            !trimmed_after(mark).is_empty()
        });
        // One trim only, the one asked, and it gave the chunks back: had the lot without the
        // trim trimmed, there would be two lines, the second with nothing left to give.
        let lines = trimmed_after(mark);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines.iter().all(|&bytes| bytes > 0), "{lines:?}");
    });
}

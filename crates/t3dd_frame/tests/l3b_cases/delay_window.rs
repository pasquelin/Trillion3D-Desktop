//! The window of the delays reloaded while the loop runs
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PC.11): a new `frame.interpolation.delay_window_ticks` waits for the reload `delay_window`; the
//! conductor says it reloaded, the copies of each stage take the value, and the stage that feeds
//! consumers reserves its ring of the delays anew between two images.

use core::num::NonZeroU32;

use t3dd_base::ModuleName;
use t3dd_base::test_support::name_key;
use t3dd_frame::conductor::{ConsumerLease, ConsumerState, OutputId};
use t3dd_frame::publish::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, SlotConsumer,
    SlotFeed,
};
use t3dd_frame::settings::FrameInterpolationSettings;
use t3dd_settings::{Address, SettingValue};
use t3dd_tasks::ExclusiveOutcome;

use super::clock::running_at;
use super::commands::project_write;
use super::home_settings::home_settings;
use super::service::{served, two_tracks_of};
use crate::l2_common::{Rig, TestStage, graph_of, image, within};

/// The setting of the tests.
const WINDOW: &str = FrameInterpolationSettings::DELAY_WINDOW_TICKS_NAME;

/// The windows written in turn.
const WINDOWS: [(u64, u32); 2] = [(1, 64), (2, 32)];

/// The stage of the tests.
const STAGE: &str = "window_stage";

/// A consumer that looks at nothing.
struct Blind {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
}

impl SlotConsumer for Blind {
    fn wants(&self) -> &ConsumerWants {
        &self.wants
    }

    fn reserve(&mut self) -> &mut ConsumerReserve {
        &mut self.reserve
    }

    fn receive(&mut self, feed: &SlotFeed<'_>) {
        let _ = self.reserve.release_through(feed.image);
    }
}

/// Adds the stage of the tests and inscribes a consumer on it.
fn stage_with_consumer(rig: &mut Rig) -> (OutputId, ConsumerLease) {
    let start = rig.conductor.time();
    let graph = graph_of(&rig.scheduler, "window.image", |_, input| {
        let image = image(input);
        image.apply_settings();
        let instant = image.place_image();
        let _ = image.feed_consumers(instant);
        Ok(ExclusiveOutcome::Finish)
    });
    let (output, generation) = rig
        .try_add_stage(name_key(STAGE), TestStage::new(graph, 120, start))
        .unwrap_or_else(|error| panic!("the stage was not added: {error}"));
    let wants = ConsumerWants {
        key: ConsumerKey(name_key("window_scene")),
        module: ModuleName("window_test"),
        tracks: ConsumerTracks::All,
        placements: true,
        channels: ChannelRanks::new(),
    };
    let two = NonZeroU32::MIN.saturating_add(1);
    let reserve =
        ConsumerReserve::new(&wants, two, two).unwrap_or_else(|error| panic!("a reserve: {error}"));
    let consumer = Box::new(Blind { wants, reserve });
    let board = rig.conductor.output_board();
    let Ok(lease) = board.add_consumer(output, generation, consumer) else {
        panic!("the board takes the consumer");
    };
    (output, lease)
}

/// The window the ring of the delays of `output` is reserved for.
fn reserved(rig: &mut Rig, output: OutputId) -> Option<u32> {
    rig.conductor.image_input(output)?.delay_window_ticks()
}

/// A window written in the project while the loop runs, then another, runs at a lot of service
/// after, and the ring of the stage is reserved for it.
#[test]
fn a_window_written_while_the_loop_runs_reserves_the_ring_anew() {
    within(|| {
        let sets = [("frame", FrameInterpolationSettings::DECL)];
        let (mut rig, main, _) = two_tracks_of(&sets, |_| {}, None);
        let (output, mut lease) = stage_with_consumer(&mut rig);
        let start = rig.conductor.time();
        served(&mut rig, &[main], start, 0..8);
        assert_eq!(lease.state(), ConsumerState::Added);
        assert_eq!(
            reserved(&mut rig, output),
            Some(FrameInterpolationSettings::DELAY_WINDOW_TICKS_DEFAULT)
        );
        let mut played = 8;
        for (made, window) in WINDOWS {
            let service = home_settings(&mut rig);
            let entry = project_write(
                service.registry().decl_index(),
                WINDOW,
                SettingValue::Unsigned(u64::from(window)),
                made,
            );
            assert!(service.push(entry).is_ok());
            served(&mut rig, &[main], start, played..played + 16);
            played += 16;
            assert_eq!(
                running_at(&mut rig, Address::Output(name_key(STAGE)), WINDOW),
                Some(SettingValue::Unsigned(u64::from(window))),
                "{window}: the value runs"
            );
            assert_eq!(
                reserved(&mut rig, output),
                Some(window),
                "{window}: the ring is reserved for it"
            );
        }
    });
}

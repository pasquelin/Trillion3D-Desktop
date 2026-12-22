//! What the images show where the steps do not follow the real time
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A21.42): as fast as possible, in lockstep, by an external source, each image shows the end of
//! the newest step it received, however far the simulated time is from the real one.

use core::sync::atomic::Ordering;
use core::time::Duration;

use t3dd_base::NanoDuration;
use t3dd_frame::clock::ClockMode;
use t3dd_frame::conductor::{FrameSettings, OutputRedraw};
use t3dd_frame::step::StepSystem;

use super::l2_common::source::{external, lockstep, pose_source};
use super::l2_common::{self, wait_for, within};
use super::{GLIDE, Shape, add_stage_at, deposit, rig_playing, scene_under};

/// Fixed (test): the images a second of the stage, far more than the steps: a mode that does not
/// follow the real time leaves it at once.
const IMAGES_HZ: u32 = 1_000;

/// Fixed (test): the simulated nanoseconds between two images.
const IMAGE_NS: u64 = 1_000_000;

/// Fixed (test): the images of a run at least; it goes on until more than a quarter as many
/// received newer steps.
const IMAGES: u64 = 24;

/// Fixed (test): the steps of a run in lockstep at each image.
const SUBSTEPS: u32 = 2;

/// Fixed (test): how often the source looks at the beats it may give; the test counts them.
const BEAT: Duration = Duration::from_micros(100);

/// Plays `IMAGES` images at least of a loop under `settings`, one beat of a source before each when
/// `driven`: each image that received a step shows the end of the newest one, whole.
fn images_show_the_newest_step(settings: &FrameSettings, driven: bool) {
    let (world, _, _) = scene_under(&l2_common::facts::test_rules(), 0, 1);
    let glides = [StepSystem::core(&GLIDE)];
    let (mut rig, _, start) = rig_playing(settings, &glides, world, false);
    let source = driven.then(|| pose_source(&mut rig, BEAT, 0));
    let (output, generation, probe) = add_stage_at(
        &mut rig,
        ("consumers_view", IMAGES_HZ),
        true,
        OutputRedraw::Continuous,
        start,
    );
    let consumer = deposit(&rig, output, generation, Shape::of("scene"));
    let mut newest = None;
    let mut moved = 0;
    // A step may still be out as an image leaves, however slow the machine: more images then.
    let mut image = 0;
    while image < IMAGES || moved <= IMAGES / 4 {
        image += 1;
        if let Some(source) = &source {
            source.limit.store(image, Ordering::Release);
            wait_for("a beat", || source.given.load(Ordering::Acquire) >= image);
        }
        let at = start.saturating_add(NanoDuration(image * IMAGE_NS));
        let made = probe.images.load(Ordering::Acquire);
        wait_for("an image", || {
            rig.cycle(at);
            probe.images.load(Ordering::Acquire) > made
        });
        // Held whole by the consumer while it receives: an instant and its steps go together.
        let seen = consumer.seen();
        let step = seen.poses.values().next_back().map(|&(clock, _)| clock);
        if let (Some(instant), Some(step)) = (seen.instants.last(), step) {
            assert_eq!(
                (instant.tau, instant.fraction),
                (step.end, 1.0),
                "image {image} shows the step {}",
                step.tick.0
            );
            moved += u64::from(newest.replace(step.tick) != Some(step.tick));
        }
    }
}

#[test]
fn as_fast_as_possible_shows_the_newest_step() {
    within(|| {
        let settings = FrameSettings {
            clock_mode: ClockMode::AsFastAsPossible,
            ..FrameSettings::default()
        };
        images_show_the_newest_step(&settings, false);
    });
}

#[test]
fn lockstep_shows_the_newest_step() {
    within(|| images_show_the_newest_step(&lockstep(SUBSTEPS), false));
}

#[test]
fn an_external_source_shows_the_newest_step() {
    within(|| images_show_the_newest_step(&external(), true));
}

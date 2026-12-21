//! The interpolation on the processor (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9, §3.16, §12): what
//! it shows against a truth computed from every state of every step, with steps without a
//! move, bursts of steps in one slot, jumps, far positions and turns; an exact instant between
//! two steps, the instants of a shutter, and the refusal of an instant not kept; and no
//! allocation once its columns and its queue have their size.

mod l4_common;

use t3dd_alloc::{FrameBuffer, declare_account};
use t3dd_base::test_support::Draws;
use t3dd_base::test_support::allocations_of;
use t3dd_base::{TickIndex, TrackId};
use t3dd_frame::clock::SimInstant;
use t3dd_frame::interp::{
    CpuInterpolation, DisplayInstant, InterpolatedTransform, InterpolationMode, codes,
};
use t3dd_frame::publish::{TransformRecord, flags};
use t3dd_frame::ring::FrameSlot;
use t3dd_frame::settings::FrameInterpolationSettings;
use t3dd_math::{Quat, Vec3, WorldPosition};

use l4_common::{account, close_step, member_record, step_clock};

/// The duration of a step, in nanoseconds of simulated time.
const STEP: u64 = 8_000_000;

/// The steps a slot holds at most.
const SLOT_STEPS: usize = 8;

/// A slot of the steps `first ..` whose display sets published `steps[i]` at step
/// `first + i`.
fn slot_of(first: u64, steps: &[Vec<TransformRecord>]) -> FrameSlot {
    slot_holding(SLOT_STEPS, first, steps)
}

/// A slot as `slot_of` makes it, of a track whose `frame.pipeline.max_pending_ticks` is `most`.
fn slot_holding(most: usize, first: u64, steps: &[Vec<TransformRecord>]) -> FrameSlot {
    let mut slot = FrameSlot::new(TrackId::MAIN, most);
    slot.restart(TickIndex(first));
    let mut case = FrameBuffer::new(account(), 0);
    for (at, records) in steps.iter().enumerate() {
        close_step(
            &mut slot,
            &mut case,
            step_clock(first + at as u64, STEP),
            records.iter().copied(),
        );
    }
    slot
}

/// The states of the entities of a test at the end of each step, and whether each jumped.
struct Truth {
    /// `positions[k][e]`: the position of entity `e` at the end of step `k`.
    positions: Vec<Vec<[f64; 3]>>,
    /// `jumps[k][e]`: whether entity `e` jumped at step `k`.
    jumps: Vec<Vec<bool>>,
}

impl Truth {
    /// `steps` steps of `entities` entities that move one step in three at random, rest
    /// between, and jump now and then: positions of a few quarters of a metre, which the two
    /// `f32` of a record carry exactly.
    fn drawn(draw: &mut Draws, steps: usize, entities: usize) -> Self {
        let mut positions = vec![
            (0..entities)
                .map(|entity| [entity as f64, 0.0, 0.0])
                .collect(),
        ];
        let mut jumps = vec![vec![false; entities]];
        for _ in 1..steps {
            let mut now: Vec<[f64; 3]> = positions.last().cloned().unwrap_or_default();
            let mut jumped = vec![false; entities];
            for (position, jumped) in now.iter_mut().zip(&mut jumped) {
                match draw.below(9) {
                    0..=2 => {
                        position[0] += draw.below(8) as f64 * 0.25;
                        position[1] -= draw.below(4) as f64 * 0.5;
                    }
                    3 if draw.below(4) == 0 => {
                        position[2] += 100.0;
                        *jumped = true;
                    }
                    _ => {}
                }
            }
            positions.push(now);
            jumps.push(jumped);
        }
        Self { positions, jumps }
    }

    /// What step `k` publishes: the entities whose position changed, and every one at the
    /// first step, which enter the set.
    fn published(&self, k: usize) -> Vec<TransformRecord> {
        let entities = self.positions[k].len();
        (0..entities)
            .filter(|&entity| k == 0 || self.positions[k][entity] != self.positions[k - 1][entity])
            .map(|entity| {
                let mut extra = 0;
                if k == 0 {
                    extra |= flags::CPU_IN;
                }
                if self.jumps[k][entity] {
                    extra |= flags::TELEPORT;
                }
                member_record(
                    entity as u32,
                    extra,
                    self.positions[k][entity],
                    Quat::IDENTITY,
                )
            })
            .collect()
    }

    /// The position of `entity` at `tau`, the first `published` steps published, in the step
    /// `k` that holds it (the last published at the end of it): the straight line from its
    /// state at the end of step `k − 1` to its state at the end of step `k`; its state at the
    /// end of `k` all along a step where it jumped.
    fn at(&self, entity: usize, tau: u64, published: usize) -> [f64; 3] {
        let k = ((tau / STEP) as usize).min(published - 1);
        let end = self.positions[k][entity];
        if k == 0 || self.jumps[k][entity] {
            return end;
        }
        let start = self.positions[k - 1][entity];
        if start == end {
            return end;
        }
        let alpha = (tau - k as u64 * STEP) as f64 / STEP as f64;
        core::array::from_fn(|axis| start[axis] + (end[axis] - start[axis]) * alpha)
    }
}

/// The positions of `out`, by instance.
fn by_instance(out: &[InterpolatedTransform], entities: usize) -> Vec<[f64; 3]> {
    let mut seen = vec![[f64::NAN; 3]; entities];
    for transform in out {
        seen[transform.instance as usize] = transform.position.to_array();
    }
    seen
}

/// Steps published while no image is sampled (a stage hidden): what is queued stays within a
/// bound, whatever time passes, and the image sampled after shows the truth of the last step.
#[test]
fn steps_without_an_image_never_pile_up() {
    const STEPS: usize = 20_000;
    const ENTITIES: usize = 2;
    let mut draw = Draws::new(0x16);
    let truth = Truth::drawn(&mut draw, STEPS, ENTITIES);
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), ENTITIES, SLOT_STEPS);
    let mut late = 0;
    for first in (0..STEPS).step_by(SLOT_STEPS) {
        let last = (first + SLOT_STEPS).min(STEPS);
        let steps: Vec<_> = (first..last).map(|k| truth.published(k)).collect();
        let slot = slot_of(first as u64, &steps);
        let allocated = allocations_of!(|| interpolation.apply(&slot));
        if first > STEPS / 2 {
            late += allocated;
        }
    }
    assert_eq!(late, 0, "no room more once bounded");
    let mut out = FrameBuffer::new(account(), ENTITIES);
    let end = DisplayInstant {
        tau: SimInstant(STEPS as u64 * STEP),
        fraction: 0.0,
    };
    interpolation.sample(end, InterpolationMode::Interpolate, &mut out);
    for (entity, position) in by_instance(&out, ENTITIES).iter().enumerate() {
        assert_eq!(*position, truth.at(entity, end.tau.0, STEPS));
    }
}

/// Without an image, the steps queued stay within the `frame.pipeline.max_pending_ticks` of the
/// track, not the highest the setting allows; the setting changed in play, lowered then raised,
/// moves the bound with the first slot that says it, and the images after are exact.
#[test]
fn the_queue_without_an_image_follows_the_steps_pending_in_force() {
    const ENTITIES: usize = 2;
    const STEPS: usize = 96;
    let mut draw = Draws::new(0x17);
    let truth = Truth::drawn(&mut draw, STEPS, ENTITIES);
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), ENTITIES, SLOT_STEPS);
    let mut first = 0;
    for most in [SLOT_STEPS, 2, SLOT_STEPS + 4] {
        for _ in 0..STEPS / 3 {
            let steps = [truth.published(first)];
            interpolation.apply(&slot_holding(most, first as u64, &steps));
            first += 1;
        }
        // From the start of the step last applied to the end of the newest queued.
        let kept = interpolation.kept().map(|(from, to)| to.0 - from.0);
        assert_eq!(kept, Some((most as u64 + 1) * STEP), "{most} steps pending");
    }
    // The oldest instant an image may still ask is exact.
    let tau = (first - SLOT_STEPS - 4) as u64 * STEP;
    let mut out = FrameBuffer::new(account(), ENTITIES);
    let at = DisplayInstant {
        tau: SimInstant(tau),
        fraction: 0.0,
    };
    interpolation.sample(at, InterpolationMode::Interpolate, &mut out);
    for (entity, position) in by_instance(&out, ENTITIES).iter().enumerate() {
        assert_eq!(*position, truth.at(entity, tau, first));
    }
}

#[test]
fn interpolation_matches_the_computed_truth() {
    const STEPS: usize = 400;
    const ENTITIES: usize = 24;
    let mut draw = Draws::new(0x14);
    let truth = Truth::drawn(&mut draw, STEPS, ENTITIES);
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), ENTITIES, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), ENTITIES);
    let mut published = 0_usize;
    let mut tau = 0_u64;
    let mut images = 0;
    while published < STEPS {
        // A lot of one to three steps, published in one slot.
        let lot = (1 + draw.below(3)).min(STEPS - published);
        let steps: Vec<_> = (published..published + lot)
            .map(|k| truth.published(k))
            .collect();
        interpolation.apply(&slot_of(published as u64, &steps));
        published += lot;
        // A few images, at instants that never pass what is published.
        for _ in 0..draw.below(4) {
            let newest_end = published as u64 * STEP;
            tau = (tau + draw.within(0, STEP - 1)).min(newest_end);
            let at = DisplayInstant {
                tau: SimInstant(tau),
                fraction: 0.0,
            };
            interpolation.sample(at, InterpolationMode::Interpolate, &mut out);
            let seen = by_instance(&out, ENTITIES);
            for (entity, position) in seen.iter().enumerate() {
                assert_eq!(
                    *position,
                    truth.at(entity, tau, published),
                    "entity {entity} at {tau} ns"
                );
            }
            images += 1;
        }
    }
    assert!(images > STEPS / 2, "the images cover the steps: {images}");
    assert_eq!(interpolation.starved(), 0);
    assert_eq!(interpolation.members(), ENTITIES);
}

#[test]
fn interpolation_never_slides_a_jump() {
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), 1, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), 1);
    let steps = [
        vec![member_record(0, flags::CPU_IN, [0.0; 3], Quat::IDENTITY)],
        vec![member_record(
            0,
            flags::TELEPORT,
            [50.0, 0.0, 0.0],
            Quat::IDENTITY,
        )],
        vec![member_record(0, 0, [52.0, 0.0, 0.0], Quat::IDENTITY)],
    ];
    interpolation.apply(&slot_of(0, &steps));
    let at = |tau| DisplayInstant {
        tau: SimInstant(tau),
        fraction: 0.0,
    };
    // In the step of the jump, the entity is where it jumped to, not on its way there.
    interpolation.sample(
        at(STEP + STEP / 4),
        InterpolationMode::Interpolate,
        &mut out,
    );
    assert_eq!(by_instance(&out, 1)[0], [50.0, 0.0, 0.0]);
    // In the step after, it slides from there.
    interpolation.sample(
        at(2 * STEP + STEP / 2),
        InterpolationMode::Interpolate,
        &mut out,
    );
    assert_eq!(by_instance(&out, 1)[0], [51.0, 0.0, 0.0]);
    // A move past the distance that cuts is taken for a jump.
    interpolation.set_snap_distance(10.0);
    interpolation.apply(&slot_of(
        3,
        &[vec![member_record(0, 0, [80.0, 0.0, 0.0], Quat::IDENTITY)]],
    ));
    interpolation.sample(
        at(3 * STEP + STEP / 2),
        InterpolationMode::Interpolate,
        &mut out,
    );
    assert_eq!(by_instance(&out, 1)[0], [80.0, 0.0, 0.0]);
}

#[test]
fn interpolation_keeps_far_positions_to_the_millimetre() {
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), 1, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), 1);
    let far = 1.0e7;
    let from = [far + 0.123_456, -far, far * 0.5 + 0.000_7];
    let to = [far + 1.623_456, -far + 0.75, far * 0.5 - 0.250_3];
    interpolation.apply(&slot_of(
        0,
        &[
            vec![member_record(0, flags::CPU_IN, from, Quat::IDENTITY)],
            vec![member_record(0, 0, to, Quat::IDENTITY)],
        ],
    ));
    interpolation.sample(
        DisplayInstant {
            tau: SimInstant(STEP + STEP / 2),
            fraction: 0.5,
        },
        InterpolationMode::Interpolate,
        &mut out,
    );
    let seen = by_instance(&out, 1)[0];
    for axis in 0..3 {
        let truth = from[axis] + (to[axis] - from[axis]) * 0.5;
        assert!(
            (seen[axis] - truth).abs() <= 1.0e-3,
            "axis {axis}: {} against {truth}",
            seen[axis]
        );
    }
}

#[test]
fn interpolation_turns_within_half_a_degree() {
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), 1, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), 1);
    let turn = 30.0_f32.to_radians();
    let angles = [0.0, turn, 2.0 * turn, 2.5 * turn];
    let steps: Vec<_> = angles
        .iter()
        .enumerate()
        .map(|(k, &angle)| {
            let extra = if k == 0 { flags::CPU_IN } else { 0 };
            vec![member_record(
                0,
                extra,
                [0.0; 3],
                Quat::from_axis_angle(Vec3::Z, angle),
            )]
        })
        .collect();
    interpolation.apply(&slot_of(0, &steps));
    let mut worst = 0.0_f64;
    for k in 1..angles.len() {
        for part in 0..=16_u64 {
            let tau = k as u64 * STEP + STEP * part / 16;
            interpolation.sample(
                DisplayInstant {
                    tau: SimInstant(tau.min(angles.len() as u64 * STEP)),
                    fraction: 0.0,
                },
                InterpolationMode::Interpolate,
                &mut out,
            );
            let Some(shown) = out.first() else {
                panic!("the entity is shown");
            };
            let alpha = part as f32 / 16.0;
            let truth_angle = angles[k - 1] + (angles[k] - angles[k - 1]) * alpha;
            let truth = Quat::from_axis_angle(Vec3::Z, truth_angle);
            let cosine = f64::from(shown.rotation.dot(truth).abs()).min(1.0);
            worst = worst.max(2.0 * cosine.acos().to_degrees());
        }
    }
    assert!(worst <= 0.5, "the worst error of the turn: {worst}°");
}

/// A slot from step 0 of two steps: member 0 shown at the origin, then moved to 4 on x.
fn two_step_slot() -> FrameSlot {
    slot_of(
        0,
        &[
            vec![member_record(0, flags::CPU_IN, [0.0; 3], Quat::IDENTITY)],
            vec![member_record(0, 0, [4.0, 0.0, 0.0], Quat::IDENTITY)],
        ],
    )
}

#[test]
fn interpolation_counts_an_image_past_the_steps_and_extrapolates_one_step() {
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), 1, SLOT_STEPS);
    interpolation.set_extrapolate_max_ticks(1);
    let mut out = FrameBuffer::new(account(), 1);
    interpolation.apply(&two_step_slot());
    let past = DisplayInstant {
        tau: SimInstant(2 * STEP + STEP / 2),
        fraction: 1.0,
    };
    // Interpolating, the image keeps the last state and is counted.
    interpolation.sample(past, InterpolationMode::Interpolate, &mut out);
    assert_eq!(by_instance(&out, 1)[0], [4.0, 0.0, 0.0]);
    assert_eq!(interpolation.starved(), 1);
    // Extrapolating, it goes on along the last step, at most one step past its end.
    interpolation.sample(past, InterpolationMode::Extrapolate, &mut out);
    assert_eq!(by_instance(&out, 1)[0], [6.0, 0.0, 0.0]);
    let far_past = DisplayInstant {
        tau: SimInstant(6 * STEP),
        fraction: 1.0,
    };
    interpolation.sample(far_past, InterpolationMode::Extrapolate, &mut out);
    assert_eq!(by_instance(&out, 1)[0], [8.0, 0.0, 0.0]);
    // The latest state, without delay.
    interpolation.sample(far_past, InterpolationMode::Latest, &mut out);
    assert_eq!(by_instance(&out, 1)[0], [4.0, 0.0, 0.0]);
    // Made without the setting: the steps its declaration gives by default, never none.
    let mut fresh = CpuInterpolation::new(TrackId::MAIN, account(), 1, SLOT_STEPS);
    fresh.apply(&two_step_slot());
    fresh.sample(far_past, InterpolationMode::Extrapolate, &mut out);
    let ahead = f64::from(FrameInterpolationSettings::EXTRAPOLATE_MAX_TICKS_DEFAULT);
    assert_eq!(
        by_instance(&out, 1)[0],
        [4.0 * (1.0 + ahead).min(5.0), 0.0, 0.0]
    );
}

#[test]
fn interpolation_shows_the_last_state_as_published() {
    // A turn and a move whose slide, taken to its end, would not give back the bits of the
    // last state.
    let turned = Quat::from_axis_angle(
        Vec3::from_array([0.267_261_24, 0.534_522_5, 0.801_783_7]),
        1.234,
    );
    let first = member_record(0, flags::CPU_IN, [0.1, 0.2, 0.3], Quat::IDENTITY);
    let last = member_record(0, 0, [0.7, -1.9, 2.3], turned);
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), 1, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), 1);
    interpolation.apply(&slot_of(0, &[vec![first], vec![last]]));
    let published = InterpolatedTransform {
        instance: 0,
        position: last.position(),
        rotation: last.rotation(),
        scale: last.scale(),
    };
    // The last state itself, copied: in the modes that show it, and at the end of its step.
    for (mode, tau) in [
        (InterpolationMode::Latest, SimInstant(STEP)),
        (InterpolationMode::FollowSim, SimInstant(STEP)),
        (InterpolationMode::Interpolate, SimInstant(2 * STEP)),
    ] {
        let at = DisplayInstant { tau, fraction: 1.0 };
        interpolation.sample(at, mode, &mut out);
        assert_eq!(out.first(), Some(&published), "{mode:?}");
    }
}

#[test]
fn interpolation_queues_only_its_set_and_counts_its_queue() {
    let account = declare_account("test.frame.l4.queue").unwrap_or_else(|_| panic!("an account"));
    let reserved = || account.stats().reserved_bytes;
    let before = reserved();
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account, 1, 1);
    let made = reserved() - before;
    let record_bytes = size_of::<TransformRecord>() as u64;
    assert!(made >= record_bytes, "its queue is counted: {made}");
    // A step whose display sets hold one record of the set it follows and many of the set
    // presented late alone: only the first is queued, and the queue does not grow.
    let late = (1..=64).map(|instance| {
        TransformRecord::new(
            instance,
            flags::LATE_MEMBER | flags::LATE_IN,
            WorldPosition::ORIGIN,
            Quat::IDENTITY,
            Vec3::ONE,
        )
    });
    let mixed: Vec<TransformRecord> =
        core::iter::once(member_record(0, flags::CPU_IN, [0.0; 3], Quat::IDENTITY))
            .chain(late)
            .collect();
    interpolation.apply(&slot_of(0, &[mixed]));
    assert_eq!(reserved() - before, made);
    // Many records of its set: the queue grows, and its account with it; all given back when
    // it falls.
    let own: Vec<TransformRecord> = (0..64)
        .map(|instance| member_record(instance, flags::CPU_IN, [0.0; 3], Quat::IDENTITY))
        .collect();
    interpolation.apply(&slot_of(1, &[own]));
    assert!(reserved() - before >= made + 63 * record_bytes);
    drop(interpolation);
    assert_eq!(reserved(), before);
}

#[test]
fn interpolation_follows_the_set_in_and_out() {
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), 2, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), 2);
    let steps = [
        vec![
            member_record(0, flags::CPU_IN, [0.0; 3], Quat::IDENTITY),
            member_record(1, flags::CPU_IN, [1.0; 3], Quat::IDENTITY),
        ],
        // Entity 1 leaves the set; a record of the late set alone is not followed.
        vec![TransformRecord::new(
            1,
            flags::CPU_OUT | flags::LATE_MEMBER,
            WorldPosition::ORIGIN,
            Quat::IDENTITY,
            Vec3::ONE,
        )],
        // Entity 0 is gone; entity 2 enters and takes the place left.
        vec![
            TransformRecord::new(
                0,
                flags::VANISHED,
                WorldPosition::ORIGIN,
                Quat::IDENTITY,
                Vec3::ONE,
            ),
            member_record(2, flags::CPU_IN, [2.0; 3], Quat::IDENTITY),
        ],
    ];
    interpolation.apply(&slot_of(0, &steps));
    let at = |k: u64| DisplayInstant {
        tau: SimInstant(k * STEP + 1),
        fraction: 0.0,
    };
    interpolation.sample(at(0), InterpolationMode::Interpolate, &mut out);
    assert_eq!(interpolation.members(), 2);
    interpolation.sample(at(1), InterpolationMode::Interpolate, &mut out);
    assert_eq!(
        out.iter().map(|shown| shown.instance).collect::<Vec<_>>(),
        [0]
    );
    interpolation.sample(at(2), InterpolationMode::Interpolate, &mut out);
    assert_eq!(
        out.iter().map(|shown| shown.instance).collect::<Vec<_>>(),
        [2]
    );
    // A slot of another track is not read.
    let mut other = FrameSlot::new(TrackId::from_raw(1), SLOT_STEPS);
    other.restart(TickIndex(3));
    interpolation.apply(&other);
    assert_eq!(
        interpolation.kept().map(|(_, last)| last),
        Some(SimInstant(3 * STEP))
    );
}

#[test]
fn sample_at_instant_is_exact_between_steps() {
    const STEPS: usize = 12;
    const ENTITIES: usize = 6;
    let mut draw = Draws::new(0x5a);
    let truth = Truth::drawn(&mut draw, STEPS, ENTITIES);
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), ENTITIES, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), ENTITIES);
    let steps: Vec<_> = (0..6).map(|k| truth.published(k)).collect();
    interpolation.apply(&slot_of(0, &steps));
    // Instants inside steps, on the end of a step, at the start of the first.
    for tau in [
        0,
        STEP / 3,
        2 * STEP,
        2 * STEP + 1,
        3 * STEP + STEP / 2,
        6 * STEP,
    ] {
        assert!(interpolation.sample_at(SimInstant(tau), &mut out).is_ok());
        let seen = by_instance(&out, ENTITIES);
        for (entity, position) in seen.iter().enumerate() {
            assert_eq!(
                *position,
                truth.at(entity, tau, 6),
                "entity {entity} at {tau} ns"
            );
        }
    }
    // Past the newest published, and before the step last applied: refused, never guessed.
    let Err(past) = interpolation.sample_at(SimInstant(6 * STEP + 1), &mut out) else {
        panic!("an instant past the steps published is refused");
    };
    assert_eq!(past.code, codes::INSTANT_NOT_KEPT);
    let Err(passed) = interpolation.sample_at(SimInstant(STEP), &mut out) else {
        panic!("an instant before the step last applied is refused");
    };
    assert_eq!(passed.code, codes::INSTANT_NOT_KEPT);
}

#[test]
fn shutter_instants_use_kept_steps() {
    // Frame by frame, four steps per image: the shutter of an image takes four instants
    // across its steps, each between two states kept.
    const PER_IMAGE: u64 = 4;
    const ENTITIES: usize = 5;
    let mut draw = Draws::new(0x0b5);
    let truth = Truth::drawn(&mut draw, 3 * PER_IMAGE as usize, ENTITIES);
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), ENTITIES, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), ENTITIES);
    for image in 0..3 {
        let first = image * PER_IMAGE;
        let steps: Vec<_> = (first..first + PER_IMAGE)
            .map(|k| truth.published(k as usize))
            .collect();
        interpolation.apply(&slot_of(first, &steps));
        let instants: Vec<SimInstant> = (0..PER_IMAGE)
            .map(|at| SimInstant((first + at) * STEP + STEP / 2))
            .collect();
        assert!(interpolation.sample_many(&instants, &mut out).is_ok());
        assert_eq!(out.len(), instants.len() * ENTITIES);
        for (rank, instant) in instants.iter().enumerate() {
            let shown = by_instance(&out[rank * ENTITIES..(rank + 1) * ENTITIES], ENTITIES);
            for (entity, position) in shown.iter().enumerate() {
                assert_eq!(
                    *position,
                    truth.at(entity, instant.0, (first + PER_IMAGE) as usize),
                    "image {image}, instant {rank}"
                );
            }
        }
        // The image itself, at the end of its last step (α = 1).
        let end = SimInstant((first + PER_IMAGE) * STEP);
        assert!(interpolation.sample_at(end, &mut out).is_ok());
    }
    // Instants out of order are refused, nothing changed.
    let kept = interpolation.kept();
    let Err(error) = interpolation.sample_many(
        &[SimInstant(12 * STEP), SimInstant(11 * STEP + 1)],
        &mut out,
    ) else {
        panic!("instants out of order are refused");
    };
    assert_eq!(error.code, codes::INSTANT_NOT_KEPT);
    assert_eq!(interpolation.kept(), kept);
}

#[test]
fn interpolation_allocates_nothing_once_warm() {
    const ENTITIES: usize = 64;
    let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account(), ENTITIES, SLOT_STEPS);
    let mut out = FrameBuffer::new(account(), ENTITIES);
    let mut many = FrameBuffer::new(account(), 2 * ENTITIES);
    let mut slot = FrameSlot::new(TrackId::MAIN, SLOT_STEPS);
    let mut case = FrameBuffer::new(account(), ENTITIES);
    let fill = |slot: &mut FrameSlot, case: &mut FrameBuffer<TransformRecord>, first: u64| {
        slot.restart(TickIndex(first));
        for step in 0..2 {
            let extra = if first == 0 { flags::CPU_IN } else { 0 };
            let records = (0..ENTITIES as u32).map(|entity| {
                let x = (first + step) as f64 + f64::from(entity);
                member_record(entity, extra, [x, 0.0, 0.0], Quat::IDENTITY)
            });
            close_step(slot, case, step_clock(first + step, STEP), records);
        }
    };
    // Warm: every column, the queue and the lanes take their size.
    let mut first = 0;
    for _ in 0..4 {
        fill(&mut slot, &mut case, first);
        interpolation.apply(&slot);
        let at = DisplayInstant {
            tau: SimInstant(first * STEP + STEP),
            fraction: 0.0,
        };
        interpolation.sample(at, InterpolationMode::Interpolate, &mut out);
        first += 2;
    }
    let alloc = allocations_of!(|| {
        for _ in 0..1_000 {
            fill(&mut slot, &mut case, first);
            interpolation.apply(&slot);
            for part in 0..3 {
                let at = DisplayInstant {
                    tau: SimInstant(first * STEP + part * STEP / 2),
                    fraction: 0.0,
                };
                interpolation.sample(at, InterpolationMode::Interpolate, &mut out);
            }
            // An exact instant, then the instants of a shutter, in the steps kept.
            let exact = SimInstant(first * STEP + STEP + STEP / 4);
            assert!(interpolation.sample_at(exact, &mut many).is_ok());
            let shutter = [exact, SimInstant(exact.0 + STEP / 4)];
            assert!(interpolation.sample_many(&shutter, &mut many).is_ok());
            first += 2;
        }
    });
    assert_eq!(alloc, 0);
    assert_eq!(out.len(), ENTITIES);
    assert_eq!(many.len(), 2 * ENTITIES);
}

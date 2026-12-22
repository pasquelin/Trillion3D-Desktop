//! Tests of the times of the card through the realization
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`
//! §3.21), on the card of the machine: the ranges of the three sorts of passes, what is lost and
//! counted, what is given back, and the refusal said where the path is not carried. None needs a
//! shader.

use t3dd_base::MonotonicClock;
use t3dd_gpu::{
    BufferCopy, BufferRange, BufferRef, BufferUsage, CommandTape, GpuError, GpuTimestamp, MetalApi,
    NativeQueue, PassRecorder, PassRegion, QueueRole, TextureFormat, TextureUsage, TimestampMark,
    TimingLabel,
};

use super::draw::{cleared, compute_tape, copies_tape, render_tape};
use super::{Card, FIRST, encode_alone, metal, name, paths};
use crate::timing::CardTimes;

/// Fixed (test): the bytes of the copy timed.
const COPIED: u64 = 64;

/// Fixed (test): a timestamp the realization writes over.
const UNREAD: GpuTimestamp = GpuTimestamp {
    queue: NativeQueue(u32::MAX),
    value: 0,
    mark: TimestampMark::End,
    ticks: 0,
};

/// A card under Metal 4; `None`, said, on a machine without it.
fn timed_card() -> Option<Card> {
    if !paths().contains(&MetalApi::Metal4) {
        eprintln!("not played: no Metal 4 on this machine");
        return None;
    }
    Card::on(MetalApi::Metal4)
}

/// The times of `card`.
fn times(card: &Card) -> &CardTimes {
    metal(&card.device)
        .timing
        .as_ref()
        .unwrap_or_else(|error| panic!("Metal 4 gives the times of the card: {error:?}"))
}

/// The timestamps ready on `card`, read `step` at a time.
fn taken(card: &Card, step: usize) -> Vec<GpuTimestamp> {
    use t3dd_gpu::DeviceBackend;
    let mut read = Vec::new();
    let mut out = vec![UNREAD; step];
    loop {
        let count = metal(&card.device).take_timestamps(&mut out);
        read.extend_from_slice(&out[..count]);
        if count < step {
            return read;
        }
    }
}

/// A pass of copies on the main queue of `card`.
fn copies(card: &Card, record: impl FnOnce(&mut PassRecorder<'_>)) -> CommandTape {
    copies_tape(&card.device, QueueRole::Main, PassRegion::without(), record)
}

/// Each sort of pass gives its two instants, in the order recorded, inside the clock of the card
/// read before the submission and after its end; the time of a render pass is not empty, so its
/// beginning was written before its encoder. Read three at a time, less than a submission holds:
/// the rest comes at the next calls. Every place is free after.
#[test]
fn the_card_times_the_passes_of_each_sort() {
    let Some(mut card) = timed_card() else {
        return;
    };
    let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
    let (from, to) = (card.buffer(usage), card.buffer(usage));
    let target = card.texture(TextureFormat::Rgba8Unorm, TextureUsage::RENDER_TARGET);
    card.settle();
    let label = TimingLabel(name());
    let places = times(&card).free_places();
    let copy = copies(&card, |pass| {
        pass.begin_timing(label);
        pass.copy_buffer(&BufferCopy {
            from: BufferRange {
                buffer: BufferRef::Buffer(from),
                offset: 0,
                bytes: COPIED,
            },
            to,
            to_offset: 0,
        });
        pass.end_timing();
    });
    let compute = compute_tape(
        &card.device,
        QueueRole::Main,
        PassRegion::without(),
        |pass| {
            pass.begin_timing(label);
            pass.end_timing();
        },
    );
    let render = render_tape(
        &card.device,
        QueueRole::Main,
        PassRegion::without(),
        (&[cleared(target, FIRST.0)], None),
        |pass| {
            pass.begin_timing(label);
            pass.end_timing();
        },
    );
    let clock = MonotonicClock::start();
    let sample = || {
        metal(&card.device)
            .sample_clocks(&clock)
            .unwrap_or_else(|error| panic!("the clock of the card: {error:?}"))
    };
    let before = sample();
    card.run(&[&copy, &compute, &render]);
    let after = sample();
    assert!(before.before <= before.after && before.after <= after.before);
    let read = taken(&card, 3);
    let marks: Vec<_> = read.iter().map(|stamp| stamp.mark).collect();
    let range = [TimestampMark::Begin(label), TimestampMark::End];
    assert_eq!(marks, [range, range, range].concat());
    let main = card.device.queues().native(QueueRole::Main);
    assert!(
        read.iter()
            .all(|stamp| stamp.queue == main && stamp.value == read[0].value),
        "{read:?}"
    );
    let ticks: Vec<_> = read.iter().map(|stamp| stamp.ticks).collect();
    assert!(ticks.is_sorted(), "{ticks:?}");
    assert!(
        before.gpu_ticks <= ticks[0] && ticks[5] <= after.gpu_ticks,
        "{before:?} {ticks:?} {after:?}"
    );
    assert!(
        ticks[4] < ticks[5],
        "the time of the render pass: {ticks:?}"
    );
    assert_eq!(times(&card).lost(), 0);
    assert_eq!(times(&card).free_places(), places);
}

/// A batch encoded and thrown away gives the places of its marks back, and counts nothing lost.
#[test]
fn a_batch_thrown_away_keeps_no_place() {
    let Some(card) = timed_card() else {
        return;
    };
    let places = times(&card).free_places();
    let tape = copies(&card, |pass| {
        pass.begin_timing(TimingLabel(name()));
        pass.end_timing();
    });
    let _ = encode_alone(&card.device, &[&tape]);
    assert_eq!(times(&card).free_places(), places);
    assert_eq!(times(&card).lost(), 0);
    assert!(taken(&card, 1).is_empty());
}

/// A submission of more marks than the heap has places gives those it has, counts the others, and
/// its places serve the next submission, whose marks are read whole.
#[test]
fn marks_past_the_places_are_counted() {
    let Some(card) = timed_card() else {
        return;
    };
    let places = times(&card).free_places();
    let ranges = |count: usize| {
        copies(&card, |pass| {
            for _ in 0..count {
                pass.begin_timing(TimingLabel(name()));
                pass.end_timing();
            }
        })
    };
    let full = places / 2 + 1;
    card.run(&[&ranges(full)]);
    assert_eq!(taken(&card, places + 1).len(), places);
    let lost = u64::try_from(full * 2 - places).unwrap_or(u64::MAX);
    assert_eq!(times(&card).lost(), lost);
    assert_eq!(times(&card).free_places(), places);
    card.run(&[&ranges(1)]);
    assert_eq!(taken(&card, places).len(), 2);
    assert_eq!(times(&card).lost(), lost);
}

/// Metal 3, whose path is not carried, says so by its name, and times nothing; its passes run.
#[test]
fn metal3_says_it_gives_no_time() {
    if paths().is_empty() {
        return;
    }
    let Some(card) = Card::on(MetalApi::Metal3) else {
        return;
    };
    let refused = metal(&card.device).sample_clocks(&MonotonicClock::start());
    assert!(
        matches!(
            refused,
            Err(GpuError::PathBlocked {
                capability: "timing",
                ..
            })
        ),
        "{refused:?}"
    );
    card.run(&[&copies(&card, |pass| {
        pass.begin_timing(TimingLabel(name()));
        pass.end_timing();
    })]);
    assert!(taken(&card, 1).is_empty());
}

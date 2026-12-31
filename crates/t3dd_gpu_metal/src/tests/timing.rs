//! Tests of the times of the card through the realization
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`
//! §3.21), on the card of the machine: the ranges of the three sorts of passes, what is lost and
//! counted, what is given back, and the whole commits timed where the passes are not. None needs a
//! shader.

use t3dd_base::MonotonicClock;
use t3dd_gpu::{
    BufferCopy, BufferRange, BufferRef, BufferUsage, CommandTape, DeviceOptions, GpuPathSettings,
    GpuQueueSettings, GpuReadbackSettings, GpuTimestamp, NativeQueue, PassRecorder, PassRegion,
    PathForceChoice, PathForces, PathSettingValues, QueueRole, TextureFormat, TextureUsage,
    TimestampMark, TimingLabel, Untimed, WatchOptions,
};

use super::draw::{ONE_TRIANGLE, cleared, compute_tape, copies_tape, part_of_a_pass, render_tape};
use super::{Card, FIRST, encode_alone, metal, name, paths};
use crate::timing::CardTimes;

/// Fixed (test): the bytes of the copy timed.
const COPIED: u64 = 64;

/// Fixed (test): the ranges of a submission that fills the places little by little.
const RANGES: usize = 288;

/// Fixed (test): a timestamp the realization writes over.
const UNREAD: GpuTimestamp = GpuTimestamp {
    queue: NativeQueue(u32::MAX),
    value: 0,
    mark: TimestampMark::End,
    ticks: 0,
};

/// A card per path of this machine: Metal 4 by its heap of counters, Metal 3 by its samples at the
/// borders of the stages.
fn timed_cards() -> impl Iterator<Item = Card> {
    paths().into_iter().filter_map(Card::on)
}

/// The times of `card`.
fn times(card: &Card) -> &CardTimes {
    metal(&card.device)
        .timing
        .as_ref()
        .unwrap_or_else(|error| panic!("the path gives the times of the card: {error:?}"))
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

/// A pass of `count` empty ranges, two marks each.
fn ranges(card: &Card, count: usize) -> CommandTape {
    copies(card, |pass| {
        for _ in 0..count {
            pass.begin_timing(TimingLabel(name()));
            pass.end_timing();
        }
    })
}

/// Each sort of pass gives its two instants, in the order recorded, inside the clock of the card
/// read before the submission and after its end; the time of a render pass is not empty, so its
/// beginning was written before its encoder. Read three at a time, less than a submission holds:
/// the rest comes at the next calls. Every place is free after.
#[test]
fn the_card_times_the_passes_of_each_sort() {
    for mut card in timed_cards() {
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
}

/// Two ranges of one render pass: the first times the pass, the second, opened inside the encoder
/// the card dates as a whole, is said not timed. Fault seen failing: its two marks, written together
/// once the encoder ended, read as an effect that costs nothing.
#[test]
fn a_range_opened_inside_a_render_pass_is_said_not_timed() {
    for mut card in timed_cards() {
        let target = card.texture(TextureFormat::Rgba8Unorm, TextureUsage::RENDER_TARGET);
        card.settle();
        let label = TimingLabel(name());
        let render = render_tape(
            &card.device,
            QueueRole::Main,
            PassRegion::without(),
            (&[cleared(target, FIRST.0)], None),
            |pass| {
                for _ in 0..2 {
                    pass.begin_timing(label);
                    pass.end_timing();
                }
            },
        );
        card.run(&[&render]);
        let marks: Vec<_> = taken(&card, 4).iter().map(|stamp| stamp.mark).collect();
        let begin = TimestampMark::Begin(label);
        assert_eq!(
            marks,
            [
                begin,
                TimestampMark::End,
                begin,
                TimestampMark::EndUntimed(Untimed::InsideRenderPass)
            ]
        );
    }
}

/// A render pass of `card` that draws two effects, each in a range of its own.
fn two_effects(card: &mut Card) -> CommandTape {
    let target = card.texture(TextureFormat::Rgba8Unorm, TextureUsage::RENDER_TARGET);
    card.settle();
    let label = TimingLabel(name());
    render_tape(
        &card.device,
        QueueRole::Main,
        PassRegion::without(),
        (&[cleared(target, FIRST.0)], None),
        |pass| {
            for _ in 0..2 {
                pass.begin_timing(label);
                pass.draw(&ONE_TRIANGLE);
                pass.end_timing();
            }
        },
    )
}

/// `gpu.timing.split_passes` gives the second effect of one render pass a time of its own: the pass is
/// cut between their draws, its first effect ended before the second begins, on each path. Fault seen
/// failing: the pass whole, the second effect said not timed.
#[test]
fn the_effects_of_a_pass_have_each_their_time_once_parted() {
    for api in paths() {
        let mut options = DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        };
        options.surfaces.timing.split_passes = true;
        let Some(mut card) = Card::with(&options) else {
            continue;
        };
        let render = two_effects(&mut card);
        card.run(&[&render]);
        let read = taken(&card, 4);
        let marks: Vec<_> = read.iter().map(|stamp| stamp.mark).collect();
        let begin = TimestampMark::Begin(TimingLabel(name()));
        assert_eq!(
            marks,
            [begin, TimestampMark::End, begin, TimestampMark::End],
            "{api:?}"
        );
        let ticks: Vec<_> = read.iter().map(|stamp| stamp.ticks).collect();
        assert!(
            ticks.is_sorted() && ticks[0] < ticks[1] && ticks[2] < ticks[3],
            "{api:?}: {ticks:?}"
        );
    }
}

/// A render pass in three tapes, a range in each, on each path: the tapes go on in one pass of the
/// card, so the range of the first times the pass whole and the two others are said not timed
/// (request 106); with `gpu.timing.split_passes`, each has its time. Faults to see failing: a range of
/// a tape that goes on, its two marks written together, read as a time; the ranges not parted at the
/// border of two tapes.
#[test]
fn the_ranges_of_the_tapes_of_one_pass_are_told_apart_once_parted() {
    for (api, split) in paths()
        .into_iter()
        .flat_map(|api| [(api, false), (api, true)])
    {
        let mut options = super::draw::path_options(api);
        options.surfaces.timing.split_passes = split;
        let Some(mut card) = Card::with(&options) else {
            continue;
        };
        let target = card.texture(TextureFormat::Rgba8Unorm, TextureUsage::RENDER_TARGET);
        card.settle();
        let label = TimingLabel(name());
        let tapes = [(false, true), (true, true), (true, false)].map(|part| {
            part_of_a_pass(&card, &[cleared(target, FIRST.0)], part, |pass| {
                pass.begin_timing(label);
                pass.draw(&ONE_TRIANGLE);
                pass.end_timing();
            })
        });
        card.run(&tapes.each_ref());
        let marks: Vec<_> = taken(&card, 6).iter().map(|stamp| stamp.mark).collect();
        let begin = TimestampMark::Begin(label);
        let after = if split {
            TimestampMark::End
        } else {
            TimestampMark::EndUntimed(Untimed::InsideRenderPass)
        };
        assert_eq!(
            marks,
            [begin, TimestampMark::End, begin, after, begin, after],
            "{api:?}, split {split}"
        );
    }
}

/// A batch encoded and thrown away gives the places of its marks back, and counts nothing lost.
#[test]
fn a_batch_thrown_away_keeps_no_place() {
    for card in timed_cards() {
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
}

/// A submission of more marks than the heap has places gives those it has, counts the others, and
/// its places serve the next submission, whose marks are read whole.
#[test]
fn marks_past_the_places_are_counted() {
    for card in timed_cards() {
        let places = times(&card).free_places();
        let full = places / 2 + 1;
        card.run(&[&ranges(&card, full)]);
        assert_eq!(taken(&card, places + 1).len(), places);
        let lost = u64::try_from(full * 2 - places).unwrap_or(u64::MAX);
        assert_eq!(times(&card).lost(), lost);
        assert_eq!(times(&card).free_places(), places);
        card.run(&[&ranges(&card, 1)]);
        assert_eq!(taken(&card, places).len(), 2);
        assert_eq!(times(&card).lost(), lost);
    }
}

/// At the most places `gpu.readback.slots` gives, past what one heap of the card holds, the card
/// gives its clock and times every range, whatever the heap of its places: enough submissions to use
/// each place once, none lost (request 400). Fault seen failing: one heap asked for every place,
/// refused by the card, its calibration refused (`gpu.native_refused`).
#[test]
fn the_most_places_time_every_range() {
    for api in paths() {
        let options = DeviceOptions {
            watch: WatchOptions {
                readback: GpuReadbackSettings {
                    slots: *GpuReadbackSettings::SLOTS_RANGE.end(),
                    ..GpuReadbackSettings::default()
                },
                ..WatchOptions::default()
            },
            ..super::draw::path_options(api)
        };
        let Some(card) = Card::with(&options) else {
            continue;
        };
        let read = metal(&card.device).sample_clocks(&MonotonicClock::start());
        assert!(read.is_ok(), "{read:?}");
        let places = times(&card).free_places();
        for _ in 0..places.div_ceil(RANGES * 2) {
            card.run(&[&ranges(&card, RANGES)]);
            assert_eq!(taken(&card, RANGES * 2 + 1).len(), RANGES * 2);
        }
        assert_eq!(times(&card).lost(), 0);
        assert_eq!(times(&card).free_places(), places);
    }
}

/// `gpu.path.force` with `command_buffer` for the times of the card: the one key that takes it.
fn command_buffer_forced() -> PathForces {
    use t3dd_settings::SettingType;
    (0..)
        .find_map(|key| {
            let mut force = GpuPathSettings::default().force;
            force
                .write(key, &PathForceChoice::CommandBuffer.to_value())
                .unwrap_or_else(|error| panic!("no capability takes the fallback: {error:?}"));
            PathSettingValues {
                queue: &GpuQueueSettings::default(),
                tile: Default::default(),
                mesh: Default::default(),
                rays: Default::default(),
                indirect_max_level: None,
                force: &force,
            }
            .forces()
            .ok()
        })
        .unwrap_or_else(|| panic!("no capability takes the fallback"))
}

/// `count` timestamps of `card` at least, once each command buffer states its times: Metal 3 completes one
/// a moment after its value is reached.
fn taken_whole(card: &Card, count: usize) -> Vec<GpuTimestamp> {
    let mut read = Vec::new();
    let start = std::time::Instant::now();
    while read.len() < count {
        read.extend(taken(card, 1));
        assert!(
            start.elapsed() < t3dd_base::test_support::TEST_WAIT_LIMIT,
            "{read:?}"
        );
        std::thread::yield_now();
    }
    read
}

/// What a submission of two ranges gives by the fallback on `card`: its
/// commit timed alone, between the clock of the card read before and after; its ranges said not
/// timed; no place kept, nothing lost.
fn times_whole_commits(card: &mut Card) {
    let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
    let (from, to) = (card.buffer(usage), card.buffer(usage));
    card.settle();
    let card = &*card;
    let label = TimingLabel(name());
    let places = times(card).free_places();
    let clock = MonotonicClock::start();
    let sample = || {
        metal(&card.device)
            .sample_clocks(&clock)
            .unwrap_or_else(|error| panic!("the clock of the card: {error:?}"))
    };
    let lost = times(card).lost();
    // Without a range, its commit is let go: the next one is not taken for it.
    card.run(&[&copies(card, |_| {})]);
    let tape = copies(card, |pass| {
        for _ in 0..2 {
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
        }
    });
    let before = sample();
    card.run(&[&tape]);
    let read = taken_whole(card, 6);
    let after = sample();
    let whole = TimingLabel(
        t3dd_collections::intern(crate::timing::WHOLE_COMMIT)
            .unwrap_or_else(|error| panic!("a name: {error:?}")),
    );
    let begin = TimestampMark::Begin(label);
    let marks: Vec<_> = read.iter().map(|stamp| stamp.mark).collect();
    assert_eq!(
        marks,
        [
            TimestampMark::Begin(whole),
            TimestampMark::End,
            begin,
            TimestampMark::EndUntimed(Untimed::WholeSubmission),
            begin,
            TimestampMark::EndUntimed(Untimed::WholeSubmission),
        ]
    );
    let ticks: Vec<_> = read.iter().map(|stamp| stamp.ticks).collect();
    assert!(ticks.is_sorted() && ticks[0] < ticks[1], "{ticks:?}");
    assert!(
        before.gpu_ticks <= ticks[0] && ticks[5] <= after.gpu_ticks,
        "{before:?} {ticks:?} {after:?}"
    );
    assert_eq!(times(card).lost(), lost);
    assert_eq!(times(card).free_places(), places);
}

/// The fallback, forced, times whole commits on both paths; it cuts no render pass, whose parts it
/// cannot time. Fault seen failing: the calibration refused (`gpu.path_blocked`), no time at all
/// (request 194); a pass cut by `gpu.timing.split_passes` for nothing.
#[test]
fn the_fallback_forced_times_whole_commits() {
    for api in paths() {
        let mut options = DeviceOptions {
            paths: command_buffer_forced(),
            ..super::draw::path_options(api)
        };
        options.surfaces.timing.split_passes = true;
        let Some(mut card) = Card::with(&options) else {
            continue;
        };
        for _ in 0..3 {
            times_whole_commits(&mut card);
        }
        let render = two_effects(&mut card);
        assert_eq!(render.cuts_inside().splits(), 0);
    }
}

/// A card whose timestamps all read zero is switched to the fallback, by itself, and gives the time
/// of its next commits; one that gave a time once is not. `gpu.timing.split_passes` cuts its passes until
/// then, and no more after. Faults seen failing: the zeros lost and counted, no time ever given (issue
/// request 194); the passes still cut, by the path taken at the opening.
// It carries the setting through the test aids of `t3dd_gpu`, built with the debug assertions alone (the
// profile `bridge-alloc` has none).
#[cfg(debug_assertions)]
#[test]
fn a_heap_that_reads_zero_switches_to_whole_commits() {
    for mut card in timed_cards() {
        let settings = t3dd_gpu::GpuTimingSettings {
            split_passes: true,
            ..Default::default()
        };
        t3dd_gpu::test_support::carry_timing(&card.device, &settings);
        assert_eq!(two_effects(&mut card).cuts_inside().splits(), 1);
        assert!(card.device.recorded_timing().split_passes);
        times(&card).read_zeros(true);
        card.run(&[&ranges(&card, 1)]);
        assert!(taken(&card, 4).is_empty(), "the zeros are lost");
        assert_eq!(times(&card).lost(), 2);
        times(&card).read_zeros(false);
        assert!(!card.device.recorded_timing().split_passes);
        assert_eq!(two_effects(&mut card).cuts_inside().splits(), 0);
        times_whole_commits(&mut card);
    }
    for card in timed_cards() {
        card.run(&[&ranges(&card, 1)]);
        assert_eq!(taken(&card, 4).len(), 2);
        times(&card).read_zeros(true);
        card.run(&[&ranges(&card, 1)]);
        assert!(taken(&card, 4).is_empty());
        assert!(times(&card).passes_timed(), "its heap is known to work");
    }
}

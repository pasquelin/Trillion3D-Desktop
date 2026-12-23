//! The tests of the surface of Metal that need no window: the rules it decides by values, and the
//! targets refused before any call of the boundary. The surface on a window is played by the
//! example `p2-image-d-essai`, which shows its image on the screen (`--window`).

use t3dd_gpu::{PassKinds, RuntimeImages, SurfaceDesc};

use super::*;
use crate::tests::name;

/// The milliseconds the clock of the engine runs before the gap is read.
const SETTLE_MS: u64 = 20;

/// The readings of the gap and of its check: the tightest is kept, a busy machine stretching a
/// few of them, never all.
const READINGS: usize = 16;

/// The rounding of the conversions between the two clocks, in nanoseconds of the engine.
const ROUNDING_NS: u64 = 1_000;

/// `copy_is_cut_from_the_last_write_of_its_output` under Metal (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` amendment
/// 17 line 6): the realization asks the boundary, before the copy, the cut from the stages of the
/// last write of the output to the copy; a write of a copy is waited for as a copy; a write the
/// passes of the boundary do not cover asks none. Fault posed: no cut asked (`entry_cut` giving
/// `None`), seen failing.
#[test]
fn copy_is_cut_from_the_last_write_of_its_output() {
    assert_eq!(
        entry_cut(OutputLastWrite::COLOR_WRITE),
        Some(bridge::Cut {
            before: PassKinds::RENDER,
            after: PassKinds::COPY,
        })
    );
    assert_eq!(
        entry_cut(OutputLastWrite::COPY_WRITE),
        Some(bridge::Cut {
            before: PassKinds::COPY,
            after: PassKinds::COPY,
        })
    );
    let unseen = OutputLastWrite {
        stages: StageMask::NONE,
        ..OutputLastWrite::COLOR_WRITE
    };
    assert_eq!(entry_cut(unseen), None);
}

/// The times of Core Animation come to the clock of the engine by the gap read at the making,
/// and an instant of the engine goes back the same way; an instant before the origin of the
/// engine is its origin. The gap read now brings the clock of Core Animation between two readings
/// of the clock of the engine, within the error of the gap: the time between the two readings of
/// the clock of the engine around it, of the tightest of several readings. Fault posed: the gap
/// added instead of taken away, seen failing.
#[test]
fn times_of_the_layer_come_to_the_clock_of_the_engine() {
    let gap = ClockGap { origin: 100.0 };
    assert_eq!(gap.engine(100.5), Nanos(500_000_000));
    assert_eq!(gap.engine(99.0), Nanos(0));
    assert!((gap.layer(Nanos(250_000_000)) - 100.25).abs() < 1e-9);
    let clock = MonotonicClock::start();
    // The clock of the engine some milliseconds past its origin, so that a gap of the wrong sign
    // shows by twice as much.
    std::thread::sleep(core::time::Duration::from_millis(SETTLE_MS));
    let reading = || {
        let opened = clock.now();
        let gap = ClockGap::read(&clock);
        let error = clock.now().0.saturating_sub(opened.0) + ROUNDING_NS;
        let before = clock.now();
        let layer = gap.engine(bridge::media_time());
        let after = clock.now();
        (error, before, layer, after)
    };
    let tightest = (0..READINGS)
        .map(|_| reading())
        .min_by_key(|(error, before, _, after)| error + after.0.saturating_sub(before.0));
    let Some((error, before, layer, after)) = tightest else {
        panic!("a reading at least");
    };
    assert!(
        before.0.saturating_sub(error) <= layer.0 && layer.0 <= after.0.saturating_add(error),
        "the clock of Core Animation brought between {before:?} and {after:?}, within {error} ns: \
         {layer:?}"
    );
}

/// A time of the boundary finds the image of the engine its drawable was presented for; a
/// presentation of a drawable presented again before its time came (its batch thrown away) is
/// replaced; the times may come out of order (those that found the way back full first, then
/// older ones), so a time takes its own presentation alone, and the others wait for theirs; full,
/// the oldest goes and the room never grows. Faults posed, seen failing: the older ones kept at
/// the bound; the older ones let go at a time found, a time of an older image then lost.
#[test]
fn a_time_finds_the_image_it_was_presented_for() {
    let mut pending = VecDeque::with_capacity(3);
    note_pending(&mut pending, 1, FrameIndex(1));
    note_pending(&mut pending, 2, FrameIndex(2));
    note_pending(&mut pending, 1, FrameIndex(3));
    assert_eq!(take_pending(&mut pending, 2), Some(FrameIndex(2)));
    assert_eq!(take_pending(&mut pending, 1), Some(FrameIndex(3)));
    note_pending(&mut pending, 5, FrameIndex(4));
    note_pending(&mut pending, 6, FrameIndex(5));
    assert_eq!(take_pending(&mut pending, 6), Some(FrameIndex(5)));
    assert_eq!(
        take_pending(&mut pending, 5),
        Some(FrameIndex(4)),
        "an older time after a newer one still finds its image"
    );
    assert_eq!(take_pending(&mut pending, 5), None, "taken once");
    let room = pending.capacity();
    for frame in 0..10 {
        note_pending(&mut pending, frame, FrameIndex(frame as u64));
    }
    assert_eq!(pending.capacity(), room, "the room never grows");
    assert_eq!(take_pending(&mut pending, 9), Some(FrameIndex(9)));
}

/// A time comes once the parts of the batch that presented its drawable open again, a whole turn of
/// the parts of the queue later: it still finds its image. Fault seen on a card, not posed yet here:
/// a room of the images of the layer alone (no time ever entered, no rate by the display).
#[test]
fn a_time_a_turn_of_the_parts_late_finds_its_image() {
    const MADE: usize = 3;
    const PARTS: u32 = 16;
    const FRAMES: usize = 100;
    let late = MADE + widen(PARTS);
    let mut pending = VecDeque::with_capacity(pending_room(MADE, PARTS));
    for frame in 0..FRAMES {
        if let Some(shown) = frame.checked_sub(late) {
            assert_eq!(
                take_pending(&mut pending, shown),
                Some(FrameIndex(shown as u64))
            );
        }
        note_pending(&mut pending, frame, FrameIndex(frame as u64));
    }
}

/// `the_layer_counts_times_its_history_drops` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (d)): the
/// realization keeps the only history; a full window that receives one time more counts the time it
/// drops in `overwritten_times`, once per time dropped, and a time of no presentation of its own
/// enters nothing. Fault posed: the count left to the boundary (never written here), it stays at
/// 0, seen failing.
#[test]
fn the_layer_counts_times_its_history_drops() {
    /// Fixed (test): the window of the history.
    const WINDOW: usize = 2;
    let gap = ClockGap { origin: 0.0 };
    let mut book = PresentedBook::new(WINDOW, WINDOW + 2);
    let time = |drawable_id, seconds| bridge::PresentedTime {
        drawable_id,
        seconds,
        kind: bridge::PresentedKind::Displayed,
    };
    for drawable in 0..WINDOW {
        note_pending(&mut book.pending, drawable, FrameIndex(drawable as u64));
        book.enter(gap, time(drawable, 1.0));
    }
    assert_eq!(book.overwritten, 0, "the window not full yet");
    note_pending(&mut book.pending, WINDOW, FrameIndex(WINDOW as u64));
    book.enter(gap, time(WINDOW, 2.0));
    assert_eq!(book.overwritten, 1, "the full window dropped its oldest");
    book.enter(gap, time(WINDOW + 1, 3.0));
    assert_eq!(
        book.overwritten, 1,
        "a time of no presentation enters nothing"
    );
    let window = presented_window(&book.history, book.history_images);
    assert_eq!(
        window.iter().map(|time| time.frame).collect::<Vec<_>>(),
        [FrameIndex(1), FrameIndex(2)]
    );
}

/// `entering_times_allocates_nothing` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2; C-2): the part
/// of the realization in the taking of the times, `PresentedBook::enter`, with the notes of the
/// presentations waiting (`note_pending`), counted over more times than twice the window, so that
/// the history is full and slid back: no allocation. A surface of Metal lives in a view only, so
/// the book is counted alone; the taking of the boundary is counted by `acquire_allocates_nothing`
/// of its tests. Run in the step `bridge-alloc` of `tools/check.sh`, as the other tests of
/// allocation of the crate. Fault posed: an allocation in `enter`, seen failing.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn entering_times_allocates_nothing() {
    /// Fixed (test): the window of the history.
    const WINDOW: usize = 4;
    /// Fixed (test): the times entered, past twice the window.
    const TIMES: usize = 4 * WINDOW;
    /// Fixed (test): the presentations waiting.
    const PENDING: usize = 3;
    let gap = ClockGap { origin: 0.0 };
    let mut book = PresentedBook::new(WINDOW, PENDING);
    let counted = allocation_counter::measure(|| {
        for (drawable, frame) in (0..TIMES).zip(0_u64..) {
            note_pending(&mut book.pending, drawable, FrameIndex(frame));
            book.enter(
                gap,
                bridge::PresentedTime {
                    drawable_id: drawable,
                    seconds: 1.0,
                    kind: bridge::PresentedKind::Estimated,
                },
            );
        }
    });
    assert_eq!(counted.count_total, 0, "entering the times allocated");
    assert!(book.overwritten > 0, "the window was full and slid back");
}

/// The layer is described by what it announces: a format or a space it is not announced with,
/// a mode it does not have, refused by `gpu.invalid_description`; `Immediate`, under macOS, its
/// synchronisation with the display off. `compose` and `direct` are refused by their name.
#[test]
fn the_layer_takes_what_it_announces() {
    let desc = SurfaceDesc::copied(name(), [64, 64], TextureFormat::Bgra8Unorm);
    let layer = layer_of(&desc, PresentMode::Fifo).unwrap_or_else(|error| panic!("{error}"));
    assert!(layer.display_sync);
    assert_eq!(layer.final_copy, bridge::FinalCopy::Copy);
    let rgba = SurfaceDesc {
        format: TextureFormat::Rgba8Unorm,
        ..desc
    };
    assert!(matches!(
        layer_of(&rgba, PresentMode::Fifo),
        Err(GpuError::InvalidDescription { .. })
    ));
    assert!(matches!(
        layer_of(&desc, PresentMode::Mailbox),
        Err(GpuError::InvalidDescription { .. })
    ));
    #[cfg(target_os = "macos")]
    assert!(
        !layer_of(&desc, PresentMode::Immediate)
            .unwrap_or_else(|error| panic!("{error}"))
            .display_sync
    );
    for path in [FinalPath::Compose, FinalPath::Direct] {
        assert!(matches!(path.written(), Err(GpuError::PathBlocked { .. })));
    }
}

/// Under Metal, a surface off screen is refused by `gpu.surface.window_kind_unsupported` (a layer
/// lives in a view), and the images of a runtime by `gpu.wrong_device`, before any call of the
/// boundary. Fault posed: off screen said unavailable, seen failing.
#[test]
fn a_surface_without_a_window_is_refused() {
    assert!(matches!(
        window_of(&SurfaceTarget::Offscreen),
        Err(GpuError::SurfaceWindowKindUnsupported { kind: "offscreen" })
    ));
    let runtime = SurfaceTarget::Runtime(RuntimeImages::new(Box::new(())));
    assert!(matches!(
        window_of(&runtime),
        Err(GpuError::WrongDevice { .. })
    ));
}

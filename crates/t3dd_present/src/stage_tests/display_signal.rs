//! The signal of the display of a window, followed through the link of its surface: on the systems
//! whose surfaces are made on the main thread, on the display a test gives the reference.

use t3dd_base::Nanos;

use super::*;
use crate::source::ClockState;

/// Fixed (test): the periods without a signal that make one missed, and the misses that lose the
/// path: those no test waits for, a signal missed and never lost, and one soon lost.
const NEVER_MISSED: [u64; 2] = [1_000, 10_000];
const NEVER_LOST: [u64; 2] = [4, 10_000];
const SOON_LOST: [u64; 2] = [4, 2];

/// Fixed (test): the looks of the conductor that show nothing leaves without a signal.
const LOOKS: u32 = 50;

/// A bench whose display says its updates, and a window that shows images on it.
/// Its signal is missed after `timeout` periods, and lost after `fallback_after` misses.
fn signalled(
    [timeout, fallback_after]: [u64; 2],
) -> (Bench, WindowId, std::sync::Arc<OutputShared>) {
    let mut bench = Bench::new(true);
    for (name, value) in [
        (PresentBaseSettings::SIGNAL_TIMEOUT_PERIODS_NAME, timeout),
        (
            PresentBaseSettings::SIGNAL_FALLBACK_AFTER_NAME,
            fallback_after,
        ),
    ] {
        // Told to the module only when it is another than its default.
        if bench.running(name) != Some(SettingValue::Unsigned(value)) {
            bench.change_setting(name, SettingValue::Unsigned(value));
        }
    }
    Bench::reference(&bench.strong_device()).link_display(true);
    let window = bench.window();
    assert!(
        bench.until(|bench| {
            bench
                .output_of(window)
                .is_some_and(|(_, shared)| shared.clock() == ClockState::Signal)
        }),
        "the signal followed: {}",
        bench.status()
    );
    let shared = bench.shared_of(window);
    (bench, window, shared)
}

/// The images `shared` presented.
fn presented_of(shared: &OutputShared) -> u64 {
    OutputCounters::read(&shared.counters.presented)
}

/// One update of the display, to be shown a period later: how many links took it.
fn update(bench: &Bench) -> usize {
    let target = Nanos(bench.now.0 + bench.period.0);
    Bench::reference(&bench.strong_device()).display_update(target)
}

/// The links of the display, whether each is paused.
fn paused(bench: &Bench) -> Vec<bool> {
    let links = Bench::reference(&bench.strong_device()).display_links();
    links.into_iter().map(|(paused, _)| paused).collect()
}

/// Looks `LOOKS` times without an update.
fn look(bench: &mut Bench) {
    let mut looks = 0;
    assert!(bench.until(|_| {
        looks += 1;
        looks > LOOKS
    }));
}

/// An output whose surface has the signal of its display takes it for its clock, said by
/// `present.status`: an image leaves at each update, none without one, none lost (request 182). Fault to see
/// failing: the timer kept (`clock` stays `timer`, and images leave without an update).
#[test]
fn the_signal_of_the_display_paces_the_images() {
    let (mut bench, window, shared) = signalled(NEVER_MISSED);
    let status = bench.status_now(window);
    assert_eq!(
        (status.clock.as_str(), status.clock_reason.as_str()),
        ("display_link", "display_signal")
    );
    look(&mut bench);
    assert_eq!(presented_of(&shared), 0, "no image without a signal");
    for image in 1..=IMAGES {
        assert_eq!(update(&bench), 1, "a signal awaited");
        assert!(bench.presented(window, image), "{}", bench.status());
        look(&mut bench);
        assert_eq!(presented_of(&shared), image, "one image for one signal");
    }
    for reason in LostReason::ALL {
        assert_eq!(shared.counters.lost(reason), 0, "{}", bench.status());
    }
    assert!(
        bench.until(|bench| { bench.status_now(window).mode.as_deref() == Some("fifo_paced") }),
        "the mode paced by the signal: {}",
        bench.status()
    );
}

/// An output with nothing new to show stops its signal: no update reaches the program, and its next
/// image starts it again. A window hidden stops it too. Fault to see failing: the link never paused
/// (the program woken at each refresh, at rest).
#[test]
fn the_signal_stops_at_rest() {
    let (mut bench, window, shared) = signalled(NEVER_MISSED);
    update(&bench);
    assert!(bench.presented(window, 1), "{}", bench.status());
    bench.producing = false;
    bench.asking = false;
    assert!(
        bench.until(|bench| {
            update(bench);
            paused(bench) == [true]
        }),
        "at rest: {}",
        bench.status()
    );
    let turns = shared.turns.load(Ordering::Relaxed);
    assert_eq!(update(&bench), 0, "nothing woken");
    let shown = presented_of(&shared);
    look(&mut bench);
    assert_eq!(shared.turns.load(Ordering::Relaxed), turns, "no turn");
    // Something new: the link starts again for it.
    bench.producing = true;
    assert!(
        bench.until(|bench| {
            update(bench);
            presented_of(&shared) > shown
        }),
        "shown again: {}",
        bench.status()
    );
    bench.entry_of(window).hide_for_tests(true);
    shared.wake();
    assert!(
        bench.until(|bench| paused(bench) == [true]),
        "hidden: {}",
        bench.status()
    );
}

/// A signal that no longer comes leaves the timer in its place, said by `present.status`: the images
/// go on; the next signal takes the output back. Fault to see failing: the signal awaited for ever
/// (the window frozen).
#[test]
fn a_signal_lost_leaves_the_timer_until_it_comes_back() {
    let (mut bench, window, shared) = signalled(SOON_LOST);
    update(&bench);
    assert!(bench.presented(window, 1), "{}", bench.status());
    // Images to show, and no signal.
    assert!(
        bench.until(|_| shared.clock() == ClockState::SignalLost),
        "{}",
        bench.status()
    );
    let status = bench.status_now(window);
    assert_eq!(
        (status.clock.as_str(), status.clock_reason.as_str()),
        ("timer", "signal_lost")
    );
    assert!(status.signal_missed > 0);
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "at the timer: {}",
        bench.status()
    );
    // A resize brings the same surface back: its signal is still gone, and nothing waits for it.
    for size in [SIZE.map(|side| side * 2), SIZE] {
        bench.timed_resize(window, &shared, size);
        assert_eq!(shared.clock(), ClockState::SignalLost, "resized");
    }
    assert!(
        bench.until(|bench| {
            update(bench);
            shared.clock() == ClockState::Signal
        }),
        "taken back: {}",
        bench.status()
    );
}

/// A link its display no longer calls, as after its sleep, is made anew once its signal is lost, and
/// once more as the window comes back in sight: the updates take the output back (request 182). Fault to see
/// failing: the link kept for ever (the window at the timer until it closes).
#[test]
fn a_link_its_display_left_is_made_anew() {
    let (mut bench, window, shared) = signalled(SOON_LOST);
    let followed = |bench: &mut Bench, shared: &OutputShared| {
        bench.until(|bench| {
            update(bench);
            shared.clock() == ClockState::Signal
        })
    };
    let lost = |bench: &mut Bench, shared: &OutputShared| {
        bench.until(|_| shared.clock() == ClockState::SignalLost)
    };
    Bench::reference(&bench.strong_device()).plug_display_again();
    assert!(lost(&mut bench, &shared), "lost: {}", bench.status());
    assert!(followed(&mut bench, &shared), "anew: {}", bench.status());
    // Plugged again while the window is hidden, its signal lost already and its link made anew.
    assert!(lost(&mut bench, &shared), "lost: {}", bench.status());
    look(&mut bench);
    bench.entry_of(window).hide_for_tests(true);
    shared.wake();
    // Paused in the turn that saw the window hidden.
    let hidden = bench.until(|bench| paused(bench) == [true]);
    assert!(hidden, "hidden: {}", bench.status());
    Bench::reference(&bench.strong_device()).plug_display_again();
    bench.entry_of(window).hide_for_tests(false);
    shared.wake();
    assert!(
        followed(&mut bench, &shared),
        "in sight: {}",
        bench.status()
    );
}

/// A signal late for one image does not hold it: past `present.signal_timeout_periods` it goes on by
/// the fallback, the signal still followed (022 §3.13, the table of the waits). Fault to see failing:
/// nothing shown before the path is lost (half a second of a frozen window).
#[test]
fn an_image_goes_on_without_the_signal_it_misses() {
    let (mut bench, window, shared) = signalled(NEVER_LOST);
    assert!(
        bench.until(|_| presented_of(&shared) >= IMAGES),
        "{}",
        bench.status()
    );
    let status = bench.status_now(window);
    assert_eq!(status.clock_reason, "display_signal", "still followed");
    assert!(status.signal_missed >= IMAGES);
    // It comes again: the images go on.
    update(&bench);
    assert!(
        bench.presents_more(window, &shared, 1),
        "{}",
        bench.status()
    );
}

/// A thread whose surface is at the main thread cannot read its link: it sleeps as long as at rest,
/// however long the main thread takes. Fault to see failing: the signal awaited meanwhile, already
/// missed (a turn after another without a sleep, a whole core).
#[test]
fn a_thread_without_its_surface_sleeps() {
    /// Fixed (test): the time the main thread takes, many misses long, and the turns that show a
    /// thread asleep: those of the few wakes it is given.
    const HELD: core::time::Duration = core::time::Duration::from_millis(300);
    const FEW: u64 = 8;
    let (bench, window, shared) = signalled(NEVER_LOST);
    let entry = bench.entry_of(window);
    let handoff = Arc::clone(&bench.present_shared().handoff);
    let line = handoff.hold_line_for_tests();
    entry
        .notices
        .get()
        .unwrap_or_else(|| panic!("a ring"))
        .push(t3dd_platform::WindowNotice::Resized {
            id: window,
            size_px: SIZE.map(|side| side * 2),
            scale: 1.0,
        });
    shared.wake();
    assert!(
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            entry.loan.state() == crate::loan::LoanState::Lent
        }),
        "lent"
    );
    let before = shared.turns.load(Ordering::Relaxed);
    std::thread::sleep(HELD);
    let turns = shared.turns.load(Ordering::Relaxed) - before;
    drop(line);
    assert!(turns < FEW, "{turns} turns");
}

/// The link follows `present.images_in_flight`, set through its control on the main thread, its
/// surface kept (022 §3.12). Fault to see failing: the latency set once, as the link is made.
#[test]
fn link_settings_go_through_the_control() {
    let (mut bench, window, _) = signalled(NEVER_MISSED);
    let made = bench.status_now(window).surfaces_made;
    bench.change_setting(
        PresentBaseSettings::IMAGES_IN_FLIGHT_NAME,
        t3dd_settings::SettingType::to_value(&crate::settings::InFlightChoice::Two),
    );
    assert!(
        bench.until(|bench| {
            update(bench);
            let links = Bench::reference(&bench.strong_device()).display_links();
            links.iter().any(|(_, latency)| *latency == 2)
        }),
        "{}",
        bench.status()
    );
    let status = bench.status_now(window);
    assert_eq!(
        (status.surfaces_made, status.link_setting_refused),
        (made, 0)
    );
}

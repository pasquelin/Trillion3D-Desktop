//! The clock of the effects (`docs/design/frame.md` §3.17, §12): no effect step lost or counted
//! twice over a million images at mixed rates, through a pause, a scale, a skip and a prewarm;
//! on a display driven in `lockstep`, the steps of an image a function of its number alone.

use t3dd_base::{NS_PER_SECOND, Nanos, Rate, RationalTime};
use t3dd_frame::cadence::{EffectClock, EffectClockRules};

/// The rate of the effects of the tests.
const EFFECTS: Rate = Rate::new_const(60, 1);

/// The rules of the tests: effects at 60 a second, `most` steps an image, the pause of the game
/// followed.
fn rules(most: u32) -> EffectClockRules {
    EffectClockRules {
        rate: EFFECTS,
        max_steps_per_image: most,
        follow_game_pause: true,
    }
}

/// The effect steps whose whole span `ns` of effect time covers: the truth, computed at once.
fn truth(ns: u128) -> u64 {
    u64::try_from(
        ns * u128::from(EFFECTS.num()) / (u128::from(NS_PER_SECOND) * u128::from(EFFECTS.den())),
    )
    .unwrap_or(u64::MAX)
}

/// The time shown by image `n` of `rate`: from its instant to the next.
fn image_of(rate: Rate, n: u64) -> Nanos {
    let span = rate.instant_ns(n + 1) - rate.instant_ns(n);
    Nanos(u64::try_from(span).unwrap_or(u64::MAX))
}

#[test]
fn effect_clock_has_no_drift() {
    let mixed = [
        Rate::new_const(144, 1),
        Rate::new_const(24_000, 1001),
        Rate::new_const(60_000, 1001),
        Rate::new_const(90, 1),
    ];
    let mut clock = EffectClock::new(rules(64));
    let mut shown: u128 = 0;
    let mut run: u64 = 0;
    // A million images, the rate of the display changing every thousand.
    let counted = allocation_counter::measure(|| {
        for image in 0..1_000_000_u64 {
            let rate = mixed[(image / 1000) as usize % mixed.len()];
            let span = image_of(rate, image);
            shown += u128::from(span.0);
            run += u64::from(clock.advance(span));
        }
    });
    assert_eq!(counted.count_total, 0, "nothing allocated");
    assert_eq!(run, truth(shown), "every step once");
    assert_eq!(clock.given_up(), 0);
    assert_eq!(clock.now().value, i64::try_from(run).unwrap_or(i64::MAX));

    // Paused, by itself or with the game: no effect time passes, then it goes on exactly.
    let mut clock = EffectClock::new(rules(64));
    let frame = Nanos(NS_PER_SECOND / 100);
    let mut steps = 0_u64;
    for image in 0..300_u32 {
        match image {
            100 => clock.pause(),
            150 => clock.resume(),
            200 => clock.set_game_paused(true),
            250 => clock.set_game_paused(false),
            _ => {}
        }
        steps += u64::from(clock.advance(frame));
    }
    assert_eq!(steps, truth(u128::from(frame.0) * 200));
    // A game paused that the rules do not follow holds nothing.
    let mut free = EffectClock::new(EffectClockRules {
        follow_game_pause: false,
        ..rules(64)
    });
    free.set_game_paused(true);
    assert_eq!(free.advance(Nanos(NS_PER_SECOND)), 60);

    // At half speed, half the steps, exactly, over a long run.
    let mut half = EffectClock::new(rules(64));
    half.set_scale(0.5);
    let steps: u64 = (0..10_000).map(|_| u64::from(half.advance(frame))).sum();
    assert_eq!(steps, truth(u128::from(frame.0) * 10_000 / 2));

    // A skip elapses its steps without running them; a prewarm runs its own; the ages follow.
    let mut clock = EffectClock::new(rules(4));
    let born = clock.now();
    clock.skip(RationalTime::new(2, Rate::new_const(1, 1)));
    assert_eq!(clock.age(born).value, 120);
    assert_eq!(
        clock.prewarm(RationalTime::new(1, Rate::new_const(2, 1))),
        30
    );
    assert_eq!(clock.age(born).value, 150);
    // A long image runs the most, gives up the rest, and says it.
    assert_eq!(clock.advance(Nanos(NS_PER_SECOND)), 4);
    assert_eq!(clock.given_up(), 56);
    assert_eq!(clock.age(born).value, 210, "time given up is still elapsed");
}

/// The effect steps of each of `images` images of a display at `rate`, driven in `lockstep`.
fn lockstep_steps(rate: Rate, images: u64) -> Vec<u32> {
    let mut clock = EffectClock::new(rules(64));
    (0..images)
        .map(|n| clock.advance(image_of(rate, n)))
        .collect()
}

#[test]
fn effect_clock_lockstep_is_a_function_of_image_number() {
    let film = Rate::new_const(24_000, 1001);
    let images = 100_000;
    let steps = lockstep_steps(film, images);
    // The steps by image `n`: those the rational ratio of the two rates gives, exactly,
    // including where an effect step and an image start together (every 400 images here).
    let mut total = 0_u64;
    for (n, due) in steps.iter().enumerate() {
        total += u64::from(*due);
        let images = (n + 1) as u128;
        let exact = images * u128::from(film.den()) * u128::from(EFFECTS.num())
            / (u128::from(film.num()) * u128::from(EFFECTS.den()));
        assert_eq!(u128::from(total), exact, "image {n}");
    }
    // The same at every launch.
    assert_eq!(lockstep_steps(film, images), steps);
}

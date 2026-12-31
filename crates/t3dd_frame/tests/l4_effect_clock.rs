//! The clock of the effects (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.17, §12): no effect step lost or counted
//! twice over a million images at mixed rates, through a pause, a scale, a skip and a prewarm;
//! on a display driven in `lockstep`, the steps of an image a function of its number alone; an
//! effect time that never goes back when the rate of the effects changes.

use t3dd_base::test_support::allocations_of;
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

/// The effect steps whose whole span `ns` of effect time covers, by the rule of the rate,
/// computed at once.
fn truth(ns: u128) -> u64 {
    EFFECTS.index_at_ns(u64::try_from(ns).unwrap_or(u64::MAX))
}

/// `steps` effect steps of the tests, as an effect time.
fn steps(steps: i64) -> RationalTime {
    RationalTime::new(steps, EFFECTS)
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
    let counted = allocations_of!(|| {
        for image in 0..1_000_000_u64 {
            let rate = mixed[(image / 1000) as usize % mixed.len()];
            let span = image_of(rate, image);
            shown += u128::from(span.0);
            run += u64::from(clock.advance(span));
        }
    });
    assert_eq!(counted, 0, "nothing allocated");
    assert_eq!(run, truth(shown), "every step once");
    assert_eq!(clock.given_up(), 0);
    // The effect time is the start of the step under way, to the nanosecond.
    assert_eq!(
        u128::try_from(clock.now().value).ok(),
        Some(EFFECTS.instant_ns(run))
    );

    // Paused, by itself or with the game: no effect time passes, then it goes on exactly.
    let mut clock = EffectClock::new(rules(64));
    let frame = Nanos(NS_PER_SECOND / 100);
    let mut run = 0_u64;
    for image in 0..300_u32 {
        match image {
            100 => clock.pause(),
            150 => clock.resume(),
            200 => clock.set_game_paused(true),
            250 => clock.set_game_paused(false),
            _ => {}
        }
        run += u64::from(clock.advance(frame));
    }
    assert_eq!(run, truth(u128::from(frame.0) * 200));
    // A game paused that the rules do not follow holds nothing.
    let mut free = EffectClock::new(EffectClockRules {
        follow_game_pause: false,
        ..rules(64)
    });
    free.set_game_paused(true);
    assert_eq!(free.advance(Nanos(NS_PER_SECOND)), 60);
    // A step whose instant is not a whole nanosecond is due at its instant rounded down, as
    // the rate counts it, never a nanosecond later.
    let mut exact = EffectClock::new(rules(64));
    let first = u64::try_from(EFFECTS.instant_ns(1)).unwrap_or(u64::MAX);
    assert_eq!(exact.advance(Nanos(first - 1)), 0);
    assert_eq!(exact.advance(Nanos(1)), 1);

    // At half speed, half the steps, exactly, over a long run.
    let mut half = EffectClock::new(rules(64));
    half.set_scale(0.5);
    let run: u64 = (0..10_000).map(|_| u64::from(half.advance(frame))).sum();
    assert_eq!(run, truth(u128::from(frame.0) * 10_000 / 2));

    // A skip elapses its steps without running them; a prewarm runs its own; the ages follow.
    let mut clock = EffectClock::new(rules(4));
    let born = clock.now();
    clock.skip(RationalTime::new(2, Rate::new_const(1, 1)));
    assert_eq!(clock.age(born), steps(120));
    assert_eq!(
        clock.prewarm(RationalTime::new(1, Rate::new_const(2, 1))),
        30
    );
    assert_eq!(clock.age(born), steps(150));
    // A long image runs the most, gives up the rest, and says it.
    assert_eq!(clock.advance(Nanos(NS_PER_SECOND)), 4);
    assert_eq!(clock.given_up(), 56);
    assert_eq!(
        clock.age(born),
        steps(210),
        "time given up is still elapsed"
    );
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

#[test]
fn effect_time_never_goes_back_when_its_rate_changes() {
    let seconds = |hundredths: i64| RationalTime::new(hundredths, Rate::whole(100));
    let at = |hz: u32| EffectClockRules {
        rate: Rate::whole(hz),
        ..rules(1_000)
    };
    let mut clock = EffectClock::new(rules(1_000));
    assert_eq!(clock.advance(Nanos(NS_PER_SECOND)), 60);
    assert_eq!(clock.now(), seconds(100));
    let born = clock.now();
    // Faster: the time reached is kept, the steps of the new rate count from it.
    clock.set_rules(at(120));
    assert_eq!(clock.now(), seconds(100));
    assert_eq!(clock.advance(Nanos(NS_PER_SECOND / 2)), 60);
    assert_eq!(clock.now(), seconds(150));
    assert_eq!(clock.age(born), seconds(50));
    // Slower, to a rate whose steps do not divide the time reached: kept as well.
    clock.set_rules(at(7));
    assert_eq!(clock.now(), seconds(150));
    assert_eq!(clock.advance(Nanos(NS_PER_SECOND)), 7);
    assert_eq!(clock.now(), seconds(250));
    assert_eq!(clock.age(born), seconds(150));
    // Back to 60 within a step of 7: the part of that step already elapsed, 50 ms, is kept.
    assert_eq!(clock.advance(Nanos(NS_PER_SECOND / 20)), 0);
    clock.set_rules(at(60));
    assert_eq!(clock.now(), seconds(250));
    assert_eq!(clock.advance(Nanos(NS_PER_SECOND / 100)), 3);
    assert_eq!(clock.now(), seconds(255));
    assert_eq!(clock.age(born), seconds(155));
    // At any rate and any image, the effect time never goes back.
    let mut before = clock.now();
    for image in 0..10_000_u32 {
        if image % 97 == 0 {
            clock.set_rules(at([24, 60, 144, 7][(image / 97) as usize % 4]));
        }
        let _ = clock.advance(Nanos(NS_PER_SECOND / 90));
        let now = clock.now();
        assert!(now >= before, "image {image}");
        before = now;
    }
}

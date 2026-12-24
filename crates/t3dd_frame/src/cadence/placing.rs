//! Where the images of a stage that feeds consumers fall between the steps of the main track
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PC.5): the state `ImageInput::place_image` keeps from one image to the next. It lives in the
//! owned input of the stage, made off the image at the first inscription of a consumer: it
//! survives an exchange of the graph of the image, and needs no lock.
//!
//! The delay is always measured where the steps follow the real time; elsewhere
//! (`as_fast_as_possible`, `lockstep`, `external`) the images show the newest step. The cadence
//! of the display is not known here, and locking the phase of the steps on the images asks the
//! conductor's part.

use t3dd_base::{Nanos, Rate, SimInstant, TrackId};
use t3dd_reflect::Reflect;
use t3dd_settings::{PublishedCopies, ReloadTarget, SettingSetDecl};

use super::{CadenceInputs, OutputCadence, StageRules, choose_cadence};
use crate::clock::{RealAnchor, SimClock, SimStep};
use crate::conductor::{ImageShown, OutputId};
use crate::interp::{DisplayInstant, InterpolationMode};
use crate::pacing::DisplayCadence;
use crate::ring::FrameSlot;
use crate::settings::{
    FrameCadenceSettings, FrameInterpolationBlendSettings, FrameInterpolationSettings,
};
use crate::track::FrameError;

/// Fixed (structure): the instant of an image nothing places, no step received or no consumer:
/// the start of the simulated time, at the end of its step, so that a consumer shows the last
/// state it holds.
pub(crate) const UNPLACED: DisplayInstant = DisplayInstant {
    tau: SimInstant(0),
    fraction: 1.0,
};

/// Fixed (format): the resource whose reload reserves the rings of the delays anew
/// (`frame.interpolation.delay_window_ticks`), as its declaration names it.
pub(crate) const DELAY_WINDOW: ReloadTarget = ReloadTarget::Resource("delay_window");

/// Fixed (structure): the cadence of a display nobody says, a period of 0: the case is always
/// that of the delay measured.
const UNKNOWN_DISPLAY: DisplayCadence = DisplayCadence {
    nominal_ns: 0,
    variable_range: None,
};

/// What places the images of one output stage between the steps of the main track: its cadence,
/// the newest step received with its anchor, the rules read, and whether an image ahead of that
/// step raised the delay already.
#[derive(Debug)]
pub struct ImagePlacing {
    output: OutputId,
    cadence: OutputCadence,
    rules: StageRules,
    steps: Rate,
    track: Option<TrackId>,
    /// The newest step received and its anchor, none when it does not follow the real time.
    newest: Option<(SimClock, Option<RealAnchor>)>,
    /// The image before was ahead of the newest step: this one raises the delay.
    raise_due: bool,
    /// The newest step received had its raise.
    raised: bool,
    /// The journal said the mode refused; lowered by a mode taken.
    refusal_said: bool,
}

impl ImagePlacing {
    /// The placing of the images of `output`, under the rules its `copies` hold, for steps at
    /// `steps`: the ring of the delays is reserved now, off the image. A mode forced that this
    /// display does not allow starts by the rule `auto`, said once.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`: a rule of the delay out of the range of its setting.
    pub(crate) fn new(
        output: OutputId,
        copies: &PublishedCopies,
        steps: Rate,
    ) -> Result<Self, FrameError> {
        let rules = rules_of(copies);
        let (choice, refused) = match choose_cadence(&inputs(&rules, steps)) {
            Ok(choice) => (choice, None),
            Err(refused) => {
                let auto = StageRules {
                    mode: InterpolationMode::Auto,
                    ..rules
                };
                (choose_cadence(&inputs(&auto, steps))?, Some(refused))
            }
        };
        let mut placing = Self {
            output,
            cadence: OutputCadence::new(choice, rules.delay, step_ns(steps))?,
            rules,
            steps,
            track: None,
            newest: None,
            raise_due: false,
            raised: false,
            refusal_said: false,
        };
        if let Some(refused) = refused {
            placing.say_refusal(&refused);
        }
        Ok(placing)
    }

    /// Reads whole the rules `copies` hold, at the real instant `now`: at an inscription, the
    /// changes of the images without a consumer having been read by no one. Off the image.
    pub(crate) fn read_again(&mut self, copies: &PublishedCopies, now: Nanos) {
        let rules = rules_of(copies);
        if rules != self.rules {
            self.take_rules(rules, copies, now);
            self.reload_window();
        }
    }

    /// Whether the rules read hold another window than the ring of the delays was reserved for:
    /// the reload of the window ran, and the ring waits to be reserved anew off the image.
    #[inline]
    pub(crate) fn window_moved(&self) -> bool {
        self.rules.delay.window_ticks != self.cadence.meter().rules().window_ticks
    }

    /// Reserves the ring of the delays anew for the window of the rules read, the delay of
    /// display kept, so that the image does not jump. Off the image: it allocates. Nothing when
    /// the window did not move.
    pub(crate) fn reload_window(&mut self) {
        // The window was checked with the rules (`take_rules`): never refused here.
        let _ = self
            .cadence
            .meter_mut()
            .reload_window(self.rules.delay.window_ticks);
    }

    /// The steps the ring of the delays holds.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn window_ticks(&self) -> u32 {
        self.cadence.meter().rules().window_ticks
    }

    /// Places the image that starts at the real instant `at`: the rules its buffers changed
    /// taken, the delay of each step of the main track in `taken` measured, then the instant, and
    /// what the history says of it. `main` is the main track and the rate of its steps. `None`
    /// before the first step. When the newest step does not follow the real time (no anchor), the
    /// instant is its end: the real time says nothing of where the steps are. An image ahead of
    /// the newest step raises the delay at the next one, once per step received: a scene at rest
    /// never raises it without end. No allocation: one record per step, and the cadence's own
    /// work.
    pub(crate) fn place(
        &mut self,
        (track, steps): (TrackId, Rate),
        at: Nanos,
        taken: &[FrameSlot],
        copies: &PublishedCopies,
    ) -> Option<(DisplayInstant, ImageShown)> {
        if steps != self.steps {
            self.steps = steps;
            self.cadence.meter_mut().set_step(step_ns(steps));
        }
        if let Some(rules) = self.rules.read_changed(copies) {
            self.take_rules(rules, copies, at);
        }
        if self.track != Some(track) {
            // Another main track counts another time: nothing of the one before places it.
            self.track = Some(track);
            self.newest = None;
            self.raise_due = false;
            self.cadence.forget_steps();
        }
        let starved = core::mem::take(&mut self.raise_due);
        for slot in taken.iter().filter(|slot| slot.track() == track) {
            self.cadence.take_slot(slot, at);
            if let Some(step) = slot.step_index().last() {
                self.newest = Some((step.clock, step.real));
                self.raised = false;
            }
        }
        let (newest, real) = self.newest?;
        let instant = self.cadence.instant(at, real, newest, starved);
        if instant.tau > newest.end && !self.raised {
            self.raised = true;
            self.raise_due = true;
        }
        let shown = ImageShown {
            delay_ns: self.cadence.delay_ns(),
            fraction: f64::from(instant.fraction),
            case: self.cadence.choice().case,
            case_changes: self.cadence.changes(),
        };
        Some((instant, shown))
    }

    /// Takes `rules` at the real instant `now` and chooses the mode again; a rule out of its range
    /// keeps the rules before, a mode refused the case before.
    fn take_rules(&mut self, rules: StageRules, copies: &PublishedCopies, now: Nanos) {
        if self.cadence.meter_mut().set_rules(rules.delay).is_err() {
            return;
        }
        self.rules = rules;
        let blend = copy_of::<FrameInterpolationBlendSettings>(
            copies,
            FrameInterpolationBlendSettings::DECL,
        )
        .unwrap_or(&FrameInterpolationBlendSettings::default())
        .ticks_at(self.steps);
        match self
            .cadence
            .choose(&inputs(&self.rules, self.steps), blend, now)
        {
            Ok(_) => self.refusal_said = false,
            Err(refused) => self.say_refusal(&refused),
        }
    }

    /// Says in the journal, once until a mode is taken, that the mode asked is refused and the
    /// case before kept.
    #[cold]
    #[inline(never)]
    fn say_refusal(&mut self, refused: &FrameError) {
        if core::mem::replace(&mut self.refusal_said, true) {
            return;
        }
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the stage {} keeps the case of its images: {}",
            self.output.to_raw(),
            refused.to_string().as_str()
        );
    }
}

/// The nominal length of a step at `steps`, in nanoseconds.
#[inline]
fn step_ns(steps: Rate) -> u64 {
    SimStep::of_rate(steps).duration_ns
}

/// The inputs of the choice of the case under `rules`, for steps at `steps`, the display unknown.
fn inputs(rules: &StageRules, steps: Rate) -> CadenceInputs {
    CadenceInputs {
        display: UNKNOWN_DISPLAY,
        steps,
        may_follow_sim: false,
        mode: rules.mode,
        lock: rules.lock,
        tolerance_ppm: rules.tolerance_ppm,
    }
}

/// The rules `copies` hold, whole, the declared defaults where the stage has no copy of a set.
fn rules_of(copies: &PublishedCopies) -> StageRules {
    StageRules::of(
        copy_of(copies, FrameInterpolationSettings::DECL)
            .unwrap_or(&FrameInterpolationSettings::default()),
        copy_of(copies, FrameCadenceSettings::DECL).unwrap_or(&FrameCadenceSettings::default()),
    )
}

/// The copy of `set` that `copies` hold, read as `T`; `None` when they hold none.
fn copy_of<'a, T: Reflect>(
    copies: &'a PublishedCopies,
    set: &'static SettingSetDecl,
) -> Option<&'a T> {
    copies
        .get(set)
        .and_then(|copy| t3dd_reflect::value_as::<T>(copy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{RateAnchor, SimSpeed};
    use crate::conductor::ImageInput;
    use crate::step::tests::settings::TrialSettings;
    use t3dd_base::test_support::{allocations_of, name_key};
    use t3dd_base::{TickIndex, tick_at};
    use t3dd_settings::test_support::project_swap;
    use t3dd_settings::{PublishTarget, SettingValue, SettingsPublisher};

    /// The rate of the steps.
    const STEPS: Rate = Rate::whole(120);

    /// The real instant the first step is due at.
    const START: Nanos = Nanos(1_000_000_000);

    /// How long after it is due a step is published: past the shortest time from a step due to an
    /// image at the rates of the tests, so that an image placed without the delay passes the steps.
    const PUBLISHED_AFTER_NS: u64 = 2_000_000;

    /// The steps a slot of the tests holds, and how far an image may show behind the newest one.
    const SLOT_STEPS: usize = 4;

    /// The images of a run.
    const IMAGES: u64 = 480;

    /// The stage of the tests.
    const OUTPUT: OutputId = OutputId::from_raw(0);

    /// The main track of the tests: when its steps are due, and the next one to publish.
    struct Track {
        steps: RateAnchor,
        /// The steps before the last change of their rate.
        before: RateAnchor,
        real: RealAnchor,
        /// Whether its steps follow the real time: their slots say their anchor.
        follows: bool,
        next: u64,
    }

    impl Track {
        fn new() -> Self {
            Self {
                steps: RateAnchor::at_birth(STEPS),
                before: RateAnchor::at_birth(STEPS),
                real: RealAnchor {
                    tick: TickIndex(0),
                    sim: SimInstant(0),
                    real: START,
                    speed: SimSpeed::NORMAL,
                },
                follows: true,
                next: 0,
            }
        }

        /// The slot of the steps before `until` published by `now` and not taken yet, if any.
        fn slot(&mut self, now: Nanos, until: u64) -> Option<FrameSlot> {
            let mut slot = FrameSlot::new(TrackId::MAIN, SLOT_STEPS);
            slot.restart(TickIndex(self.next));
            let mut slot = slot.anchored(self.follows.then_some(self.real));
            while self.next < until {
                let clock = SimClock::of_tick(self.steps, TickIndex(self.next));
                if self.real.real_at(clock.start).0 + PUBLISHED_AFTER_NS > now.0 {
                    break;
                }
                assert!(slot.close_tick(clock).is_ok(), "the slot holds its steps");
                self.next += 1;
            }
            (slot.ticks() > 0).then_some(slot)
        }

        /// The track runs again at `now` after a pause: its next step is due then, its simulated
        /// time gone on from where it stopped.
        fn resume(&mut self, now: Nanos) {
            let tick = TickIndex(self.next);
            self.real = RealAnchor {
                tick,
                sim: SimClock::of_tick(self.steps, tick).start,
                real: now,
                ..self.real
            };
        }

        /// The track goes at `speed` from `now` on, its steps at `steps`: its next step is due then,
        /// as the clock of a track anchors it anew.
        fn go_at(&mut self, speed: SimSpeed, steps: Rate, now: Nanos) {
            self.resume(now);
            self.real.speed = speed;
            self.before = self.steps;
            self.steps = self.steps.moved_to(TickIndex(self.next), steps);
        }

        /// Where `tau` falls in the step that holds it, 1 past the last one published.
        fn fraction_of(&self, tau: SimInstant) -> f32 {
            if tau >= self.published_to() {
                return 1.0;
            }
            let of = if tau < self.steps.instant {
                self.before
            } else {
                self.steps
            };
            let clock = SimClock::of_tick(of, tick_at(of, tau));
            ((tau.0 - clock.start.0) as f64 / (clock.end.0 - clock.start.0) as f64) as f32
        }

        /// The end of the newest step published.
        fn published_to(&self) -> SimInstant {
            SimClock::of_tick(self.steps, TickIndex(self.next)).start
        }
    }

    /// A placing under the declared rules.
    fn placing() -> ImagePlacing {
        ImagePlacing::new(OUTPUT, &PublishedCopies::default(), STEPS)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    /// The start of image `image` of a stage at `images` a second.
    fn start_of(image: u64, images: Rate) -> Nanos {
        let after = u64::try_from(images.instant_ns(image)).unwrap_or(u64::MAX);
        Nanos(START.0.saturating_add(after))
    }

    /// Another main track counts another time: what the images showed of the one before holds
    /// nothing of it.
    #[test]
    fn another_main_track_forgets_what_the_one_before_showed() {
        let copies = PublishedCopies::default();
        let (mut track, mut placing) = (Track::new(), placing());
        let at = Nanos(START.0 + PUBLISHED_AFTER_NS);
        let slot = track.slot(at, 1);
        let placed = placing.place((TrackId::MAIN, STEPS), at, slot.as_slice(), &copies);
        assert!(placed.is_some() && placing.cadence.shown.is_some());
        let other = TrackId::from_raw(TrackId::MAIN.to_raw() + 1);
        assert!(placing.place((other, STEPS), at, &[], &copies).is_none());
        assert_eq!(placing.cadence.shown, None);
    }

    /// At 60, 90, 144 and 240 images a second against 120 steps, each image shows a later instant
    /// than the one before, never past the newest step and never far behind it.
    #[test]
    fn the_placed_instant_never_goes_back() {
        let copies = PublishedCopies::default();
        for hz in [60, 90, 144, 240] {
            let (mut track, mut placing) = (Track::new(), placing());
            let mut before = SimInstant(0);
            for image in 0..IMAGES {
                let at = start_of(image, Rate::whole(hz));
                let slot = track.slot(at, u64::MAX);
                let Some((instant, _)) =
                    placing.place((TrackId::MAIN, STEPS), at, slot.as_slice(), &copies)
                else {
                    assert_eq!(track.next, 0, "{hz}: placed from the first step on");
                    continue;
                };
                let tau = instant.tau;
                assert!(
                    tau > before || (tau == before && before.0 == 0),
                    "{hz}: image {image} shows {} after {}",
                    tau.0,
                    before.0
                );
                assert!(
                    tau <= track.published_to(),
                    "{hz}: image {image} past every step"
                );
                before = tau;
            }
            let behind = track.published_to().0 - before.0;
            assert!(
                behind < SLOT_STEPS as u64 * step_ns(STEPS),
                "{hz}: {behind} ns behind the newest step"
            );
        }
    }

    /// A track that falls asleep: over a hundred images without a step, the delay rises once, then
    /// comes back to what it was.
    #[test]
    fn an_asleep_track_raises_the_delay_once() {
        let copies = PublishedCopies::default();
        let (mut track, mut placing) = (Track::new(), placing());
        let played = IMAGES / 2;
        let mut delays = Vec::new();
        for image in 0..played + 100 {
            let at = start_of(image, STEPS);
            let slot = track.slot(at, played);
            let placed = placing.place((TrackId::MAIN, STEPS), at, slot.as_slice(), &copies);
            if image >= played
                && let Some((_, shown)) = placed
            {
                delays.push(shown.delay_ns);
            }
        }
        assert_eq!(delays.len(), 100, "an image a period, asleep or not");
        let rises = delays
            .windows(2)
            .filter(|pair| matches!(pair, [before, after] if after > before))
            .count();
        assert_eq!(rises, 1, "one raise for the last step received: {delays:?}");
        assert_eq!(delays.first(), delays.last(), "the delay came back");
    }

    /// A track paused, then resumed: what the images show, the state at the instant held at the end
    /// of the newest step, neither goes back nor jumps at the resume.
    #[test]
    fn what_is_shown_goes_on_evenly_after_a_pause() {
        let copies = PublishedCopies::default();
        let (mut track, mut placing) = (Track::new(), placing());
        let images = Rate::whole(144);
        let (paused, resumed) = (IMAGES / 2, IMAGES);
        let (mut most, mut shown) = (u64::MAX, SimInstant(0));
        let mut before = start_of(0, images);
        let mut ahead = false;
        for image in 0..IMAGES * 2 {
            let at = start_of(image, images);
            if image == paused {
                most = track.next;
            } else if image == resumed {
                track.resume(at);
                most = u64::MAX;
            }
            let slot = track.slot(at, most);
            let placed = placing.place((TrackId::MAIN, STEPS), at, slot.as_slice(), &copies);
            let Some((instant, _)) = placed else {
                continue;
            };
            let now = instant.tau.min(track.published_to());
            ahead |= instant.tau > now;
            assert!(now >= shown, "image {image}: {} after {}", now.0, shown.0);
            // The time between the images, what the delay may move in one, and a nanosecond.
            let slew = step_ns(STEPS) / u64::from(placing.rules.delay.slew_fraction);
            let span = at.0 - before.0 + slew + 1;
            assert!(
                now.0 - shown.0 <= span || shown.0 == 0,
                "image {image}: from {} to {}",
                shown.0,
                now.0
            );
            (shown, before) = (now, at);
        }
        assert!(ahead, "the pause left the instant past the newest step");
        let end = track.published_to().0;
        assert!(
            shown.0 + SLOT_STEPS as u64 * step_ns(STEPS) > end,
            "it goes on"
        );
    }

    /// The speed or the rate of the track changed while it runs: the images go on through it, none
    /// held at the step the new anchor starts from, none ahead of it by the delay of display.
    #[test]
    fn what_is_shown_goes_on_through_a_new_speed_or_rate() {
        let copies = PublishedCopies::default();
        let half = SimSpeed::new(0.5).unwrap_or(SimSpeed::NORMAL);
        let fast = SimSpeed::new(1.5).unwrap_or(SimSpeed::NORMAL);
        let sixty = Rate::whole(60);
        for (speed, steps) in [(half, STEPS), (fast, STEPS), (SimSpeed::NORMAL, sixty)] {
            for hz in [60, 144] {
                let images = Rate::whole(hz);
                let (mut track, mut placing) = (Track::new(), placing());
                let (mut before, mut rate) = (None, STEPS);
                for image in 0..IMAGES {
                    let at = start_of(image, images);
                    if image == IMAGES / 2 {
                        // Just before an image, which takes the step due then: the delay of
                        // display puts it before the new anchor, and the next image too.
                        track.go_at(speed, steps, Nanos(at.0 - PUBLISHED_AFTER_NS));
                        rate = steps;
                    }
                    let slot = track.slot(at, u64::MAX);
                    let placed = placing.place((TrackId::MAIN, rate), at, slot.as_slice(), &copies);
                    let Some((instant, _)) = placed else {
                        continue;
                    };
                    let now = instant.tau.min(track.published_to());
                    if image > IMAGES / 4 {
                        let of_step = track.fraction_of(instant.tau);
                        assert!(
                            (instant.fraction - of_step).abs() < 1.0e-3,
                            "{speed:?}, {steps:?}, {hz}: image {image} is {} in its step, not {of_step}",
                            instant.fraction
                        );
                    }
                    // The settling of the first images aside.
                    if let Some(shown) = before.replace(now)
                        && image > IMAGES / 4
                    {
                        assert!(
                            now > shown,
                            "{speed:?}, {steps:?}, {hz}: image {image} held at {}",
                            now.0
                        );
                        // An image at the fastest speed, the delay moved, and the step the new
                        // anchor makes due at once.
                        let period = at.0 - start_of(image - 1, images).0;
                        let most = fast.sim_span(period) + 2 * step_ns(STEPS);
                        assert!(
                            now.0 - shown.0 <= most,
                            "{speed:?}, {steps:?}, {hz}: image {image} jumps by {}",
                            now.0 - shown.0
                        );
                    }
                }
            }
        }
    }

    /// The steps of the tests an image of a run as fast as possible receives.
    const FAST_STEPS: u64 = 3;

    /// A track that leaves the real time, its steps played as fast as they can, then follows it
    /// again: meanwhile each image shows the end of the newest step, whatever the real time says,
    /// and no image goes back, neither when the steps leave the real time nor when they come back.
    #[test]
    fn steps_off_the_real_time_show_the_newest() {
        let copies = PublishedCopies::default();
        let (mut track, mut placing) = (Track::new(), placing());
        let images = Rate::whole(60);
        let (left, back) = (IMAGES / 4, IMAGES / 2);
        let mut shown = SimInstant(0);
        for image in 0..IMAGES {
            let at = start_of(image, images);
            if image == back {
                track.resume(at);
            }
            track.follows = !(left..back).contains(&image);
            let slot = if track.follows {
                track.slot(at, u64::MAX)
            } else {
                // Every step asked is due long before.
                track.slot(Nanos(u64::MAX), track.next + FAST_STEPS)
            };
            let placed = placing.place((TrackId::MAIN, STEPS), at, slot.as_slice(), &copies);
            let Some((instant, said)) = placed else {
                continue;
            };
            if !track.follows {
                assert_eq!(
                    (instant.tau, instant.fraction, said.delay_ns),
                    (track.published_to(), 1.0, 0),
                    "image {image}: the newest step"
                );
            }
            let now = instant.tau.min(track.published_to());
            assert!(now >= shown, "image {image}: {} after {}", now.0, shown.0);
            shown = now;
        }
        let end = track.published_to().0;
        assert!(
            shown.0 + SLOT_STEPS as u64 * step_ns(STEPS) > end,
            "the images follow the real time again"
        );
    }

    /// The copies of a stage whose mode the project just wrote to `mode`, the change said.
    fn copies_written(settings: &mut TrialSettings, mode: InterpolationMode) -> PublishedCopies {
        let stage = "wall";
        let mut copies = settings.output_born(stage);
        copies.clear_changed();
        let written = (
            FrameInterpolationSettings::MODE_NAME,
            SettingValue::Choice(mode as u16),
        );
        let mut version = settings.applied(|index, made| project_swap(index, &[written], made));
        let mut delta = version
            .take_delta(PublishTarget::Output(name_key(stage)))
            .unwrap_or_else(|| panic!("the version holds the stage"));
        copies.apply_delta(&mut delta);
        copies
    }

    /// What the image does of the cadence — its rules read again, its mode chosen again and
    /// blended to, the steps taken measured, its instant — allocates nothing once warm, the steps
    /// off the real time included.
    #[test]
    fn cadence_wiring_allocates_nothing_once_warm() {
        let mut settings = TrialSettings::of(&[
            ("frame", FrameInterpolationSettings::DECL),
            ("frame", FrameCadenceSettings::DECL),
        ]);
        let latest = copies_written(&mut settings, InterpolationMode::Latest);
        let measured = copies_written(&mut settings, InterpolationMode::Interpolate);
        let still = PublishedCopies::default();
        let (mut track, mut placing) = (Track::new(), placing());
        let mut allocations = 0;
        for image in 0..IMAGES {
            let at = start_of(image, STEPS);
            // A mode written now and then, each a blend; the steps off the real time for a while.
            let copies = match image % 40 {
                10 => &latest,
                30 => &measured,
                _ => &still,
            };
            track.follows = image % 100 < 80;
            let slot = track.slot(at, u64::MAX);
            let counted = allocations_of!(|| {
                let _ = placing.place((TrackId::MAIN, STEPS), at, slot.as_slice(), copies);
            });
            if image > SLOT_STEPS as u64 {
                allocations += counted;
            }
        }
        assert_eq!(allocations, 0);
        assert!(placing.cadence.changes() > 0, "the modes were taken");
        assert!(placing.cadence.meter().measured() > 0, "steps were taken");
    }

    /// The window written: the ring of the delays is reserved anew only when told off the image,
    /// the delay of display kept from one ring to the next.
    #[test]
    fn a_new_window_keeps_the_delay() {
        let copies = PublishedCopies::default();
        let (mut track, mut placing) = (Track::new(), placing());
        let images = Rate::whole(144);
        let mut shown = |placing: &mut ImagePlacing, image| {
            let at = start_of(image, images);
            let slot = track.slot(at, u64::MAX);
            placing
                .place((TrackId::MAIN, STEPS), at, slot.as_slice(), &copies)
                .map(|(_, shown)| shown.delay_ns)
        };
        let mut before = None;
        for image in 0..IMAGES {
            before = shown(&mut placing, image);
        }
        let mut rules = placing.rules;
        rules.delay.window_ticks /= 2;
        placing.take_rules(rules, &copies, start_of(IMAGES, images));
        assert!(placing.window_moved(), "the ring waits for its reserve");
        assert_ne!(placing.window_ticks(), rules.delay.window_ticks);
        placing.reload_window();
        assert!(!placing.window_moved());
        assert_eq!(placing.window_ticks(), rules.delay.window_ticks);
        let slew = step_ns(STEPS) / u64::from(rules.delay.slew_fraction);
        let after = shown(&mut placing, IMAGES);
        let moved = before
            .zip(after)
            .map(|(before, after)| after.abs_diff(before));
        assert!(
            moved.is_some_and(|moved| moved <= slew),
            "the delay goes on from {before:?}: {after:?}"
        );
    }

    /// A stage without a consumer holds no state of a cadence, and its image says nothing to the
    /// history.
    #[test]
    fn a_window_without_consumer_places_nothing() {
        let account = t3dd_alloc::declare_account("test.frame.placing")
            .unwrap_or_else(|_| panic!("an account"));
        let mut input =
            ImageInput::new(OUTPUT, PublishedCopies::default(), 1, (1, 1, (account, 1)));
        let at = start_of(1, STEPS);
        input.request.at = at;
        input.main = Some((TrackId::MAIN, STEPS));
        input.taken.extend(Track::new().slot(at, u64::MAX));
        assert_eq!(input.taken.len(), 1, "the image took a slot");
        assert_eq!(input.place_image(), UNPLACED);
        assert!(input.placing.is_none(), "no state of a cadence");
        assert!(input.shown().is_none(), "nothing for the history");
    }

    /// `follow_sim` forced, which a display of unknown cadence does not allow: the images keep the
    /// case before, and it is said once until a mode is taken.
    #[test]
    fn follow_sim_forced_keeps_the_case_before() {
        let copies = PublishedCopies::default();
        let mut placing = placing();
        let before = placing.cadence.choice();
        let asked = |mode| StageRules {
            mode,
            ..StageRules::default()
        };
        placing.take_rules(asked(InterpolationMode::FollowSim), &copies, START);
        assert_eq!(placing.cadence.choice(), before);
        assert!(placing.refusal_said, "the journal says it");
        placing.take_rules(asked(InterpolationMode::Latest), &copies, START);
        assert_eq!(placing.cadence.choice().mode, InterpolationMode::Latest);
        assert!(!placing.refusal_said, "a mode taken lowers it");
    }
}

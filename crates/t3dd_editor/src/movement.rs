//! Whether the images of the main window follow one another, as only their painter knows: the editor
//! draws an image when something changed, so the time since the one before is that of an image in a
//! movement, and nothing after a rest. Said to the engine with each image
//! ([`t3dd_present::Lead`]), whose measures and history leave a rest out.
//!
//! An image is of a movement when it drew the view, or answers what a person does. It follows the one
//! before when it was wanted soon enough after it (`editor.debug.follow_ms`): the time the image took
//! to come counts in full, however long, and only the time nobody wanted one is weighed. A person who
//! types leaves a rest between two keys: each image is on time, and none is slow.

use std::time::{Duration, Instant};

use t3dd_present::Lead;

/// What is known of the images handed and of the next one.
#[derive(Debug, Default)]
pub(crate) struct Movement {
    /// When the next image was first wanted, none while nobody does.
    wanted: Option<Instant>,
    /// When a person first did something since the last image, none while nobody did.
    acted: Option<Instant>,
    /// Whether the next image is of a movement.
    moves: bool,
    /// Whether the next image draws the view.
    draws: bool,
    /// When the last image of a movement was handed over.
    last: Option<Instant>,
}

impl Movement {
    /// A person moved the pointer, pressed a key, turned the wheel, heard at `now`: what the editor
    /// makes of it is time of the image it asks.
    pub(crate) fn act(&mut self, now: Instant) {
        self.acted.get_or_insert(now);
    }

    /// An image is wanted at `now`, or none is: what a person did then changed nothing to show.
    pub(crate) fn want(&mut self, wanted: bool, now: Instant) {
        if wanted {
            self.wanted.get_or_insert(now);
        } else {
            self.wanted = None;
            self.acted = None;
        }
    }

    /// Whether an image is wanted and not handed over yet.
    pub(crate) fn waits(&self) -> bool {
        self.wanted.is_some()
    }

    /// The next image is composed, which draws the view or not; whether it is of a movement: one asked
    /// by the editor for itself (a reading shown, the readout at rest) is not.
    pub(crate) fn compose(&mut self, draws_view: bool) -> bool {
        // Kept until it is handed: refused, it is composed again with its view already drawn.
        self.moves |= draws_view || self.acted.is_some();
        self.draws |= draws_view;
        self.moves
    }

    /// What came before the image composed at `now`: work when it follows the last one of the
    /// movement, wanted within `gap` of it; else a rest, the image of no figure when it draws the
    /// interface alone.
    pub(crate) fn lead(&self, now: Instant, gap: Duration) -> Lead {
        let wanted = self.acted.into_iter().chain(self.wanted).min();
        let wanted = wanted.unwrap_or(now);
        let follows = self
            .last
            .is_some_and(|last| wanted.saturating_duration_since(last) <= gap);
        if self.moves && follows {
            Lead::Work
        } else if self.draws {
            Lead::Rest
        } else {
            Lead::Aside
        }
    }

    /// The image composed was handed over at `now`.
    pub(crate) fn hand(&mut self, now: Instant) {
        self.draws = false;
        if std::mem::take(&mut self.moves) {
            self.last = Some(now);
        }
        self.acted = None;
        self.wanted = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Lead, Movement};

    const GAP: Duration = Duration::from_millis(25);

    /// An image wanted at `wanted`, handed at `handed`, in milliseconds from `start`: what it says.
    fn image(
        movement: &mut Movement,
        start: Instant,
        (wanted, handed): (u64, u64),
        draws_view: bool,
    ) -> Lead {
        let at = |millis| start + Duration::from_millis(millis);
        movement.want(true, at(wanted));
        movement.compose(draws_view);
        let lead = movement.lead(at(wanted), GAP);
        movement.hand(at(handed));
        lead
    }

    /// The images of a movement follow one another, a slow one with all its time; the first after a
    /// rest does not, nor those the editor draws for itself. Fault to see failing: a still view said
    /// slow, or a real slowness taken for a rest.
    #[test]
    fn a_slow_image_is_of_the_movement_and_a_still_view_is_at_rest() {
        let start = Instant::now();
        let mut movement = Movement::default();
        assert_eq!(image(&mut movement, start, (0, 1), true), Lead::Rest);
        assert_eq!(image(&mut movement, start, (9, 10), true), Lead::Work);
        // Wanted at once, it took a second.
        assert_eq!(image(&mut movement, start, (12, 1012), true), Lead::Work);
        assert_eq!(image(&mut movement, start, (1020, 1021), true), Lead::Work);
        // The readout and the debugging write their figures: however soon, no image of a movement.
        assert_eq!(
            image(&mut movement, start, (1025, 1026), false),
            Lead::Aside
        );
        assert_eq!(
            image(&mut movement, start, (1226, 1227), false),
            Lead::Aside
        );
        // The view moves again, well after.
        assert_eq!(image(&mut movement, start, (1500, 1501), true), Lead::Rest);
        assert_eq!(image(&mut movement, start, (1509, 1510), true), Lead::Work);
    }

    /// Keys typed one after the other rest between them, the hand of a pointer does not; the time the
    /// editor takes to answer what a person did is time of its image. Fault to see failing: « 5 FPS » in
    /// red while a person types a name, each image being on time.
    #[test]
    fn keys_typed_are_no_slow_images_and_a_slow_answer_is_one() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut movement = Movement::default();
        let mut act = |acted: u64, wanted: u64| {
            movement.act(at(acted));
            movement.want(true, at(wanted));
            movement.compose(false);
            let lead = movement.lead(at(wanted), GAP);
            movement.hand(at(wanted + 3));
            lead
        };
        assert_eq!(act(0, 0), Lead::Aside);
        assert_eq!(act(200, 200), Lead::Aside);
        assert_eq!(act(400, 400), Lead::Aside);
        assert_eq!(
            act(416, 416),
            Lead::Work,
            "a pointer of sixty places a second"
        );
        // Heard at once after the image, answered 200 ms later.
        assert_eq!(act(420, 620), Lead::Work);
    }

    /// What a person does counts for the image it asks alone, and an image refused keeps what it is.
    /// Fault to see failing: the pointer that crossed a still window makes a movement of the next
    /// figure written.
    #[test]
    fn a_gesture_counts_for_its_image_alone() {
        let now = Instant::now();
        let mut movement = Movement::default();
        movement.act(now);
        movement.want(false, now);
        movement.want(true, now);
        assert!(!movement.compose(false), "it changed nothing to show");
        movement.act(now);
        assert!(movement.compose(false));
        assert!(movement.compose(false), "refused, composed again");
        movement.hand(now);
        assert!(!movement.waits());
        movement.want(true, now);
        assert!(!movement.compose(false));
    }
}

//! How the mouse and the keys drive the camera of the view (`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/033-etudes-trillion3d-interface-interaction.md`
//! §5.1, the profile `studio`, the editor's own and the one it opens on): Option and a drag of the
//! left button turn the camera around what it looks at; the middle button, or Shift, Option and
//! the left button, slide the view; Option and a drag of the right button bring it closer; the left
//! button alone walks (up and down the mouse goes forward and back along the floor, left and right
//! it turns the head); the right button alone turns the head where the camera stands. While a
//! button of the mouse is held in the view (the left, or the right alone), the keys of the shortcuts
//! of the flight fly it, by default W or ↑ forward, S or ↓ back, A or ← left, D or → right, E up,
//! Q down, Shift held faster (`command.rs`, the page of the shortcuts gives them others); never
//! with Command or Control held. Out of a flight these letters are the commands' again, or kept by
//! a row the engine has not yet (S, kept by « Échelle »).
//!
//! Every move plays a command (`editor.camera.*`): one call a move of the pointer, one an image of
//! a flight, never more. The rectangle that chooses (Control, Option and the left button) and the
//! other profiles are not here yet.

use std::time::Instant;

use t3dd_platform::{KeyModifiers, KeyPlace};

use crate::command::{Action, SLOTS};
use crate::settings::NavigationSettings;
use crate::space::Camera;

/// A button of the mouse pressed in the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewButton {
    Left,
    Middle,
    Right,
}

/// What a drag in the view does to the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gesture {
    /// It turns around what it looks at.
    Orbit,
    /// It slides in the plane of the view: what the pointer took stays under it.
    Pan,
    /// It comes closer (right and up), or goes farther.
    Dolly,
    /// It walks along the floor and turns its head left and right.
    Walk,
    /// It turns its head where it stands.
    Look,
}

impl Gesture {
    /// What a press of `button` with the keys `held` starts in the view, as the profile `studio`
    /// reads it, the gestures that add a key first: none for Control and Option with the left
    /// button (the rectangle that chooses, not here yet).
    pub(crate) fn of(button: ViewButton, held: KeyModifiers) -> Option<Self> {
        let (option, shift, control) = (
            held.holds(KeyModifiers::ALT),
            held.holds(KeyModifiers::SHIFT),
            held.holds(KeyModifiers::CONTROL),
        );
        Some(match button {
            ViewButton::Left if option && control => return None,
            ViewButton::Left if option && shift => Self::Pan,
            ViewButton::Left if option => Self::Orbit,
            ViewButton::Left => Self::Walk,
            ViewButton::Middle => Self::Pan,
            ViewButton::Right if option => Self::Dolly,
            ViewButton::Right => Self::Look,
        })
    }

    /// Whether the keys of movement fly while `button` holds it: the left button whatever it
    /// does, the right one when it turns the head; never the middle one, nor the right one that
    /// brings the camera closer.
    pub(crate) fn flies(self, button: ViewButton) -> bool {
        match button {
            ViewButton::Left => true,
            ViewButton::Right => self == Self::Look,
            ViewButton::Middle => false,
        }
    }

    /// Whether it waits for the pointer to leave the reach of a click before it moves the camera:
    /// the walk, so that a hand that shakes on a click still chooses.
    pub(crate) fn waits_for_a_drag(self) -> bool {
        self == Self::Walk
    }

    /// The action of a move of the pointer by `moved` pixels (across, down) during it, `scale`
    /// pixels to the point, the view `height` pixels high, for `camera` as it stands: the sense and
    /// the speed of the web editor's navigation, as the settings `rules` give it.
    pub(crate) fn action(
        self,
        moved: (f64, f64),
        (scale, height): (f64, f64),
        camera: &Camera,
        rules: &NavigationSettings,
    ) -> Action {
        let per_point = 1.0 / scale.max(f64::MIN_POSITIVE);
        let points = (moved.0 * per_point, moved.1 * per_point);
        match self {
            // A drag of the whole height a full turn: the world follows the hand.
            Self::Orbit => {
                let turn = rules.orbit_turn_per_height / height.max(f64::MIN_POSITIVE);
                Action::Camera((-moved.0 * turn) as f32, (moved.1 * turn) as f32, 0.0)
            }
            // The point taken at the target stays under the pointer.
            Self::Pan => {
                let per_pixel = f64::from(camera.framed_height()) / height.max(f64::MIN_POSITIVE);
                Action::Slide((-moved.0 * per_pixel) as f32, (moved.1 * per_pixel) as f32)
            }
            // Right and up close in; a diagonal spends both.
            Self::Dolly => Action::Camera(
                0.0,
                0.0,
                ((points.0 - points.1) / rules.dolly_points_per_step) as f32,
            ),
            // The mouse is the head: to the right it turns right; up it goes forward, at the speed
            // of a flight.
            Self::Walk => Action::Look(
                (-points.0 * rules.look_turn_per_point) as f32,
                0.0,
                (-points.1 * f64::from(camera.speed()) * rules.walk_seconds_per_point) as f32,
            ),
            Self::Look => Action::Look(
                (-points.0 * rules.look_turn_per_point) as f32,
                (-points.1 * rules.look_turn_per_point) as f32,
                0.0,
            ),
        }
    }
}

/// A way the keys fly the camera: each the action of a shortcut of the flight (`FLY_WAYS`,
/// `command.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Forward,
    Back,
    Left,
    Right,
    Up,
    Down,
}

t3dd_base::define_choice_table!(pub(crate) Way { Forward, Back, Left, Right, Up, Down });

/// How many ways the keys fly.
const WAY_COUNT: usize = Way::ALL.len();

/// The flight of the camera on the keys: the button of the mouse that holds it (one gesture of
/// the camera at a time: a press of another button starts none); the keys held for each way, one
/// a place of its shortcut at most; when it last stepped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Flight {
    holder: Option<ViewButton>,
    keys: [[Option<KeyPlace>; SLOTS]; WAY_COUNT],
    stepped: Option<Instant>,
}

impl Flight {
    /// The flight held by `button`.
    pub(crate) fn hold(&mut self, button: ViewButton) {
        self.holder = Some(button);
    }

    /// `button` let go: the flight ends if it held it, the keys it held with it.
    pub(crate) fn let_go(&mut self, button: ViewButton) {
        if self.holder == Some(button) {
            *self = Self::default();
        }
    }

    /// The flight ends whatever holds it (the window lost the keys, a button may never come up).
    pub(crate) fn end(&mut self) {
        *self = Self::default();
    }

    /// Whether a button holds the flight: the keys of its shortcuts are the camera's.
    pub(crate) fn held(&self) -> bool {
        self.holder.is_some()
    }

    /// The ways the camera flies, forward, right and up, each -1, 0 or 1, if it flies: a way held
    /// during a flight, two opposite keys cancelling (going nowhere, nothing is played, and no
    /// image is asked for it).
    fn going(&self) -> Option<(f32, f32, f32)> {
        if !self.held() {
            return None;
        }
        let held =
            |way: Way| f32::from(u8::from(self.keys[way.rank()].iter().any(Option::is_some)));
        let ways = (
            held(Way::Forward) - held(Way::Back),
            held(Way::Right) - held(Way::Left),
            held(Way::Up) - held(Way::Down),
        );
        (ways != (0.0, 0.0, 0.0)).then_some(ways)
    }

    /// Whether the camera flies ([`Self::going`]).
    pub(crate) fn flies(&self) -> bool {
        self.going().is_some()
    }

    /// The key at `code`, whose shortcut flies `way`, pressed at `now`: whether the flight takes
    /// it (while a button holds the flight). The way goes on until every key held for it is let
    /// go; a key that repeats is held once. A flight that starts to go somewhere starts its
    /// clock.
    pub(crate) fn key_down(&mut self, way: Way, code: KeyPlace, now: Instant) -> bool {
        if !self.held() {
            return false;
        }
        let was = self.flies();
        let keys = &mut self.keys[way.rank()];
        if !keys.contains(&Some(code))
            && let Some(free) = keys.iter_mut().find(|key| key.is_none())
        {
            *free = Some(code);
        }
        self.restart(was, now);
        true
    }

    /// The key at `code` let go at `now`: the ways no other key holds stop (never taken: the key
    /// let go may come after the flight).
    pub(crate) fn key_up(&mut self, code: KeyPlace, now: Instant) {
        let was = self.flies();
        for key in self.keys.iter_mut().flatten() {
            if *key == Some(code) {
                *key = None;
            }
        }
        self.restart(was, now);
    }

    /// The clock started at `now` when the flight did not fly before (`was`).
    fn restart(&mut self, was: bool, now: Instant) {
        if !was {
            self.stepped = Some(now);
        }
    }

    /// The step of the flight at `now`, at `speed` metres a second (`faster`: Shift held, as the
    /// keyboard says it at this image), since the last: the ways held and the metres along their
    /// sum; none while it goes nowhere.
    /// The longest step and the boost are those of the settings `rules`.
    pub(crate) fn step(
        &mut self,
        now: Instant,
        (speed, faster): (f32, bool),
        rules: &NavigationSettings,
    ) -> Option<Action> {
        let (forward, right, rise) = self.going()?;
        let since = self.stepped.map_or(0.0, |last| {
            now.saturating_duration_since(last)
                .as_secs_f64()
                .min(f64::from(rules.fly_step_most_ms) / crate::readout::MILLI)
        });
        self.stepped = Some(now);
        let boost = if faster { rules.boost_factor } else { 1.0 };
        Some(Action::Fly(
            forward,
            right,
            rise,
            (f64::from(speed) * boost * since) as f32,
        ))
    }
}

/// Whether the key of the boost `key` (`editor.navigation.boost_key`) is held among `held`: a
/// flight goes faster while it is. Held during a flight, Option starts no gesture either: a press
/// during a flight starts none, the gesture under way keeping the mouse.
pub(crate) fn boost_held(key: crate::settings::BoostKey, held: KeyModifiers) -> bool {
    match key {
        crate::settings::BoostKey::Shift => held.holds(KeyModifiers::SHIFT),
        crate::settings::BoostKey::Alt => held.holds(KeyModifiers::ALT),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// The gestures of the profile `studio`: Option and the left button orbit, the left alone walks,
    /// the middle or Shift, Option and the left slide, Option and the right bring closer, the right
    /// alone looks around; Control and Option with the left start nothing here.
    #[test]
    fn each_button_and_its_keys_start_the_gesture_of_the_profile_studio() {
        let none = KeyModifiers::NONE;
        let option = KeyModifiers::ALT;
        let left = ViewButton::Left;
        assert_eq!(Gesture::of(left, none), Some(Gesture::Walk));
        assert_eq!(Gesture::of(left, option), Some(Gesture::Orbit));
        assert_eq!(
            Gesture::of(left, option.with(KeyModifiers::SHIFT, true)),
            Some(Gesture::Pan)
        );
        assert_eq!(
            Gesture::of(left, option.with(KeyModifiers::CONTROL, true)),
            None
        );
        assert_eq!(Gesture::of(ViewButton::Middle, none), Some(Gesture::Pan));
        assert_eq!(Gesture::of(ViewButton::Middle, option), Some(Gesture::Pan));
        assert_eq!(Gesture::of(ViewButton::Right, option), Some(Gesture::Dolly));
        assert_eq!(Gesture::of(ViewButton::Right, none), Some(Gesture::Look));
        // The keys fly under the left button and the right that looks, never the others.
        assert!(Gesture::Walk.flies(left) && Gesture::Orbit.flies(left));
        assert!(Gesture::Look.flies(ViewButton::Right));
        assert!(!Gesture::Dolly.flies(ViewButton::Right));
        assert!(!Gesture::Pan.flies(ViewButton::Middle));
    }

    /// The senses and the speeds of the web editor: a drag of the whole height turns a full turn,
    /// the world following the hand; the walk goes forward as the mouse goes up, a hundred points
    /// as far as a second of flight; the head turns right with the mouse; right and up close in.
    #[test]
    fn a_drag_moves_the_camera_the_way_and_as_fast_as_the_web_editor() {
        let camera = Camera::start();
        let (scale, height) = (2.0, 800.0);
        let rules = NavigationSettings::default();
        let act = |gesture: Gesture, moved| gesture.action(moved, (scale, height), &camera, &rules);
        let Action::Camera(across, up, closer) = act(Gesture::Orbit, (height, 0.0)) else {
            panic!("an orbit turns the camera");
        };
        assert!((f64::from(across) + std::f64::consts::TAU).abs() < 1e-4);
        assert_eq!((up, closer), (0.0, 0.0));
        let Action::Camera(_, up, _) = act(Gesture::Orbit, (0.0, 10.0)) else {
            panic!("an orbit turns the camera");
        };
        assert!(up > 0.0, "dragged down, the camera rises");
        // A hundred points up: a second of flight forward, at the speed of the camera.
        let Action::Look(turn, raise, forward) = act(Gesture::Walk, (0.0, -200.0)) else {
            panic!("a walk");
        };
        assert_eq!((turn, raise), (0.0, 0.0));
        assert!((forward - camera.speed()).abs() < 1e-5, "{forward}");
        let Action::Look(turn, raise, forward) = act(Gesture::Look, (20.0, 20.0)) else {
            panic!("a look");
        };
        assert!(
            turn < 0.0 && raise < 0.0 && forward == 0.0,
            "right and down"
        );
        assert!((f64::from(turn) + 10.0 * rules.look_turn_per_point).abs() < 1e-6);
        let Action::Camera(_, _, closer) = act(Gesture::Dolly, (120.0, 0.0)) else {
            panic!("a dolly");
        };
        assert!((f64::from(closer) - 60.0 / rules.dolly_points_per_step).abs() < 1e-6);
        // A slide of the whole height moves the view by what it frames, against the hand.
        let Action::Slide(right, up) = act(Gesture::Pan, (height, 0.0)) else {
            panic!("a slide");
        };
        assert!((right + camera.framed_height()).abs() < 1e-4 && up == 0.0);
    }

    /// A flight about to start now: the instant it starts, the instant `millis` milliseconds
    /// after it, the default settings of navigation and a flight no key nor button holds.
    fn flight_start() -> (Instant, impl Fn(u64) -> Instant, NavigationSettings, Flight) {
        let start = Instant::now();
        let later = move |millis| start + Duration::from_millis(millis);
        (
            start,
            later,
            NavigationSettings::default(),
            Flight::default(),
        )
    }

    /// The keys fly only while a button holds the flight: out of it they are not taken (S kept
    /// then by a row the engine has not yet); held, they are, each image steps the ways held as
    /// far as the speed for the time passed (Shift faster, as held at the image, never more than
    /// the longest step); the flight ends with the button that holds it, not with another.
    #[test]
    fn the_keys_fly_only_while_a_button_holds_the_flight() {
        let (start, later, rules, mut flight) = flight_start();
        assert!(
            !flight.key_down(Way::Back, KeyPlace::KeyS, start),
            "S is the tool's"
        );
        assert_eq!(flight.step(later(10), (4.0, false), &rules), None);
        flight.hold(ViewButton::Right);
        assert!(flight.key_down(Way::Forward, KeyPlace::KeyW, start));
        assert!(flight.flies());
        let Some(Action::Fly(forward, right, rise, metres)) =
            flight.step(later(50), (4.0, false), &rules)
        else {
            panic!("a step");
        };
        assert_eq!((forward, right, rise), (1.0, 0.0, 0.0));
        assert!((metres - 0.2).abs() < 1e-5, "{metres}");
        assert!(flight.key_down(Way::Down, KeyPlace::KeyQ, later(50)));
        let Some(Action::Fly(_, _, rise, metres)) = flight.step(later(10_050), (4.0, true), &rules)
        else {
            panic!("a step");
        };
        let most =
            4.0 * rules.boost_factor * f64::from(rules.fly_step_most_ms) / crate::readout::MILLI;
        assert!(
            rise < 0.0 && (f64::from(metres) - most).abs() < 1e-4,
            "{metres}"
        );
        flight.key_up(KeyPlace::KeyW, later(10_060));
        // A button that does not hold it let go: nothing ends.
        flight.let_go(ViewButton::Left);
        assert!(flight.flies());
        flight.let_go(ViewButton::Right);
        assert!(!flight.held() && !flight.flies());
        assert_eq!(flight.step(later(10_100), (4.0, false), &rules), None);
    }

    /// Two keys held for one way (W and ↑ forward): one let go, the other still flies it; the
    /// way stops with the last; a key that repeats is let go once.
    #[test]
    fn a_way_goes_on_while_one_of_its_keys_is_held() {
        let start = Instant::now();
        let mut flight = Flight::default();
        flight.hold(ViewButton::Left);
        assert!(flight.key_down(Way::Forward, KeyPlace::KeyW, start));
        assert!(
            flight.key_down(Way::Forward, KeyPlace::KeyW, start),
            "it repeats"
        );
        assert!(flight.key_down(Way::Forward, KeyPlace::ArrowUp, start));
        flight.key_up(KeyPlace::ArrowUp, start);
        assert!(flight.flies(), "W still holds it");
        flight.key_up(KeyPlace::KeyW, start);
        assert!(!flight.flies());
    }

    /// Two opposite keys go nowhere: no step is played and the camera does not fly (no image is
    /// asked for it); one let go, the flight goes the other way from that moment, not from when
    /// the keys were pressed.
    #[test]
    fn two_opposite_keys_play_no_step_and_the_flight_starts_when_one_is_let_go() {
        let (start, later, rules, mut flight) = flight_start();
        flight.hold(ViewButton::Left);
        assert!(flight.key_down(Way::Forward, KeyPlace::KeyW, start));
        assert!(flight.key_down(Way::Back, KeyPlace::KeyS, start));
        assert!(!flight.flies(), "forward and back cancel");
        assert_eq!(flight.step(later(500), (4.0, false), &rules), None);
        flight.key_up(KeyPlace::KeyS, later(1_000));
        let Some(Action::Fly(forward, _, _, metres)) =
            flight.step(later(1_050), (4.0, false), &rules)
        else {
            panic!("a step forward");
        };
        assert_eq!(forward, 1.0);
        assert!((metres - 0.2).abs() < 1e-5, "from the key let go: {metres}");
    }

    /// The key of the boost chosen, and it alone, makes a flight faster: Option when it is Option,
    /// Shift when it is Shift (G1). That a press during a flight starts no gesture, Option held or
    /// not, the self-test plays by the events of the window.
    #[test]
    fn the_key_of_the_boost_chosen_makes_the_flight_faster() {
        use crate::settings::BoostKey;
        let (option, shift) = (KeyModifiers::ALT, KeyModifiers::SHIFT);
        assert!(boost_held(BoostKey::Alt, option));
        assert!(!boost_held(BoostKey::Alt, shift));
        assert!(boost_held(BoostKey::Shift, shift));
        assert!(!boost_held(BoostKey::Shift, option));
        assert!(!boost_held(BoostKey::Alt, KeyModifiers::NONE));
    }
}

//! How the mouse and the keys drive the camera of the view. Which press starts which gesture,
//! and when the keys fly, is the profile's (`editor.navigation.profile`,
//! `navigation_profile.rs`); here, what each gesture does to the camera, the flight on the keys
//! and the wheel. By default the shortcuts of the flight are W or ↑ forward, S or ↓ back, A or
//! ← left, D or → right, E up, Q down, Shift held faster (`command.rs`, the page of the
//! shortcuts gives them others); never with Command or Control held. While a button holds the
//! flight they are the camera's; out of it, the commands' first, and in a profile whose keys
//! always fly, the camera's when no command has them.
//!
//! Every move plays a command (`editor.camera.*`): one call a move of the pointer, one an image of
//! a flight, never more; a notch of the wheel, two at most (closer, then aside to the pointer).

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
    /// Whether it waits for the pointer to leave the reach of a click before it moves the camera:
    /// one the left button alone makes (`held`: no Option), so that a hand that shakes on a click
    /// still chooses.
    pub(crate) fn waits_for_a_drag(self, button: ViewButton, held: KeyModifiers) -> bool {
        self == Self::Walk || (button == ViewButton::Left && !held.holds(KeyModifiers::ALT))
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
            // The point taken at the target stays under the pointer; or the camera goes the way of
            // the hand (`editor.navigation.pan_moves_camera`).
            Self::Pan => {
                let per_pixel = f64::from(camera.framed_height()) / height.max(f64::MIN_POSITIVE);
                let per_pixel = if rules.pan_moves_camera {
                    -per_pixel
                } else {
                    per_pixel
                };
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

/// What holds a flight of the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holder {
    Button(ViewButton),
    /// The walk, the pointer held (`editor.camera_walk.set`): no button.
    Walk,
}

/// The flight of the camera on the keys: the button of the mouse that holds it (one gesture of
/// the camera at a time: a press of another button starts none); the keys held for each way, one
/// a place of its shortcut at most; when it last stepped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Flight {
    holder: Option<Holder>,
    /// Whether the keys held fly with no button: a profile whose keys always fly took them.
    free: bool,
    keys: [[Option<KeyPlace>; SLOTS]; WAY_COUNT],
    stepped: Option<Instant>,
}

impl Flight {
    /// The flight held by `button`.
    pub(crate) fn hold(&mut self, button: ViewButton) {
        self.holder = Some(Holder::Button(button));
    }

    /// The flight held by the walk, no button pressed, from now until [`Self::end`].
    pub(crate) fn walk(&mut self) {
        *self = Self {
            holder: Some(Holder::Walk),
            ..Self::default()
        };
    }

    /// Whether the walk holds the flight.
    pub(crate) fn walks(&self) -> bool {
        self.holder == Some(Holder::Walk)
    }

    /// `button` let go: the flight ends if it held it, the keys it held with it; where the keys
    /// always fly (`always`), those still held go on.
    pub(crate) fn let_go(&mut self, button: ViewButton, always: bool) {
        if self.holder != Some(Holder::Button(button)) {
            return;
        }
        if always {
            self.holder = None;
            self.free = true;
        } else {
            *self = Self::default();
        }
    }

    /// The flight ends whatever holds it (the window lost the keys, a button may never come up).
    pub(crate) fn end(&mut self) {
        *self = Self::default();
    }

    /// The window that hears the keys let go lost them: none is held any more. A button that holds
    /// the flight still does.
    pub(crate) fn lose_keys(&mut self) {
        *self = Self {
            holder: self.holder,
            ..Self::default()
        };
    }

    /// Whether a button holds the flight: the keys of its shortcuts are the camera's.
    pub(crate) fn held(&self) -> bool {
        self.holder.is_some()
    }

    /// Whether the wheel changes the speed of the camera: while the right button holds the flight,
    /// or the walk.
    pub(crate) fn wheel_is_speed(&self) -> bool {
        self.walks() || self.holder == Some(Holder::Button(ViewButton::Right))
    }

    /// The keys pressed next fly with no button held (a profile whose keys always fly).
    pub(crate) fn free(&mut self) {
        self.free = true;
    }

    /// The ways the camera flies, forward, right and up, each -1, 0 or 1, if it flies: a way held
    /// during a flight, two opposite keys cancelling (going nowhere, nothing is played, and no
    /// image is asked for it).
    fn going(&self) -> Option<(f32, f32, f32)> {
        if !self.held() && !self.free {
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
    /// it (while a button holds the flight, or the keys fly free). The way goes on until every key
    /// held for it is let go; a key that repeats is held once. A flight that starts to go
    /// somewhere starts its clock.
    pub(crate) fn key_down(&mut self, way: Way, code: KeyPlace, now: Instant) -> bool {
        if !self.held() && !self.free {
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

/// What `lines` of the wheel do over the view, `height` pixels high, the pointer at `from_middle`
/// pixels of its middle (across, down), for `camera` as it stands: the camera comes closer, then
/// (`editor.navigation.wheel_to_pointer`) it slides, so that the point under the pointer, as far as
/// what the camera looks at, stays under it.
pub(crate) fn wheel_steps(
    lines: f32,
    (from_middle, height): ((f64, f64), f64),
    camera: &Camera,
    rules: &NavigationSettings,
) -> (Action, Option<Action>) {
    let lines = if rules.wheel_reversed { -lines } else { lines };
    let closer = Action::Camera(0.0, 0.0, lines);
    if !rules.wheel_to_pointer {
        return (closer, None);
    }
    let mut after = *camera;
    after.approach(lines);
    let gained = f64::from(camera.framed_height() - after.framed_height());
    let per_pixel = gained / height.max(f64::MIN_POSITIVE);
    let aside = (
        (from_middle.0 * per_pixel) as f32,
        (-from_middle.1 * per_pixel) as f32,
    );
    let slides = aside != (0.0, 0.0);
    (closer, slides.then_some(Action::Slide(aside.0, aside.1)))
}

/// The speed of the camera, `speed` metres a second, after `lines` of the wheel turned during a
/// flight: `editor.navigation.fly_speed_per_notch` times faster each, within the bounds of
/// `editor.navigation.fly_speed`.
pub(crate) fn wheel_speed(speed: f32, lines: f32, rules: &NavigationSettings) -> f32 {
    let bounds = NavigationSettings::FLY_SPEED_RANGE;
    (speed * t3dd_math::transcendental::pow_f32(rules.fly_speed_per_notch as f32, lines))
        .clamp(*bounds.start() as f32, *bounds.end() as f32)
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

    /// The wheel and the slide go the way the person chose: each reversed by its own setting, by as
    /// much, and the wheel still towards the pointer. Fault to see failing: one of the two left as
    /// it was.
    #[test]
    fn the_wheel_and_the_slide_go_the_way_the_person_chose() {
        let camera = Camera::start();
        let as_delivered = NavigationSettings::default();
        let reversed = NavigationSettings {
            wheel_reversed: true,
            pan_moves_camera: true,
            ..as_delivered.clone()
        };
        let at = ((200.0, -100.0), 800.0);
        assert_eq!(
            wheel_steps(2.0, at, &camera, &reversed),
            wheel_steps(-2.0, at, &camera, &as_delivered)
        );
        let slide = |rules: &NavigationSettings| match Gesture::Pan.action(
            (30.0, 40.0),
            (2.0, 800.0),
            &camera,
            rules,
        ) {
            Action::Slide(right, up) => (right, up),
            _ => panic!("a slide"),
        };
        let ((right, up), (other_right, other_up)) = (slide(&as_delivered), slide(&reversed));
        assert!(right < 0.0 && up > 0.0, "the scene follows the hand");
        assert_eq!((other_right, other_up), (-right, -up));
    }

    /// How far a drag brings the camera nearer follows `editor.navigation.dolly_points_per_step`:
    /// half the points a step, twice the steps. Fault to see failing: the points a step fixed.
    #[test]
    fn a_dolly_follows_the_points_a_step_the_person_chose() {
        let camera = Camera::start();
        let closer = |rules: &NavigationSettings| match Gesture::Dolly.action(
            (120.0, 0.0),
            (2.0, 800.0),
            &camera,
            rules,
        ) {
            Action::Camera(_, _, closer) => closer,
            _ => panic!("a dolly"),
        };
        let rules = NavigationSettings::default();
        let halved = NavigationSettings {
            dolly_points_per_step: rules.dolly_points_per_step / 2.0,
            ..rules.clone()
        };
        assert!((closer(&halved) / closer(&rules) - 2.0).abs() < 1e-5);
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
        flight.let_go(ViewButton::Left, false);
        assert!(flight.flies());
        flight.let_go(ViewButton::Right, false);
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

    /// Where the keys always fly, they fly with no button held; a button let go leaves those still
    /// held flying; the flight ended, none does.
    #[test]
    fn the_keys_that_always_fly_need_no_button() {
        let (start, later, rules, mut flight) = flight_start();
        flight.free();
        assert!(flight.key_down(Way::Forward, KeyPlace::KeyW, start));
        assert!(!flight.held() && flight.step(later(50), (4.0, false), &rules).is_some());
        flight.hold(ViewButton::Right);
        assert!(flight.wheel_is_speed());
        flight.let_go(ViewButton::Right, true);
        assert!(!flight.held() && flight.flies(), "W is still held");
        flight.key_up(KeyPlace::KeyW, later(60));
        assert!(!flight.flies());
        assert!(flight.key_down(Way::Back, KeyPlace::KeyS, later(70)));
        flight.hold(ViewButton::Right);
        flight.lose_keys();
        assert!(flight.held(), "the button holds it");
        flight.let_go(ViewButton::Right, true);
        assert!(!flight.flies(), "S comes up in another window");
    }

    /// The left button alone waits for a drag whatever it does; with Option, its orbit starts at
    /// once.
    #[test]
    fn the_left_button_alone_waits_for_a_drag() {
        let (left, none) = (ViewButton::Left, KeyModifiers::NONE);
        assert!(Gesture::Walk.waits_for_a_drag(left, none));
        assert!(Gesture::Orbit.waits_for_a_drag(left, none));
        assert!(!Gesture::Orbit.waits_for_a_drag(left, KeyModifiers::ALT));
        assert!(!Gesture::Orbit.waits_for_a_drag(ViewButton::Middle, none));
    }

    /// The wheel closes in on the point under the pointer: what lay there before lies there after;
    /// in the middle, or the setting off, the camera only comes closer.
    #[test]
    fn the_wheel_keeps_the_point_under_the_pointer() {
        let camera = Camera::start();
        let mut rules = NavigationSettings::default();
        let (height, at) = (800.0, (200.0, -100.0));
        let (closer, aside) = wheel_steps(2.0, (at, height), &camera, &rules);
        let (Action::Camera(_, _, steps), Some(Action::Slide(right, up))) = (closer, aside) else {
            panic!("closer, then aside: {closer:?} {aside:?}");
        };
        let mut after = camera;
        after.approach(steps);
        let lies =
            |camera: &Camera, pixels: f64| pixels * f64::from(camera.framed_height()) / height;
        assert!(right > 0.0 && up > 0.0, "towards the pointer: {right} {up}");
        assert!((lies(&camera, at.0) - lies(&after, at.0) - f64::from(right)).abs() < 1e-4);
        assert!((lies(&camera, -at.1) - lies(&after, -at.1) - f64::from(up)).abs() < 1e-4);
        assert_eq!(
            wheel_steps(2.0, ((0.0, 0.0), height), &camera, &rules).1,
            None
        );
        rules.wheel_to_pointer = false;
        assert_eq!(wheel_steps(2.0, (at, height), &camera, &rules).1, None);
    }

    /// The walk holds the flight with no button: the keys fly, the wheel is the speed, a button let
    /// go does not end it.
    #[test]
    fn the_walk_holds_the_flight_with_no_button() {
        let now = Instant::now();
        let mut flight = Flight::default();
        assert!(!flight.key_down(Way::Forward, KeyPlace::KeyW, now));
        flight.walk();
        assert!(flight.held() && flight.wheel_is_speed());
        assert!(flight.key_down(Way::Forward, KeyPlace::KeyW, now));
        flight.let_go(ViewButton::Left, false);
        assert!(flight.flies(), "no button holds it");
        flight.end();
        assert!(!flight.held() && !flight.flies());
    }

    /// A notch in flight makes the camera faster by the factor of its setting, one back slower,
    /// never past the bounds of the speed.
    #[test]
    fn the_wheel_in_flight_changes_the_speed_within_its_bounds() {
        let rules = NavigationSettings::default();
        let faster = wheel_speed(4.0, 1.0, &rules);
        assert!((f64::from(faster) - 4.0 * rules.fly_speed_per_notch).abs() < 1e-4);
        assert!((wheel_speed(faster, -1.0, &rules) - 4.0).abs() < 1e-4);
        let bounds = NavigationSettings::FLY_SPEED_RANGE;
        assert_eq!(f64::from(wheel_speed(4.0, 1e3, &rules)), *bounds.end());
        assert_eq!(f64::from(wheel_speed(4.0, -1e3, &rules)), *bounds.start());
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

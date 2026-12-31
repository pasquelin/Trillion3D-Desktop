//! The profiles of the navigation (`editor.navigation.profile`): what each press of the mouse does
//! in the view, when the keys of movement fly, and the keys that differ. A profile is data: **the
//! one table** ([`PROFILES`]) says only what a profile does otherwise than `studio`, the editor's
//! own; what it does not say stays the studio's. The view, the window of the settings, the bar of
//! the view and the commands read it by one path ([`Scheme::of`]).
//!
//! The rectangle that chooses is a use of a press as the gestures of the camera are.

use t3dd_platform::{KeyModifiers, KeyPlace};
use t3dd_reflect::Reflect;
use t3dd_settings::SettingChoice;

use crate::command::{self, Action, KeyMatch};
use crate::labels::{Label, Language};
use crate::navigation::{Gesture, ViewButton};
use crate::settings::NavigationSettings;
use crate::space::ViewSide;

/// The profile the mouse and the keys follow in the view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.navigation_profile", version = 1, default)]
pub(crate) enum NavigationProfile {
    /// The editor's own.
    #[default]
    Studio,
    /// The left button walks, any button flies, the tools are on the letters Q and W.
    WalkAndFly,
    /// The left button chooses with a rectangle, the right one flies.
    SelectAndFly,
    /// The middle button turns, slides and brings closer, by the key held with it.
    MiddleOrbit,
    /// The keys of movement fly at any time.
    AlwaysFly,
    /// Each gesture as `editor.navigation.custom_*` chooses it.
    Custom,
}

t3dd_base::define_choice_table!(pub(crate) NavigationProfile {
    Studio, WalkAndFly, SelectAndFly, MiddleOrbit, AlwaysFly, Custom,
});

/// When the keys of movement fly the camera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.fly_mode", version = 1, default)]
pub(crate) enum FlyMode {
    /// While the left button, or the right one alone, is held in the view.
    #[default]
    AnyButton,
    /// While the right button alone is held in the view.
    RightButton,
    /// At any time while the view has the keys, a button held or not.
    Always,
}

impl FlyMode {
    /// Fixed (structure): every choice, at its rank.
    pub(crate) const ALL: [Self; 3] = [Self::AnyButton, Self::RightButton, Self::Always];
}

/// What turns the camera around what it looks at, in the profile `custom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.custom_orbit", version = 1, default)]
pub(crate) enum CustomOrbit {
    /// Option and the left button.
    #[default]
    LeftAlt,
    /// The left button, Option held or not.
    Left,
    /// The middle button.
    Middle,
}

impl CustomOrbit {
    /// Fixed (structure): every choice, at its rank.
    pub(crate) const ALL: [Self; 3] = [Self::LeftAlt, Self::Left, Self::Middle];
}

/// What slides the view, in the profile `custom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.custom_pan", version = 1, default)]
pub(crate) enum CustomPan {
    /// The middle button; with Shift when the middle button alone turns the camera.
    #[default]
    Middle,
    /// Shift and the middle button.
    MiddleShift,
    /// Shift, Option and the left button.
    LeftAltShift,
}

impl CustomPan {
    /// Fixed (structure): every choice, at its rank.
    pub(crate) const ALL: [Self; 3] = [Self::Middle, Self::MiddleShift, Self::LeftAltShift];
}

/// What brings the camera closer, in the profile `custom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.custom_dolly", version = 1, default)]
pub(crate) enum CustomDolly {
    /// Option and the right button.
    #[default]
    RightAlt,
    /// Control and the middle button.
    MiddleControl,
}

impl CustomDolly {
    /// Fixed (structure): every choice, at its rank.
    pub(crate) const ALL: [Self; 2] = [Self::RightAlt, Self::MiddleControl];
}

/// What the left button alone does, in the profile `custom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.custom_left_drag", version = 1, default)]
pub(crate) enum CustomLeftDrag {
    /// It walks.
    #[default]
    Walk,
    /// It draws the rectangle that chooses.
    Select,
}

impl CustomLeftDrag {
    /// Fixed (structure): every choice, at its rank.
    pub(crate) const ALL: [Self; 2] = [Self::Walk, Self::Select];
}

/// A button of the mouse pressed with keys held: those named must be, any other may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chord {
    pub(crate) button: ViewButton,
    pub(crate) held: KeyModifiers,
}

const fn chord(button: ViewButton, held: KeyModifiers) -> Chord {
    Chord { button, held }
}

const NONE: KeyModifiers = KeyModifiers::NONE;
const OPTION: KeyModifiers = KeyModifiers::ALT;
const SHIFT: KeyModifiers = KeyModifiers::SHIFT;
const CONTROL: KeyModifiers = KeyModifiers::CONTROL;
const OPTION_SHIFT: KeyModifiers = OPTION.with(SHIFT, true);
const OPTION_CONTROL: KeyModifiers = OPTION.with(CONTROL, true);

const LEFT_ALONE: Chord = chord(ViewButton::Left, NONE);
const LEFT_OPTION: Chord = chord(ViewButton::Left, OPTION);
const LEFT_OPTION_SHIFT: Chord = chord(ViewButton::Left, OPTION_SHIFT);
const LEFT_OPTION_CONTROL: Chord = chord(ViewButton::Left, OPTION_CONTROL);
const MIDDLE_ALONE: Chord = chord(ViewButton::Middle, NONE);
const MIDDLE_SHIFT: Chord = chord(ViewButton::Middle, SHIFT);
const MIDDLE_CONTROL: Chord = chord(ViewButton::Middle, CONTROL);
const RIGHT_ALONE: Chord = chord(ViewButton::Right, NONE);
const RIGHT_OPTION: Chord = chord(ViewButton::Right, OPTION);

/// What a press in the view is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    /// The rectangle that chooses what it touches: nothing moves.
    Rectangle,
    /// A gesture of the camera.
    Camera(Gesture),
}

/// A key a profile gives an action, at a place of its shortcut, in the place of the studio's.
pub(crate) type ProfileKey = (KeyMatch, Action, usize);

/// What a profile does otherwise than `studio`: what it does not say (`None`, no key) stays the
/// studio's.
struct Profile {
    profile: NavigationProfile,
    rectangle: Option<&'static [Chord]>,
    dolly: Option<&'static [Chord]>,
    pan: Option<&'static [Chord]>,
    orbit: Option<&'static [Chord]>,
    walk: Option<&'static [Chord]>,
    fly: Option<FlyMode>,
    keys: &'static [ProfileKey],
}

/// A profile that changes nothing.
const fn as_studio(profile: NavigationProfile) -> Profile {
    Profile {
        profile,
        rectangle: None,
        dolly: None,
        pan: None,
        orbit: None,
        walk: None,
        fly: None,
        keys: &[],
    }
}

/// The gestures of `select_and_fly` for a mouse with no middle button: on a Mac, Option and Command with the left
/// button slide, Option and Control bring closer; elsewhere Alt and Control slide.
const SELECT_AND_FLY_DOLLY: &[Chord] = if cfg!(target_os = "macos") {
    &[RIGHT_OPTION, LEFT_OPTION_CONTROL]
} else {
    &[RIGHT_OPTION]
};
/// The slide of `select_and_fly`, as [`SELECT_AND_FLY_DOLLY`] says.
const SELECT_AND_FLY_PAN: &[Chord] = if cfg!(target_os = "macos") {
    &[
        MIDDLE_ALONE,
        chord(ViewButton::Left, OPTION.with(KeyModifiers::SUPER, true)),
    ]
} else {
    &[MIDDLE_ALONE, LEFT_OPTION_CONTROL]
};

/// Fixed (structure): **the one table** of the profiles, in the order they are offered. The
/// name of a profile says what its gestures do; the spec of the editor says where each differs
/// from the web editor's table.
static PROFILES: [Profile; NavigationProfile::ALL.len()] = [
    as_studio(NavigationProfile::Studio),
    Profile {
        pan: Some(&[MIDDLE_ALONE]),
        keys: &[
            (KeyMatch::Letter(KeyPlace::KeyQ), Action::ToolSelect, 0),
            (KeyMatch::Letter(KeyPlace::KeyW), Action::ToolMove, 0),
            (KeyMatch::Letter(KeyPlace::KeyE), Action::ToolRotate, 0),
            (KeyMatch::Letter(KeyPlace::KeyR), Action::ToolScale, 0),
        ],
        ..as_studio(NavigationProfile::WalkAndFly)
    },
    Profile {
        rectangle: Some(&[LEFT_ALONE]),
        dolly: Some(SELECT_AND_FLY_DOLLY),
        pan: Some(SELECT_AND_FLY_PAN),
        walk: Some(&[]),
        fly: Some(FlyMode::RightButton),
        keys: &[
            (KeyMatch::Letter(KeyPlace::KeyW), Action::ToolMove, 0),
            (KeyMatch::Letter(KeyPlace::KeyE), Action::ToolRotate, 0),
            (KeyMatch::Letter(KeyPlace::KeyR), Action::ToolScale, 0),
        ],
        ..as_studio(NavigationProfile::SelectAndFly)
    },
    Profile {
        rectangle: Some(&[LEFT_ALONE]),
        dolly: Some(&[MIDDLE_CONTROL]),
        pan: Some(&[MIDDLE_SHIFT]),
        orbit: Some(&[MIDDLE_ALONE]),
        walk: Some(&[]),
        // The left button starts no gesture of the camera: no flight can start under it.
        fly: Some(FlyMode::RightButton),
        // The point of the keypad frames: by the sign it types, and by its place.
        keys: &[
            (KeyMatch::Sign("."), Action::FrameChosen, 1),
            (
                KeyMatch::Place(KeyPlace::NumpadDecimal),
                Action::FrameChosen,
                1,
            ),
            // The keypad: the numbered views, Command for the other side, and the steps around.
            (
                KeyMatch::Place(KeyPlace::Numpad1),
                Action::View(ViewSide::Front),
                0,
            ),
            (
                KeyMatch::CommandPlace(KeyPlace::Numpad1),
                Action::View(ViewSide::Back),
                0,
            ),
            (
                KeyMatch::Place(KeyPlace::Numpad3),
                Action::View(ViewSide::Right),
                0,
            ),
            (
                KeyMatch::CommandPlace(KeyPlace::Numpad3),
                Action::View(ViewSide::Left),
                0,
            ),
            (
                KeyMatch::Place(KeyPlace::Numpad7),
                Action::View(ViewSide::Top),
                0,
            ),
            (
                KeyMatch::CommandPlace(KeyPlace::Numpad7),
                Action::View(ViewSide::Bottom),
                0,
            ),
            (KeyMatch::Place(KeyPlace::Numpad4), command::TURN_LEFT, 0),
            (KeyMatch::Place(KeyPlace::Numpad6), command::TURN_RIGHT, 0),
            (KeyMatch::Place(KeyPlace::Numpad8), command::TURN_UP, 0),
            (KeyMatch::Place(KeyPlace::Numpad2), command::TURN_DOWN, 0),
            (
                KeyMatch::ShiftPlace(KeyPlace::Backquote),
                Action::ToggleWalk,
                0,
            ),
        ],
        ..as_studio(NavigationProfile::MiddleOrbit)
    },
    Profile {
        rectangle: Some(&[LEFT_ALONE]),
        pan: Some(&[MIDDLE_ALONE]),
        walk: Some(&[]),
        fly: Some(FlyMode::Always),
        // S flies back, always: the tools have the digits of the row, Command held; by their place,
        // for a French keyboard types them with Shift. The studio's letters stay beside them.
        keys: &[
            (
                KeyMatch::CommandPlace(KeyPlace::Digit1),
                Action::ToolSelect,
                1,
            ),
            (
                KeyMatch::CommandPlace(KeyPlace::Digit2),
                Action::ToolMove,
                1,
            ),
            (
                KeyMatch::CommandPlace(KeyPlace::Digit3),
                Action::ToolScale,
                0,
            ),
            (
                KeyMatch::CommandPlace(KeyPlace::Digit4),
                Action::ToolRotate,
                1,
            ),
        ],
        ..as_studio(NavigationProfile::AlwaysFly)
    },
    as_studio(NavigationProfile::Custom),
];

/// Every key a profile gives in the place of the studio's.
pub(crate) fn keys_of_every_profile() -> impl Iterator<Item = &'static ProfileKey> {
    PROFILES.iter().flat_map(|says| says.keys)
}

/// What the mouse and the keys of movement do in the view: the profile chosen, over `studio`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Scheme {
    pub(crate) profile: NavigationProfile,
    rectangle: &'static [Chord],
    dolly: &'static [Chord],
    pan: &'static [Chord],
    orbit: &'static [Chord],
    walk: &'static [Chord],
    pub(crate) fly: FlyMode,
}

/// The studio's gestures, which every profile starts from.
const STUDIO: Scheme = Scheme {
    profile: NavigationProfile::Studio,
    rectangle: &[LEFT_OPTION_CONTROL],
    dolly: &[RIGHT_OPTION],
    pan: &[MIDDLE_ALONE, LEFT_OPTION_SHIFT],
    orbit: &[LEFT_OPTION],
    walk: &[LEFT_ALONE],
    fly: FlyMode::AnyButton,
};

impl Scheme {
    /// What the settings `rules` choose: **the one path** the table of the profiles is read by.
    pub(crate) fn of(rules: &NavigationSettings) -> Self {
        match rules.profile {
            NavigationProfile::Custom => Self::custom(rules),
            profile => Self::of_profile(profile),
        }
    }

    /// What `profile` says, over `studio` (`custom` without its choices).
    fn of_profile(profile: NavigationProfile) -> Self {
        let says = &PROFILES[profile.rank()];
        Self {
            profile: says.profile,
            rectangle: says.rectangle.unwrap_or(STUDIO.rectangle),
            dolly: says.dolly.unwrap_or(STUDIO.dolly),
            pan: says.pan.unwrap_or(STUDIO.pan),
            orbit: says.orbit.unwrap_or(STUDIO.orbit),
            walk: says.walk.unwrap_or(STUDIO.walk),
            fly: says.fly.unwrap_or(STUDIO.fly),
        }
    }

    /// The profile `custom`, each gesture as the settings choose it. No choice hides another: the
    /// middle button that turns leaves the slide to Shift and that button; the left button that
    /// turns neither walks nor draws the rectangle, which keeps the studio's keys. The left button
    /// kept for the rectangle flies in no gesture: the right one alone does, as in the profiles that
    /// keep it so too, and every text says so.
    fn custom(rules: &NavigationSettings) -> Self {
        let (rectangle, walk): (&[Chord], &[Chord]) =
            match (rules.custom_orbit, rules.custom_left_drag) {
                (CustomOrbit::Left, _) => (STUDIO.rectangle, &[]),
                (_, CustomLeftDrag::Walk) => (STUDIO.rectangle, STUDIO.walk),
                (_, CustomLeftDrag::Select) => (&[LEFT_ALONE], &[]),
            };
        Self {
            rectangle,
            dolly: match rules.custom_dolly {
                CustomDolly::RightAlt => &[RIGHT_OPTION],
                CustomDolly::MiddleControl => &[MIDDLE_CONTROL],
            },
            pan: match (rules.custom_pan, rules.custom_orbit) {
                (CustomPan::Middle, CustomOrbit::Middle) | (CustomPan::MiddleShift, _) => {
                    &[MIDDLE_SHIFT]
                }
                (CustomPan::Middle, _) => &[MIDDLE_ALONE],
                (CustomPan::LeftAltShift, _) => &[LEFT_OPTION_SHIFT],
            },
            orbit: match rules.custom_orbit {
                CustomOrbit::LeftAlt => &[LEFT_OPTION],
                CustomOrbit::Left => &[LEFT_ALONE],
                CustomOrbit::Middle => &[MIDDLE_ALONE],
            },
            walk,
            fly: match rules.custom_fly {
                FlyMode::AnyButton if rectangle.contains(&LEFT_ALONE) => FlyMode::RightButton,
                chosen => chosen,
            },
            ..Self::of_profile(NavigationProfile::Custom)
        }
    }

    /// Every press that does something and what it is for, in the order they are read; last, the
    /// right button alone, which turns the head in every profile.
    pub(crate) fn uses(&self) -> impl Iterator<Item = (Use, Chord)> + use<> {
        [
            (Use::Rectangle, self.rectangle),
            (Use::Camera(Gesture::Dolly), self.dolly),
            (Use::Camera(Gesture::Pan), self.pan),
            (Use::Camera(Gesture::Orbit), self.orbit),
            (Use::Camera(Gesture::Walk), self.walk),
            (Use::Camera(Gesture::Look), &[RIGHT_ALONE]),
        ]
        .into_iter()
        .flat_map(|(what, chords)| chords.iter().map(move |chord| (what, *chord)))
    }

    /// What a press of `button` with the keys `held` is for: the press that names the most of the
    /// keys held (Option and the left button before the left button alone); of two that name
    /// different keys, the first in the order they are read.
    pub(crate) fn use_of(&self, button: ViewButton, held: KeyModifiers) -> Option<Use> {
        let mut found: Option<(Use, Chord)> = None;
        for (what, chord) in self.uses() {
            if chord.button != button || !held.holds(chord.held) {
                continue;
            }
            let names_more = found.is_none_or(|(_, before)| {
                chord.held != before.held && chord.held.holds(before.held)
            });
            if names_more {
                found = Some((what, chord));
            }
        }
        found.map(|(what, _)| what)
    }

    /// Whether the keys of movement fly while `button` holds `gesture`: the left button whatever
    /// it does, unless the right one alone flies; the right one when it turns the head; never the
    /// middle one.
    pub(crate) fn flies(&self, gesture: Gesture, button: ViewButton) -> bool {
        match button {
            ViewButton::Left => self.fly != FlyMode::RightButton,
            ViewButton::Right => gesture == Gesture::Look,
            ViewButton::Middle => false,
        }
    }

    /// The keys the profile gives in the place of the studio's.
    pub(crate) fn keys(&self) -> &'static [ProfileKey] {
        PROFILES[self.profile.rank()].keys
    }

    /// Writes in `words` what each button of the mouse does and when the keys fly, in plain words
    /// in `language`: a sentence a press.
    pub(crate) fn write_words(&self, words: &mut String, language: Language) {
        words.clear();
        for (what, chord) in self.uses() {
            chord.write_words(words, language);
            for piece in [": ", what.label().text(language), ". "] {
                words.push_str(piece);
            }
        }
        for piece in [
            Label::RowFlyKeys.text(language),
            ": ",
            self.fly.label().text(language),
            ".",
        ] {
            words.push_str(piece);
        }
    }
}

/// Fixed (format): the sign of the key Control, which no shortcut holds.
const CONTROL_SIGN: &str = "⌃";

impl Chord {
    /// Writes the keys held and the button after `words`, in `language` (`⌥ Left button`).
    pub(crate) fn write_words(self, words: &mut String, language: Language) {
        let [shift, command, option] = crate::command::KEY_WORDS.mods;
        for (key, sign) in [
            (CONTROL, CONTROL_SIGN),
            (OPTION, option),
            (SHIFT, shift),
            (KeyModifiers::SUPER, command),
        ] {
            if self.held.holds(key) {
                words.push_str(sign);
                words.push(' ');
            }
        }
        words.push_str(self.button.label().text(language));
    }
}

impl ViewButton {
    /// Its name.
    fn label(self) -> Label {
        match self {
            Self::Left => Label::MouseLeft,
            Self::Middle => Label::OrbitMiddle,
            Self::Right => Label::MouseRight,
        }
    }
}

impl Use {
    /// What it does, in plain words.
    pub(crate) fn label(self) -> Label {
        match self {
            Self::Rectangle => Label::GestureRectangle,
            Self::Camera(Gesture::Orbit) => Label::GestureOrbit,
            Self::Camera(Gesture::Pan) => Label::GesturePan,
            Self::Camera(Gesture::Dolly) => Label::GestureDolly,
            Self::Camera(Gesture::Walk) => Label::GestureWalk,
            Self::Camera(Gesture::Look) => Label::GestureLook,
        }
    }

    /// Its name for a program that reads it.
    fn name(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            Self::Camera(Gesture::Orbit) => "orbit",
            Self::Camera(Gesture::Pan) => "pan",
            Self::Camera(Gesture::Dolly) => "dolly",
            Self::Camera(Gesture::Walk) => "walk",
            Self::Camera(Gesture::Look) => "look",
        }
    }
}

impl FlyMode {
    /// When the keys fly, in plain words.
    fn label(self) -> Label {
        match self {
            Self::AnyButton => Label::FlyAnyButton,
            Self::RightButton => Label::FlyRightButton,
            Self::Always => Label::FlyAlways,
        }
    }

    /// Its name, as `editor.navigation.custom_fly` takes it.
    fn name(self) -> &'static str {
        match self {
            Self::AnyButton => "any_button",
            Self::RightButton => "right_button",
            Self::Always => "always",
        }
    }
}

impl NavigationProfile {
    /// Its name as the lists show it, in `language`.
    pub(crate) fn shown(self, language: Language) -> &'static str {
        match self {
            Self::Studio => Label::NavStudio.text(language),
            Self::WalkAndFly => Label::NavWalkAndFly.text(language),
            Self::SelectAndFly => Label::NavSelectAndFly.text(language),
            Self::MiddleOrbit => Label::NavMiddleOrbit.text(language),
            Self::AlwaysFly => Label::NavAlwaysFly.text(language),
            Self::Custom => Label::NavCustom.text(language),
        }
    }

    /// Its name, as `editor.navigation.profile` takes it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Studio => "studio",
            Self::WalkAndFly => "walk_and_fly",
            Self::SelectAndFly => "select_and_fly",
            Self::MiddleOrbit => "middle_orbit",
            Self::AlwaysFly => "always_fly",
            Self::Custom => "custom",
        }
    }
}

/// Fixed (structure): the lines of the window of the settings that show the profile and the choices
/// of `custom`, in the order [`Scheme::of_ranks`] reads them.
pub(crate) const LINES: [&str; 6] = [
    "view.scheme",
    "view.orbit_with",
    "view.pan_with",
    "view.dolly_with",
    "view.left_drag",
    "view.fly_keys",
];

impl Scheme {
    /// The scheme the lines [`LINES`] of the window of the settings show, each at the rank of its
    /// choice: those changed and not applied yet too.
    pub(crate) fn of_ranks(ranks: [usize; LINES.len()]) -> Self {
        fn at<T: Copy + Default>(choices: &[T], rank: usize) -> T {
            choices.get(rank).copied().unwrap_or_default()
        }
        let [profile, orbit, pan, dolly, left_drag, fly] = ranks;
        Self::of(&NavigationSettings {
            profile: at(&NavigationProfile::ALL, profile),
            custom_orbit: at(&CustomOrbit::ALL, orbit),
            custom_pan: at(&CustomPan::ALL, pan),
            custom_dolly: at(&CustomDolly::ALL, dolly),
            custom_left_drag: at(&CustomLeftDrag::ALL, left_drag),
            custom_fly: at(&FlyMode::ALL, fly),
            ..NavigationSettings::default()
        })
    }
}

/// Every profile as the settings `rules` make it, and the one they choose: what
/// `editor.navigation.list` answers. Off the images: it allocates.
pub(crate) fn listed(rules: &NavigationSettings) -> crate::command::NavigationList {
    use crate::command::{NavigationGesture, NavigationKey, NavigationList, NavigationRow};
    let english = Language::English;
    let profiles = NavigationProfile::ALL.map(|profile| {
        let scheme = Scheme::of(&NavigationSettings {
            profile,
            ..rules.clone()
        });
        let gestures = scheme.uses().map(|(what, chord)| {
            let mut press = String::new();
            chord.write_words(&mut press, english);
            NavigationGesture {
                gesture: what.name().to_owned(),
                press,
                does: what.label().text(english).to_owned(),
            }
        });
        let keys = scheme.keys();
        let named = keys
            .iter()
            .enumerate()
            .filter_map(|(rank, (key, action, slot))| {
                // The first form of the key of a place names it.
                let again = |(_, other, place): &ProfileKey| (other, place) == (action, slot);
                if keys[..rank].iter().any(again) {
                    return None;
                }
                Some(NavigationKey {
                    action: crate::command::binding_of(*action)?.to_owned(),
                    slot: t3dd_base::saturated_u32(*slot),
                    keys: crate::command::combination_words(key.combination()?),
                })
            });
        NavigationRow {
            name: profile.name().to_owned(),
            shown: profile.shown(english).to_owned(),
            active: profile == rules.profile,
            fly: scheme.fly.name().to_owned(),
            gestures: gestures.collect(),
            keys: named.collect(),
        }
    });
    NavigationList {
        active: rules.profile.name().to_owned(),
        profiles: profiles.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Held, KeyContext, Shortcuts};
    use crate::settings::BoostKey;
    use ViewButton::{Left, Middle, Right};
    use t3dd_platform::LogicalKey;

    /// The scheme of `profile`, nothing else changed.
    fn scheme(profile: NavigationProfile) -> Scheme {
        Scheme::of(&NavigationSettings {
            profile,
            ..NavigationSettings::default()
        })
    }

    /// What each press of `presses` starts under `scheme`.
    fn assert_starts(scheme: &Scheme, presses: &[(ViewButton, KeyModifiers, Option<Use>)]) {
        for (button, held, starts) in presses {
            assert_eq!(
                scheme.use_of(*button, *held),
                *starts,
                "{:?}: {button:?} with {held:?}",
                scheme.profile
            );
        }
    }

    const fn camera(gesture: Gesture) -> Option<Use> {
        Some(Use::Camera(gesture))
    }

    /// The table holds each profile at its rank, each shown under a name of its own; the window of
    /// the settings offers them under the same names, in the same order.
    #[test]
    fn the_table_holds_each_profile_at_its_rank() {
        let line = (crate::sample_data::ROWS.iter()).find(|row| row.name == LINES[0]);
        let Some(crate::sample_data::Kind::Choice(offered)) = line.map(|row| row.kind) else {
            panic!("{} is a list", LINES[0]);
        };
        let french = Language::French;
        assert_eq!(
            offered
                .iter()
                .map(|choice| choice.text(french))
                .collect::<Vec<_>>(),
            NavigationProfile::ALL.map(|profile| profile.shown(french))
        );
        for (rank, profile) in NavigationProfile::ALL.into_iter().enumerate() {
            assert_eq!(PROFILES[rank].profile, profile);
            assert_eq!(profile.rank(), rank);
            let named = NavigationProfile::ALL
                .iter()
                .filter(|other| other.shown(Language::French) == profile.shown(Language::French));
            assert_eq!(named.count(), 1, "{profile:?}");
        }
    }

    /// The profile `studio`: Option and the left button orbit, the left alone walks, the middle or
    /// Shift, Option and the left slide, Option and the right bring closer, the right alone looks
    /// around; Control and Option with the left are kept for the rectangle.
    #[test]
    fn each_button_and_its_keys_start_the_gesture_of_the_profile_studio() {
        let studio = scheme(NavigationProfile::Studio);
        assert_starts(
            &studio,
            &[
                (Left, NONE, camera(Gesture::Walk)),
                (Left, SHIFT, camera(Gesture::Walk)),
                (Left, OPTION, camera(Gesture::Orbit)),
                (Left, OPTION_SHIFT, camera(Gesture::Pan)),
                (Left, OPTION_CONTROL, Some(Use::Rectangle)),
                (Middle, NONE, camera(Gesture::Pan)),
                (Middle, OPTION, camera(Gesture::Pan)),
                (Right, OPTION, camera(Gesture::Dolly)),
                (Right, NONE, camera(Gesture::Look)),
            ],
        );
        // The keys fly under the left button and the right that looks, never the others.
        assert!(studio.flies(Gesture::Walk, Left) && studio.flies(Gesture::Orbit, Left));
        assert!(studio.flies(Gesture::Look, Right));
        assert!(!studio.flies(Gesture::Dolly, Right));
        assert!(!studio.flies(Gesture::Pan, Middle));
    }

    /// The gestures of the other profiles, as the name of each says them.
    #[test]
    fn each_profile_starts_the_gestures_of_its_name() {
        let walk_and_fly = scheme(NavigationProfile::WalkAndFly);
        assert_starts(
            &walk_and_fly,
            &[
                (Left, NONE, camera(Gesture::Walk)),
                (Left, OPTION, camera(Gesture::Orbit)),
                (Middle, NONE, camera(Gesture::Pan)),
                (Right, OPTION, camera(Gesture::Dolly)),
                (Left, OPTION_CONTROL, Some(Use::Rectangle)),
            ],
        );
        assert_eq!(walk_and_fly.fly, FlyMode::AnyButton);
        let select_and_fly = scheme(NavigationProfile::SelectAndFly);
        assert_starts(
            &select_and_fly,
            &[
                (Left, NONE, Some(Use::Rectangle)),
                (Left, OPTION, camera(Gesture::Orbit)),
                (Middle, NONE, camera(Gesture::Pan)),
                (Right, OPTION, camera(Gesture::Dolly)),
                (Right, NONE, camera(Gesture::Look)),
            ],
        );
        assert!(
            select_and_fly.flies(Gesture::Look, Right)
                && !select_and_fly.flies(Gesture::Orbit, Left)
        );
        let middle_orbit = scheme(NavigationProfile::MiddleOrbit);
        assert_starts(
            &middle_orbit,
            &[
                (Left, NONE, Some(Use::Rectangle)),
                (Middle, NONE, camera(Gesture::Orbit)),
                (Middle, SHIFT, camera(Gesture::Pan)),
                (Middle, CONTROL, camera(Gesture::Dolly)),
                (Middle, CONTROL.with(SHIFT, true), camera(Gesture::Dolly)),
            ],
        );
        let always_fly = scheme(NavigationProfile::AlwaysFly);
        assert_starts(
            &always_fly,
            &[
                (Left, NONE, Some(Use::Rectangle)),
                (Middle, NONE, camera(Gesture::Pan)),
                (Right, NONE, camera(Gesture::Look)),
            ],
        );
        assert_eq!(always_fly.fly, FlyMode::Always);
    }

    /// The profile `custom` opens as the studio, its slide on the middle button alone; each choice
    /// moves its own gesture, and no two choices take one press.
    #[test]
    fn each_gesture_of_the_custom_profile_is_chosen_and_none_hides_another() {
        let base = NavigationSettings {
            profile: NavigationProfile::Custom,
            ..NavigationSettings::default()
        };
        let opened = Scheme::of(&base);
        assert_eq!(opened.use_of(Left, NONE), Some(Use::Camera(Gesture::Walk)));
        assert_eq!(opened.use_of(Middle, NONE), Some(Use::Camera(Gesture::Pan)));
        for custom_orbit in CustomOrbit::ALL {
            for custom_pan in CustomPan::ALL {
                for custom_dolly in CustomDolly::ALL {
                    for custom_left_drag in CustomLeftDrag::ALL {
                        let scheme = Scheme::of(&NavigationSettings {
                            custom_orbit,
                            custom_pan,
                            custom_dolly,
                            custom_left_drag,
                            ..base.clone()
                        });
                        for (what, chord) in scheme.uses() {
                            assert_eq!(
                                scheme.use_of(chord.button, chord.held),
                                Some(what),
                                "{custom_orbit:?} {custom_pan:?} {custom_dolly:?} \
                                 {custom_left_drag:?}: {chord:?}"
                            );
                        }
                    }
                }
            }
        }
        let flies = Scheme::of(&NavigationSettings {
            custom_fly: FlyMode::Always,
            ..base
        });
        assert_eq!(flies.fly, FlyMode::Always);
    }

    /// The left button kept for the rectangle never flies: the words and the list a program reads
    /// name the right one alone. One that walks or turns flies, as chosen.
    #[test]
    fn the_custom_profile_announces_the_button_that_flies() {
        for (custom_orbit, custom_left_drag, custom_fly, flies) in [
            (
                CustomOrbit::LeftAlt,
                CustomLeftDrag::Select,
                FlyMode::AnyButton,
                FlyMode::RightButton,
            ),
            (
                CustomOrbit::LeftAlt,
                CustomLeftDrag::Select,
                FlyMode::Always,
                FlyMode::Always,
            ),
            (
                CustomOrbit::Left,
                CustomLeftDrag::Select,
                FlyMode::AnyButton,
                FlyMode::AnyButton,
            ),
            (
                CustomOrbit::LeftAlt,
                CustomLeftDrag::Walk,
                FlyMode::AnyButton,
                FlyMode::AnyButton,
            ),
        ] {
            let rules = NavigationSettings {
                profile: NavigationProfile::Custom,
                custom_orbit,
                custom_left_drag,
                custom_fly,
                ..NavigationSettings::default()
            };
            let scheme = Scheme::of(&rules);
            assert_eq!(scheme.fly, flies, "{custom_orbit:?} {custom_left_drag:?}");
            let mut words = String::new();
            scheme.write_words(&mut words, Language::English);
            assert!(
                words.ends_with(&format!("{}.", flies.label().text(Language::English))),
                "{words}"
            );
            let list = listed(&rules);
            let custom = list.profiles.iter().find(|row| row.active);
            assert_eq!(custom.map(|row| &*row.fly), Some(flies.name()));
        }
    }

    /// The words of a profile say each button, what it does and when the keys fly.
    #[test]
    fn a_profile_says_in_words_what_each_button_does() {
        let mut words = String::from("before");
        let language = Language::French;
        scheme(NavigationProfile::MiddleOrbit).write_words(&mut words, language);
        let middle = Label::OrbitMiddle.text(language);
        let turns = format!("{middle}: {}", Label::GestureOrbit.text(language));
        let slides = format!("⇧ {middle}: {}", Label::GesturePan.text(language));
        for wanted in [turns, slides] {
            assert!(words.split(". ").any(|said| said == wanted), "{words}");
        }
        assert!(!words.starts_with("before"));
        assert!(
            words.contains(Label::FlyRightButton.text(language)),
            "{words}"
        );
    }

    /// The list a program reads: every profile, the one chosen marked, its gestures and its keys.
    #[test]
    fn the_list_names_the_active_profile_its_gestures_and_its_keys() {
        let list = listed(&NavigationSettings {
            profile: NavigationProfile::SelectAndFly,
            ..NavigationSettings::default()
        });
        assert_eq!(list.active, "select_and_fly");
        assert_eq!(list.profiles.len(), NavigationProfile::ALL.len());
        let active: Vec<_> = list.profiles.iter().filter(|row| row.active).collect();
        let [select_and_fly] = active[..] else {
            panic!("one active profile");
        };
        assert_eq!(
            (&*select_and_fly.name, &*select_and_fly.fly),
            ("select_and_fly", "right_button")
        );
        assert!(
            select_and_fly
                .gestures
                .iter()
                .any(|row| row.gesture == "orbit" && row.press == "⌥ Left button")
        );
        let keys: Vec<_> = (select_and_fly.keys.iter())
            .map(|key| (&*key.action, &*key.keys))
            .collect();
        assert_eq!(
            keys,
            [
                ("editor.tool.set:move", "W"),
                ("editor.tool.set:rotate", "E"),
                ("editor.tool.set:scale", "R"),
            ]
        );
    }

    /// The key that types `letter` at `place`, pressed alone.
    fn plays(shortcuts: &Shortcuts, letter: &str, place: KeyPlace) -> Option<Action> {
        shortcuts.action_of(&LogicalKey::Sign(letter), Some(place), NONE)
    }

    /// The combination of the key `letter` alone.
    fn letter(letter: char) -> Held {
        let key = t3dd_controls::widgets::Key::Letter(letter);
        Held::Given(Some((key, t3dd_controls::widgets::Mods::NONE)))
    }

    /// The keys of a profile take the place of the studio's, those it does not say stay; back to
    /// the studio, its own play again. What shows the shortcuts reads them again.
    #[test]
    fn the_keys_of_a_profile_take_the_place_of_the_studio_s() {
        let mut shortcuts = Shortcuts::new();
        assert_eq!(
            plays(&shortcuts, "g", KeyPlace::KeyG),
            Some(Action::ToolMove)
        );
        let version = shortcuts.version();
        shortcuts.follow_profile(scheme(NavigationProfile::WalkAndFly).keys());
        assert_ne!(shortcuts.version(), version);
        let after = [
            ("w", KeyPlace::KeyW, Some(Action::ToolMove)),
            ("q", KeyPlace::KeyQ, Some(Action::ToolSelect)),
            // A French keyboard: W is typed where Z lies, Q where A lies.
            ("w", KeyPlace::KeyZ, Some(Action::ToolMove)),
            ("q", KeyPlace::KeyA, Some(Action::ToolSelect)),
            ("g", KeyPlace::KeyG, None),
            ("f", KeyPlace::KeyF, Some(Action::FrameChosen)),
        ];
        for (typed, place, action) in after {
            assert_eq!(plays(&shortcuts, typed, place), action, "{typed}");
        }
        assert_eq!(shortcuts.words(Action::ToolMove), Some("W"));
        shortcuts.follow_profile(scheme(NavigationProfile::Studio).keys());
        assert_eq!(
            plays(&shortcuts, "g", KeyPlace::KeyG),
            Some(Action::ToolMove)
        );
        assert_eq!(plays(&shortcuts, "w", KeyPlace::KeyW), None);
    }

    /// The keys of the tools in each profile: its own, or the studio's. Where the keys
    /// always fly, S flies back. Fault posed: S scales there.
    #[test]
    fn each_profile_has_its_keys_of_the_tools() {
        let mut shortcuts = Shortcuts::new();
        let (turns, scales) = (Some(Action::ToolRotate), Some(Action::ToolScale));
        let snaps = Some(Action::ToggleSnapping);
        for (profile, e, r, s) in [
            (NavigationProfile::Studio, None, turns, scales),
            (NavigationProfile::WalkAndFly, turns, scales, None),
            (NavigationProfile::SelectAndFly, turns, scales, None),
            (NavigationProfile::MiddleOrbit, None, turns, scales),
            (NavigationProfile::AlwaysFly, None, turns, None),
            (NavigationProfile::Custom, None, turns, scales),
        ] {
            shortcuts.follow_profile(scheme(profile).keys());
            assert_eq!(plays(&shortcuts, "e", KeyPlace::KeyE), e, "{profile:?}");
            assert_eq!(plays(&shortcuts, "r", KeyPlace::KeyR), r, "{profile:?}");
            assert_eq!(plays(&shortcuts, "s", KeyPlace::KeyS), s, "{profile:?}");
            assert_eq!(plays(&shortcuts, "m", KeyPlace::KeyM), snaps, "{profile:?}");
        }
        shortcuts.follow_profile(scheme(NavigationProfile::AlwaysFly).keys());
        // « & » is what a French keyboard types at the place of 1.
        for (typed, place, action) in [
            ("&", KeyPlace::Digit1, Action::ToolSelect),
            ("2", KeyPlace::Digit2, Action::ToolMove),
            ("3", KeyPlace::Digit3, Action::ToolScale),
            ("4", KeyPlace::Digit4, Action::ToolRotate),
        ] {
            let key = LogicalKey::Sign(typed);
            let played = shortcuts.action_of(&key, Some(place), KeyModifiers::SUPER);
            assert_eq!(played, Some(action), "⌘{typed}");
        }
        assert_eq!(shortcuts.words(Action::ToolScale), Some("⌘3"));
    }

    /// The keypad of the profile `middle_orbit`: the numbered views, Command for the other side, and the
    /// steps around; the digits of the row of the letters play none, and no other profile has them.
    #[test]
    fn the_keypad_of_middle_orbit_gives_the_numbered_views() {
        let mut shortcuts = Shortcuts::new();
        let press = |shortcuts: &Shortcuts, typed, place, held| {
            shortcuts.action_of(&LogicalKey::Sign(typed), Some(place), held)
        };
        let command = KeyModifiers::SUPER;
        assert_eq!(press(&shortcuts, "1", KeyPlace::Numpad1, NONE), None);
        shortcuts.follow_profile(scheme(NavigationProfile::MiddleOrbit).keys());
        for (typed, place, held, action, words) in [
            (
                "1",
                KeyPlace::Numpad1,
                NONE,
                Action::View(ViewSide::Front),
                "Num1",
            ),
            (
                "1",
                KeyPlace::Numpad1,
                command,
                Action::View(ViewSide::Back),
                "⌘Num1",
            ),
            (
                "3",
                KeyPlace::Numpad3,
                NONE,
                Action::View(ViewSide::Right),
                "Num3",
            ),
            (
                "3",
                KeyPlace::Numpad3,
                command,
                Action::View(ViewSide::Left),
                "⌘Num3",
            ),
            (
                "7",
                KeyPlace::Numpad7,
                NONE,
                Action::View(ViewSide::Top),
                "Num7",
            ),
            (
                "7",
                KeyPlace::Numpad7,
                command,
                Action::View(ViewSide::Bottom),
                "⌘Num7",
            ),
            ("4", KeyPlace::Numpad4, NONE, command::TURN_LEFT, "Num4"),
            ("6", KeyPlace::Numpad6, NONE, command::TURN_RIGHT, "Num6"),
            ("8", KeyPlace::Numpad8, NONE, command::TURN_UP, "Num8"),
            ("2", KeyPlace::Numpad2, NONE, command::TURN_DOWN, "Num2"),
        ] {
            assert_eq!(
                press(&shortcuts, typed, place, held),
                Some(action),
                "{words}"
            );
            assert_eq!(shortcuts.words(action), Some(words));
        }
        assert_eq!(press(&shortcuts, "1", KeyPlace::Digit1, NONE), None);
        let shift = KeyModifiers::SHIFT;
        let walk = press(&shortcuts, "~", KeyPlace::Backquote, shift);
        assert_eq!(walk, Some(Action::ToggleWalk));
        assert_eq!(shortcuts.words(Action::ToggleWalk), Some("⇧`"));
    }

    /// In no profile do two commands hold one key, nor a row of the menus of the system.
    #[test]
    fn no_profile_gives_one_key_to_two_commands() {
        for profile in NavigationProfile::ALL {
            let mut shortcuts = Shortcuts::new();
            shortcuts.follow_profile(scheme(profile).keys());
            let mut held = Vec::new();
            for action in crate::command::BOUND {
                if action.context() == KeyContext::Flight {
                    continue;
                }
                for keys in shortcuts.combinations(action).into_iter().flatten() {
                    assert!(!held.contains(&keys), "{profile:?}: {action:?} {keys:?}");
                    assert!(crate::sysmenu::kept_by_bar(keys).is_none(), "{keys:?}");
                    held.push(keys);
                }
            }
        }
    }

    /// What a person gave plays before the keys of any profile, and stays when the profile
    /// changes; the keys of the profile come back only when asked.
    #[test]
    fn the_keys_a_person_gave_win_and_stay_when_the_profile_changes() {
        let mut shortcuts = Shortcuts::new();
        assert!(shortcuts.set(Action::CreateBox, 0, letter('w')));
        let written = shortcuts.written();
        for profile in NavigationProfile::ALL {
            shortcuts.follow_profile(scheme(profile).keys());
            assert_eq!(
                plays(&shortcuts, "w", KeyPlace::KeyW),
                Some(Action::CreateBox),
                "{profile:?}"
            );
            assert_eq!(shortcuts.written(), written, "{profile:?}");
            // A menu never writes beside the tool the key that makes a box.
            assert_ne!(shortcuts.words(Action::ToolMove), Some("W"), "{profile:?}");
        }
        shortcuts.follow_profile(scheme(NavigationProfile::SelectAndFly).keys());
        assert!(shortcuts.restore() && !shortcuts.restore());
        assert_eq!(
            plays(&shortcuts, "w", KeyPlace::KeyW),
            Some(Action::ToolMove)
        );
    }

    /// Keys a profile gives, given by the person to another action: the action that lost them has
    /// its own again in another profile, and the person's still play first in the first.
    #[test]
    fn a_key_given_under_a_profile_takes_nothing_from_another() {
        let mut shortcuts = Shortcuts::new();
        shortcuts.follow_profile(scheme(NavigationProfile::SelectAndFly).keys());
        assert!(shortcuts.set(Action::CreateBox, 0, letter('w')));
        assert_eq!(shortcuts.combinations(Action::ToolMove), [None, None]);
        shortcuts.follow_profile(scheme(NavigationProfile::Studio).keys());
        assert_eq!(
            plays(&shortcuts, "g", KeyPlace::KeyG),
            Some(Action::ToolMove)
        );
        shortcuts.follow_profile(scheme(NavigationProfile::SelectAndFly).keys());
        assert_eq!(
            plays(&shortcuts, "w", KeyPlace::KeyW),
            Some(Action::CreateBox)
        );
        assert_eq!(shortcuts.combinations(Action::ToolMove), [None, None]);
    }

    /// The same after the editor was closed under one profile and opened under another, the key
    /// free again meanwhile; a place the person emptied stays empty in every profile.
    #[test]
    fn keys_lost_come_back_under_another_profile_and_a_place_emptied_stays_empty() {
        let select_and_fly = scheme(NavigationProfile::SelectAndFly).keys();
        let studio = scheme(NavigationProfile::Studio).keys();
        let reopened = |shortcuts: &Shortcuts, keys| {
            let Ok((mut read, ..)) = Shortcuts::read(&shortcuts.written(), BoostKey::Shift) else {
                panic!("the file just written is read");
            };
            read.follow_profile(keys);
            read
        };
        let mut shortcuts = Shortcuts::new();
        shortcuts.follow_profile(select_and_fly);
        assert!(shortcuts.set(Action::CreateBox, 0, letter('w')));
        assert!(shortcuts.set(Action::CreateBox, 0, letter('x')));
        assert_eq!(plays(&shortcuts, "w", KeyPlace::KeyW), None, "still empty");
        let moves = reopened(&shortcuts, studio);
        assert_eq!(plays(&moves, "g", KeyPlace::KeyG), Some(Action::ToolMove));
        let back = reopened(&moves, select_and_fly);
        assert_eq!(plays(&back, "w", KeyPlace::KeyW), None, "as it was left");
        // Emptied by the person, then its key given to another action.
        assert!(shortcuts.set(Action::ToolMove, 0, Held::Given(None)));
        assert!(shortcuts.set(Action::CreateBox, 0, letter('w')));
        let empty = reopened(&shortcuts, studio);
        assert_eq!(plays(&empty, "g", KeyPlace::KeyG), None);
    }

    /// A file of the version before wrote a place whose keys another action took as an emptied one:
    /// read, it lost those keys alone, and another profile gives it its own.
    #[test]
    fn a_place_a_file_of_the_version_before_emptied_has_its_keys_in_another_profile() {
        let (Some(moves), Some(creates)) = (
            crate::command::binding_of(Action::ToolMove),
            crate::command::binding_of(Action::CreateBox),
        ) else {
            panic!("a key plays both");
        };
        let file =
            format!("trillion3d-editor-shortcuts 2\nplace {moves} 0 \nplace {creates} 0 G\n");
        let Ok((mut read, ..)) = Shortcuts::read(&file, BoostKey::Shift) else {
            panic!("the file is read");
        };
        assert_eq!(read.combinations(Action::ToolMove), [None, None]);
        read.follow_profile(scheme(NavigationProfile::SelectAndFly).keys());
        assert_eq!(plays(&read, "w", KeyPlace::KeyW), Some(Action::ToolMove));
    }

    /// A digit of the keypad and the same digit of the row of the letters are two keys (issue
    /// 278): each given to an action leaves the other alone, in the file of the shortcuts too. The
    /// fault: with « 1 » given to a command, the 1 of the keypad played it, not its view.
    #[test]
    fn a_digit_of_the_keypad_is_another_key_than_the_one_of_the_row() {
        use crate::navigation::Way;
        use t3dd_controls::widgets::{Key, Mods};
        use t3dd_platform::NamedKey;
        let row = Held::Given(Some((Key::Letter('1'), Mods::NONE)));
        let keypad = Held::Given(Some((Key::Keypad('1'), Mods::NONE)));
        let digit = LogicalKey::Sign("1");
        let pressed = |shortcuts: &Shortcuts, place| shortcuts.action_of(&digit, Some(place), NONE);
        let front = Some(Action::View(ViewSide::Front));
        let made = Some(Action::CreateBox);
        // The menus keep the digits of the row for the bookmarks ([`crate::sysmenu::kept_by_bar`]):
        // a file never gives one, it says so.
        let kept = [(row, 1), (keypad, 0)];
        for ((given, lost), (on_row, on_keypad)) in
            kept.into_iter().zip([(made, front), (None, made)])
        {
            let mut shortcuts = Shortcuts::new();
            assert!(shortcuts.set(Action::CreateBox, 0, given));
            let read = Shortcuts::read(&shortcuts.written(), BoostKey::Shift);
            let Ok((read, left_out, _)) = read else {
                panic!("the file just written is read");
            };
            assert_eq!(left_out.len(), lost, "{left_out:?}");
            let read = left_out.is_empty().then_some(read);
            for mut shortcuts in [shortcuts].into_iter().chain(read) {
                shortcuts.follow_profile(scheme(NavigationProfile::MiddleOrbit).keys());
                assert_eq!(pressed(&shortcuts, KeyPlace::Digit1), on_row, "{given:?}");
                assert_eq!(
                    pressed(&shortcuts, KeyPlace::Numpad1),
                    on_keypad,
                    "{given:?}"
                );
            }
        }
        // A way of the flight takes it too, read by its place.
        let mut shortcuts = Shortcuts::new();
        let ways = |action: &Action| action.context() == KeyContext::Flight;
        let Some(forward) = crate::command::BOUND.into_iter().find(ways) else {
            panic!("a way of the flight");
        };
        assert!(shortcuts.set(forward, 0, keypad));
        let way = |place| shortcuts.way_of((Some(place), &digit), NONE, BoostKey::Shift);
        assert_eq!(way(KeyPlace::Numpad1), Some(Way::Forward));
        assert_eq!(way(KeyPlace::Digit1), None);
        // What a capture reads: the keypad's own digit, or the key it is with its lock off.
        let captured = |logical| crate::command::keypad_typed(logical, Some(KeyPlace::Numpad1));
        assert_eq!(captured(&digit), Some(Key::Keypad('1')));
        assert_eq!(captured(&LogicalKey::Named(NamedKey::End)), None);
        assert_eq!(
            crate::command::keypad_typed(&digit, Some(KeyPlace::Digit1)),
            None
        );
    }

    /// On a French keyboard, the key at the place of a key given to another action plays nothing
    /// the menus do not say.
    #[test]
    fn a_key_given_elsewhere_is_lost_at_its_place_too() {
        let mut shortcuts = Shortcuts::new();
        assert!(shortcuts.set(Action::CreateBox, 0, letter('w')));
        shortcuts.follow_profile(scheme(NavigationProfile::SelectAndFly).keys());
        assert_eq!(shortcuts.words(Action::ToolMove), None);
        assert_eq!(plays(&shortcuts, "z", KeyPlace::KeyW), None);
    }

    /// The file of the shortcuts empties no key of a profile: a combination a person gave plays
    /// first where a profile gives it to another action, whose own key is back with another
    /// profile, the editor closed and opened between the two or not.
    #[test]
    fn the_file_of_the_shortcuts_takes_no_key_from_another_profile() {
        let mut shortcuts = Shortcuts::new();
        assert!(shortcuts.set(Action::CreateBox, 0, letter('w')));
        for profile in NavigationProfile::ALL {
            let read = Shortcuts::read(&shortcuts.written(), BoostKey::Shift);
            let Ok((read, left_out, _)) = read else {
                panic!("the file just written is read");
            };
            assert!(left_out.is_empty(), "{left_out:?}");
            shortcuts = read;
            shortcuts.follow_profile(scheme(profile).keys());
            assert_eq!(
                plays(&shortcuts, "w", KeyPlace::KeyW),
                Some(Action::CreateBox),
                "{profile:?}"
            );
        }
        shortcuts.follow_profile(scheme(NavigationProfile::Studio).keys());
        assert_eq!(
            plays(&shortcuts, "g", KeyPlace::KeyG),
            Some(Action::ToolMove)
        );
        assert_eq!(shortcuts.words(Action::ToolMove), Some("G"));
    }
}

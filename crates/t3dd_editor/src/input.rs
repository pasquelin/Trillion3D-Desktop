//! What the mouse does, apart from the window: functions of a position, that the tests call
//! without a window nor a system. The keys are read by the table of commands (`command.rs`); what
//! the system alone tells of a key is read here.

use t3dd_platform::{KeyModifiers, LogicalKey, NamedKey, WheelUnit};

/// Fixed (format): the main button of the mouse, as `t3dd_platform` numbers it.
pub(crate) const LEFT_BUTTON: u8 = 0;
/// Fixed (format): the second button.
pub(crate) const RIGHT_BUTTON: u8 = 1;
/// Fixed (format): the button of the wheel.
pub(crate) const MIDDLE_BUTTON: u8 = 2;

/// The place in the image of a position of the mouse in the window: both in pixels, from the top
/// left corner, so one is the other.
pub(crate) fn cursor_in_image([x, y]: [f64; t3dd_math::PAIR_PARTS]) -> (f64, f64) {
    (x, y)
}

/// The pointer at `at`, in the pixels of its window, as the controls read it.
pub(crate) fn point_of(at: (f64, f64)) -> (f32, f32) {
    (at.0 as f32, at.1 as f32)
}

/// The lines `delta` moves the wheel by, upward positive: its notches, or the move of two fingers
/// on a trackpad, a line each `points` points (`editor.wheel.points_per_step`) of a screen of
/// `scale` pixels a point.
pub(crate) fn lines_moved((down, unit): (f64, WheelUnit), (scale, points): (f64, f64)) -> f32 {
    match unit {
        WheelUnit::Lines => down as f32,
        WheelUnit::Pixels => (down / (points * scale)) as f32,
    }
}

/// The distance `delta` scrolls a window down by, a line `control` high: its lines
/// ([`lines_moved`], with the pixels a point of the window and the points of a line,
/// `scale_points`: the system gives the move of two fingers in real pixels already, never to be
/// multiplied by the scale again).
pub(crate) fn wheel_down(delta: (f64, WheelUnit), scale_points: (f64, f64), control: i64) -> f32 {
    -lines_moved(delta, scale_points) * control as f32
}

/// The text the key `logical` types with `held`, given to the control that has the focus: its sign,
/// or that of the space bar; none with Command or Control, which make a shortcut, nor for a key of
/// a name, which a control reads by its name.
pub(crate) fn typed_by<'k>(logical: &LogicalKey<'k>, held: KeyModifiers) -> Option<&'k str> {
    match *logical {
        _ if makes_shortcut(held) => None,
        LogicalKey::Sign(sign) => Some(sign),
        LogicalKey::Named(NamedKey::Space) => Some(" "),
        _ => None,
    }
}

/// Whether a key pressed with `held` is a shortcut and types nothing.
pub(crate) fn makes_shortcut(held: KeyModifiers) -> bool {
    held.holds(KeyModifiers::SUPER) || held.holds(KeyModifiers::CONTROL)
}

/// When the bars of scrolling show, as the computer is set, read once at the opening: always, or
/// only while a view scrolls (the bars over the content, the system's default with a trackpad).
pub(crate) fn scroll_bars_shown() -> t3dd_controls::widgets::ScrollShown {
    static SHOWN: std::sync::OnceLock<t3dd_controls::widgets::ScrollShown> =
        std::sync::OnceLock::new();
    *SHOWN.get_or_init(|| shown_of(system_scroll_setting().as_deref()))
}

/// The bars of scrolling the setting `words` of the computer asks: always for « Always », only
/// while scrolling otherwise (« WhenScrolling », and « Automatic », which the system decides by
/// the pointing device and which a trackpad makes so).
fn shown_of(words: Option<&str>) -> t3dd_controls::widgets::ScrollShown {
    match words {
        Some("Always") => t3dd_controls::widgets::ScrollShown::Always,
        _ => t3dd_controls::widgets::ScrollShown::WhileScrolling,
    }
}

/// Whether a press on the track of a bar of scrolling moves the view a page, as the computer is
/// set, read once at the opening (its setting says whether it jumps to the spot pressed instead);
/// `default` where it says nothing.
pub(crate) fn track_pages(default: bool) -> bool {
    static READ: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    READ.get_or_init(system_jumps_to_spot)
        .map_or(default, |jumps| !jumps)
}

/// Whether the computer is set to bring the thumb to the spot pressed on a track, if it is set.
#[cfg(target_os = "macos")]
fn system_jumps_to_spot() -> Option<bool> {
    system_value("AppleScrollerPagingBehavior", |defaults, key| {
        defaults.boolForKey(key)
    })
}

/// The setting `key` of the computer, if it is set, as `read` takes it from its settings.
#[cfg(target_os = "macos")]
fn system_value<T>(
    key: &str,
    read: impl FnOnce(&objc2_foundation::NSUserDefaults, &objc2_foundation::NSString) -> T,
) -> Option<T> {
    let key = objc2_foundation::NSString::from_str(key);
    let defaults = objc2_foundation::NSUserDefaults::standardUserDefaults();
    defaults
        .objectForKey(&key)
        .is_some()
        .then(|| read(&defaults, &key))
}

/// Whether the computer is set to bring the thumb to the spot pressed: none read here.
#[cfg(not(target_os = "macos"))]
fn system_jumps_to_spot() -> Option<bool> {
    None
}

/// The milliseconds within which a second press makes a double click, as the computer is set,
/// read once at the opening; `default` where it says nothing.
pub(crate) fn double_click_ms(default: u64) -> u64 {
    static READ: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    interval_of(*READ.get_or_init(system_double_click), default)
}

/// The milliseconds of the interval of a double click of `seconds` read from the computer;
/// `default` for none, or for a value that is no interval.
fn interval_of(seconds: Option<f64>, default: u64) -> u64 {
    match seconds {
        Some(seconds) if seconds.is_finite() && seconds > 0.0 => {
            (seconds * crate::readout::MILLI).round() as u64
        }
        _ => default,
    }
}

/// The interval of a double click the computer is set to, in seconds, if it is set.
#[cfg(target_os = "macos")]
fn system_double_click() -> Option<f64> {
    system_value("com.apple.mouse.doubleClickThreshold", |defaults, key| {
        defaults.doubleForKey(key)
    })
}

/// The interval of a double click the computer is set to: none read here.
#[cfg(not(target_os = "macos"))]
fn system_double_click() -> Option<f64> {
    None
}

/// The setting of the computer that says when the bars of scrolling show, if it is set.
#[cfg(target_os = "macos")]
fn system_scroll_setting() -> Option<String> {
    let key = objc2_foundation::NSString::from_str("AppleShowScrollBars");
    objc2_foundation::NSUserDefaults::standardUserDefaults()
        .stringForKey(&key)
        .map(|words| words.to_string())
}

/// The setting of the computer that says when the bars of scrolling show: none read here.
#[cfg(not(target_os = "macos"))]
fn system_scroll_setting() -> Option<String> {
    None
}

/// Whether the appearance of the system is dark (`AppleInterfaceStyle` is `Dark`), read at the
/// opening; the main window hears it change afterwards (its theme changed), and the theme
/// `system` of the editor follows it.
pub(crate) fn system_is_dark() -> bool {
    let key = objc2_foundation::NSString::from_str("AppleInterfaceStyle");
    objc2_foundation::NSUserDefaults::standardUserDefaults()
        .stringForKey(&key)
        .is_some_and(|style| style.to_string() == "Dark")
}

/// Whether the accessibility of the system asks to reduce motion (its option « Reduce motion »),
/// read once at the opening: `editor.look.reduce_motion` follows it unless set by hand.
pub(crate) fn system_reduces_motion() -> bool {
    static REDUCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *REDUCED.get_or_init(|| {
        let defaults = objc2_foundation::NSUserDefaults::standardUserDefaults();
        defaults.addSuiteNamed(&objc2_foundation::NSString::from_str(
            "com.apple.universalaccess",
        ));
        defaults.boolForKey(&objc2_foundation::NSString::from_str("reduceMotion"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_of_scrolling_show_as_the_computer_is_set() {
        use t3dd_controls::widgets::ScrollShown;
        assert_eq!(shown_of(Some("Always")), ScrollShown::Always);
        assert_eq!(shown_of(Some("WhenScrolling")), ScrollShown::WhileScrolling);
        assert_eq!(shown_of(Some("Automatic")), ScrollShown::WhileScrolling);
        assert_eq!(shown_of(None), ScrollShown::WhileScrolling);
    }

    #[test]
    fn a_double_click_waits_as_the_computer_is_set_or_the_default_where_it_says_nothing() {
        assert_eq!(interval_of(Some(0.8), 500), 800);
        assert_eq!(interval_of(None, 500), 500);
        assert_eq!(interval_of(Some(0.0), 500), 500, "no interval");
        assert_eq!(interval_of(Some(f64::NAN), 500), 500);
    }

    #[test]
    fn a_position_in_the_window_is_the_same_place_in_the_image() {
        assert_eq!(cursor_in_image([120.5, 80.0]), (120.5, 80.0));
    }

    /// A key types its sign, Option and Shift held or not. Fault posed: Command or Control not read
    /// → the letter of a shortcut typed in the field.
    #[test]
    fn a_key_types_its_sign_but_in_a_shortcut() {
        let (sign, space) = (LogicalKey::Sign("é"), LogicalKey::Named(NamedKey::Space));
        for held in [KeyModifiers::NONE, KeyModifiers::SHIFT, KeyModifiers::ALT] {
            assert_eq!(typed_by(&sign, held), Some("é"));
            assert_eq!(typed_by(&space, held), Some(" "));
        }
        for held in [KeyModifiers::SUPER, KeyModifiers::CONTROL] {
            assert_eq!(typed_by(&sign, held), None);
        }
        let enter = LogicalKey::Named(NamedKey::Enter);
        assert_eq!(typed_by(&enter, KeyModifiers::NONE), None);
    }

    /// A window: a notch scrolls a line, `control` high; two fingers scroll a line each
    /// `editor.wheel.points_per_step` points, the same on a screen of one or two pixels a point
    /// (the system gives their move in real pixels).
    #[test]
    fn two_fingers_scroll_a_window_by_their_points_whatever_the_scale() {
        let control = 24;
        let points = crate::settings::WheelSettings::POINTS_PER_STEP_DEFAULT;
        let notch = (1.0, WheelUnit::Lines);
        assert_eq!(wheel_down(notch, (2.0, points), control), -24.0);
        for scale in [1.0, 2.0] {
            let fingers = (points * scale, WheelUnit::Pixels);
            let down = wheel_down(fingers, (scale, points), control);
            assert_eq!(down, -24.0, "scale {scale}");
        }
    }
}

//! What the mouse does, apart from the window: functions of a position, that the tests call
//! without a window nor a system. The keys are read by the table of commands (`command.rs`).

use winit::dpi::PhysicalPosition;

/// The place in the image of a position of the mouse in the window: both in pixels, from the top
/// left corner, so one is the other.
pub(crate) fn cursor_in_image(position: PhysicalPosition<f64>) -> (f64, f64) {
    (position.x, position.y)
}

/// When the bars of scrolling show, as the computer is set, read once at the opening: always, or
/// only while a view scrolls (the bars over the content, the system's default with a trackpad).
pub(crate) fn scroll_bars_shown() -> crate::widgets::ScrollShown {
    static SHOWN: std::sync::OnceLock<crate::widgets::ScrollShown> = std::sync::OnceLock::new();
    *SHOWN.get_or_init(|| shown_of(system_scroll_setting().as_deref()))
}

/// The bars of scrolling the setting `words` of the computer asks: always for « Always », only
/// while scrolling otherwise (« WhenScrolling », and « Automatic », which the system decides by
/// the pointing device and which a trackpad makes so).
fn shown_of(words: Option<&str>) -> crate::widgets::ScrollShown {
    match words {
        Some("Always") => crate::widgets::ScrollShown::Always,
        _ => crate::widgets::ScrollShown::WhileScrolling,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_of_scrolling_show_as_the_computer_is_set() {
        use crate::widgets::ScrollShown;
        assert_eq!(shown_of(Some("Always")), ScrollShown::Always);
        assert_eq!(shown_of(Some("WhenScrolling")), ScrollShown::WhileScrolling);
        assert_eq!(shown_of(Some("Automatic")), ScrollShown::WhileScrolling);
        assert_eq!(shown_of(None), ScrollShown::WhileScrolling);
    }

    #[test]
    fn a_position_in_the_window_is_the_same_place_in_the_image() {
        assert_eq!(
            cursor_in_image(PhysicalPosition::new(120.5, 80.0)),
            (120.5, 80.0)
        );
    }
}

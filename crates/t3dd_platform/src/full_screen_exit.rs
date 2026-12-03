//! Whether the giving back of a head held in the full screen of the system takes the window of
//! the system's bar off the screen (`docs/design/presentation.md` 16.17 (d)).
//!
//! The boundary only reads and carries out: what it read at the giving back is copied by the
//! caller into a [`GiveBackReading`], and the one choice, [`bar_window_to_put_away`], is made
//! here. It reads nothing, writes nothing, allocates nothing and cannot fail; it is the same on
//! every target, so its test runs everywhere.

/// The window of the bar the head holds, as read at the giving back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BarWindowReading {
    /// The window still exists (the head's weak reference still gives it).
    pub exists: bool,
    /// It is our window.
    pub ours: bool,
    /// It is on the screen.
    pub on_screen: bool,
}

/// Where the content view of the bar the head holds is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentPlace {
    /// In no window, or freed.
    Gone,
    /// In our window.
    OurWindow,
    /// In the window of the bar.
    BarWindow,
    /// In another window, on the screen or not.
    Another {
        /// That window is on the screen.
        on_screen: bool,
    },
}

/// What the boundary read at the giving back, copied by the caller; nothing in it is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiveBackReading {
    /// Our window still exists.
    pub our_window: bool,
    /// Our window carries the style of the full screen.
    pub full_screen: bool,
    /// The window of the bar the head holds.
    pub bar_window: BarWindowReading,
    /// Where the content view of that bar is now (told back by the boundary for the counts; it
    /// does not change the choice).
    pub content_in: ContentPlace,
}

/// Whether the window of the bar is taken off the screen before the bar is given its values:
/// only once the exit from the full screen is finished (`exit_finished`, said by the caller), our
/// window still there and out of the full screen, the window of the bar still there, not ours,
/// and on the screen. Every other case leaves every window where it is.
#[must_use]
pub fn bar_window_to_put_away(read: &GiveBackReading, exit_finished: bool) -> bool {
    let bar = read.bar_window;
    exit_finished
        && read.our_window
        && !read.full_screen
        && bar.exists
        && !bar.ours
        && bar.on_screen
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reading of a finished exit that leaves the window of the bar on the screen.
    const LEFT_ON_SCREEN: GiveBackReading = GiveBackReading {
        our_window: true,
        full_screen: false,
        bar_window: BarWindowReading {
            exists: true,
            ours: false,
            on_screen: true,
        },
        content_in: ContentPlace::BarWindow,
    };

    #[test]
    fn bar_put_away_only_once_the_exit_is_finished() {
        assert!(bar_window_to_put_away(&LEFT_ON_SCREEN, true));
        // Wherever the content view is, the answer is the same.
        for content_in in [
            ContentPlace::Gone,
            ContentPlace::OurWindow,
            ContentPlace::Another { on_screen: true },
            ContentPlace::Another { on_screen: false },
        ] {
            let read = GiveBackReading {
                content_in,
                ..LEFT_ON_SCREEN
            };
            assert!(bar_window_to_put_away(&read, true), "{content_in:?}");
        }
        // The exit not said finished by the caller.
        assert!(!bar_window_to_put_away(&LEFT_ON_SCREEN, false));
        let changed = |change: fn(&mut GiveBackReading)| {
            let mut read = LEFT_ON_SCREEN;
            change(&mut read);
            read
        };
        let refused = [
            (
                "still in full screen",
                changed(|read| read.full_screen = true),
            ),
            ("our window gone", changed(|read| read.our_window = false)),
            (
                "the bar's window is ours",
                changed(|read| read.bar_window.ours = true),
            ),
            (
                "the bar's window off the screen",
                changed(|read| read.bar_window.on_screen = false),
            ),
            (
                "the bar's window gone",
                changed(|read| read.bar_window.exists = false),
            ),
        ];
        for (case, read) in refused {
            assert!(!bar_window_to_put_away(&read, true), "{case}");
        }
    }
}

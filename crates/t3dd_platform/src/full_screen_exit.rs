//! Whether the giving back of a head held in the full screen of the system takes the window of
//! the system's bar off the screen (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 16.17 (d)).
//!
//! The boundary only reads and carries out: it hands what it read at the giving back, a
//! [`GiveBackReading`], to the plan [`GiveBackOnExit`], and the one choice,
//! [`bar_window_to_put_away`], is made here. It reads nothing, writes nothing, allocates nothing
//! and cannot fail; it is the same on every target, so its test runs everywhere.

use t3dd_window_buttons_plan::{GiveBackOrder, GiveBackPlan, GiveBackReading};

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

/// The plan of the giving back of a head, handed to the boundary: the order of
/// [`bar_window_to_put_away`], the exit from the full screen finished or not (`exit_finished`,
/// said by the caller).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiveBackOnExit {
    /// Whether the exit from the full screen is finished.
    pub exit_finished: bool,
}

impl GiveBackPlan for GiveBackOnExit {
    fn order(&mut self, read: &GiveBackReading) -> GiveBackOrder {
        GiveBackOrder {
            put_away_bar_window: bar_window_to_put_away(read, self.exit_finished),
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_window_buttons_plan::{BarWindowReading, ContentPlace};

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

    /// The plan handed to the boundary orders what the choice says, the exit finished or not.
    /// Red if `GiveBackOnExit` drops or inverts `exit_finished`, or orders without the choice.
    #[test]
    fn the_plan_orders_the_choice_with_its_exit() {
        for exit_finished in [true, false] {
            let order = GiveBackOnExit { exit_finished }.order(&LEFT_ON_SCREEN);
            assert_eq!(order.put_away_bar_window, exit_finished, "{exit_finished}");
        }
        let gone = GiveBackReading {
            our_window: false,
            ..LEFT_ON_SCREEN
        };
        let order = GiveBackOnExit {
            exit_finished: true,
        }
        .order(&gone);
        assert!(!order.put_away_bar_window);
    }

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

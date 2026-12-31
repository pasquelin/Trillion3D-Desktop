//! The calls of AppKit for the buttons of one window: those that move them go through the boundary
//! crate (`t3dd_metal_bridge`); the press being received and the choice of the person for a double
//! click are read by safe methods. Main thread only.

use objc2_app_kit::{NSApplication, NSEventType};
use objc2_foundation::{NSUserDefaults, ns_string};
use t3dd_metal_bridge::{
    BarState, ButtonsPlacement, FullScreenHead, HeadAnswer, TitleBarPlace, enter_full_screen,
    hold_full_screen_head, leave_full_screen, main_thread, place_system_buttons, read_menu_band,
    release_full_screen_head, restore_system_buttons, show_full_screen_signs,
};
use t3dd_platform::{
    ButtonsOnRow, GiveBackOnExit, HeadOnRow, HeaderWindow, MenuBandReading, PlaceBack,
    SystemButtonsRow, button_group,
};

use t3dd_window_buttons_plan::ContentPlace;

use super::system_buttons::{ButtonsBridge, GivenBack, Holding, Placement, WindowReading};
use crate::state::FullScreenBar;

/// The bridge of one window: what the system had before, to give back.
#[derive(Debug, Default)]
pub(crate) struct AppKitBridge {
    /// The place of the buttons before the first move, in the title bar the window has now.
    before: Option<TitleBarPlace>,
    /// The head held in full screen; dropped, it gives itself back.
    head: Option<FullScreenHead>,
}

/// The bridge of a window, nothing held.
pub(crate) fn boxed() -> Box<dyn ButtonsBridge> {
    Box::new(AppKitBridge::default())
}

impl ButtonsBridge for AppKitBridge {
    fn read(&mut self, window: &dyn HeaderWindow) -> Option<WindowReading> {
        let main = main_thread().ok()?;
        let band = read_menu_band(&window.handle()?, main).ok()?;
        Some(WindowReading {
            menu_shown_pt: band.menu_shown_pt,
            band: MenuBandReading {
                full_screen: band.full_screen,
                left_by_system_pt: band.left_by_system_pt,
                menu_bar_reported: band.menu_bar_reported,
                safe_top_pt: band.safe_top_pt,
                scale: band.scale,
            },
        })
    }

    fn place(
        &mut self,
        window: &dyn HeaderWindow,
        row: &SystemButtonsRow,
        tolerance_pt: f64,
    ) -> Placement {
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return Placement::NoButtons;
        };
        let mut plan = ButtonsOnRow::new(*row, tolerance_pt);
        match place_system_buttons(&handle, main, &mut plan) {
            Ok(ButtonsPlacement::Placed {
                buttons_pt, before, ..
            }) => {
                // The place of the system is the one before our first move: kept until AppKit makes
                // another title bar.
                if let Some(read) = before
                    && !self
                        .before
                        .as_ref()
                        .is_some_and(|kept| kept.same_bar(&read))
                {
                    self.before = Some(read);
                }
                Placement::OnRow(button_group(&buttons_pt))
            }
            Ok(ButtonsPlacement::SystemPlaced) => Placement::BySystem,
            Ok(ButtonsPlacement::NoButtons) => Placement::NoButtons,
            Ok(ButtonsPlacement::Unplaced { .. }) | Err(_) => Placement::Unplaced,
        }
    }

    fn restore(&mut self, window: &dyn HeaderWindow, tolerance_pt: f64) -> bool {
        let Some(before) = &self.before else {
            return true;
        };
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return false;
        };
        let mut plan = PlaceBack::new(tolerance_pt);
        let given = match restore_system_buttons(&handle, main, before, &mut plan) {
            Ok(ButtonsPlacement::Placed { .. } | ButtonsPlacement::NoButtons) => true,
            // The full screen, or another title bar: nothing to give back once ours is gone.
            Ok(ButtonsPlacement::SystemPlaced) => !before.bar_alive(),
            Ok(ButtonsPlacement::Unplaced { .. }) | Err(_) => false,
        };
        if given {
            self.before = None;
        }
        given
    }

    fn hold(
        &mut self,
        window: &dyn HeaderWindow,
        row: &SystemButtonsRow,
        tolerance_pt: f64,
    ) -> Holding {
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return Holding::NotYet;
        };
        let mut plan = HeadOnRow::new(*row, tolerance_pt);
        match hold_full_screen_head(&handle, main, &mut plan, &mut self.head) {
            Ok(HeadAnswer::Held {
                buttons_pt, bar, ..
            }) => Holding::Held(
                button_group(&buttons_pt),
                match bar {
                    BarState::Hidden => FullScreenBar::Hidden,
                    BarState::NotFound => FullScreenBar::NotFound,
                    BarState::InWindow => FullScreenBar::InWindow,
                },
            ),
            Ok(HeadAnswer::NotFullScreen | HeadAnswer::NoButtons) => Holding::NotYet,
            Ok(HeadAnswer::Unheld { .. }) | Err(_) => Holding::Unheld,
        }
    }

    fn release(&mut self, exit_finished: bool) -> GivenBack {
        let (Some(head), Ok(main)) = (self.head.take(), main_thread()) else {
            return GivenBack::default();
        };
        let given = release_full_screen_head(main, head, &mut GiveBackOnExit { exit_finished });
        GivenBack {
            bar_put_away: given.bar_window_put_away,
            bar_in_another_window: matches!(given.content_in, ContentPlace::Another { .. }),
        }
    }

    fn signs(&mut self, shown: bool) {
        if let (Some(head), Ok(main)) = (&self.head, main_thread()) {
            show_full_screen_signs(main, head, shown);
        }
    }

    fn leave(&mut self, window: &dyn HeaderWindow) -> Option<bool> {
        leave_full_screen(&window.handle()?, main_thread().ok()?).ok()
    }

    fn enter(&mut self, window: &dyn HeaderWindow) -> Option<bool> {
        enter_full_screen(&window.handle()?, main_thread().ok()?).ok()
    }

    fn clicks(&self) -> usize {
        let Ok(main) = main_thread() else {
            return 0;
        };
        // The count is one of a press alone: AppKit refuses to give it for another event.
        NSApplication::sharedApplication(main)
            .currentEvent()
            .filter(|event| event.r#type() == NSEventType::LeftMouseDown)
            .map_or(0, |event| usize::try_from(event.clickCount()).unwrap_or(0))
    }

    fn double_click_choice(&self) -> Option<String> {
        NSUserDefaults::standardUserDefaults()
            .stringForKey(ns_string!("AppleActionOnDoubleClick"))
            .map(|name| name.to_string())
    }
}

//! The three buttons of the system of the main window (close, minimize, zoom), moved onto the line
//! of the content of the header by the bridge (`docs/design/presentation.md` 15.1, 15.4): the
//! system draws them and answers their clicks; the editor only says where their row is, and asks
//! again whenever the system may have put them back at its own place. A call when they are in
//! place only reads: nothing is asked at an image.

use raw_window_handle::HasWindowHandle;
use t3dd_metal_bridge::{ButtonRow, ButtonsPlacement, main_thread, place_system_buttons};
use winit::event::WindowEvent;
use winit::window::Window;

use crate::events_log::EventsLog;
use crate::theme;

/// The row the buttons are centred in at `scale` pixels to the point, in points from the window's
/// top-left corner: the line of the content of the header, as the header lays it.
pub(crate) fn row(scale: f64) -> ButtonRow {
    let (air, line) = theme::header_line(scale);
    ButtonRow {
        top_pt: air as f64 / scale,
        height_pt: line as f64 / scale,
        left_pt: theme::SYSTEM_BUTTONS_LEFT,
        tolerance_pt: theme::SYSTEM_BUTTONS_TOLERANCE,
    }
}

/// Whether `event` of the main window may have put the buttons back at the system's place: a new
/// size (full screen in and out comes as one), a new density, a new theme, the focus gained or
/// lost (15.4).
pub(crate) fn asks_placement(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::ThemeChanged(_)
            | WindowEvent::Focused(_)
    )
}

/// What a placement answered, as the journal tells it: told when it changes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    /// At the row: the rectangle of the three, and whether the call moved them.
    Placed([f64; 4], bool),
    /// Where the system put them (full screen).
    System,
    /// No buttons to place.
    None,
    /// Not placed; whether they are as before the call.
    Unplaced(bool),
    /// The call failed: the editor goes on, the buttons stay where they are.
    Failed,
}

/// The placing of the buttons of the main window.
#[derive(Debug, Default)]
pub(crate) struct SystemButtons {
    /// The last answer told.
    told: Option<Answer>,
    /// Whether a failure was written on the error output: once in a run.
    failure_written: bool,
}

impl SystemButtons {
    /// Places the buttons of `window` on the line of its header; what the bridge answers is told
    /// in `events` when it changes, the first failure on the error output too. Never fails: the
    /// buttons stay where they are.
    pub(crate) fn place(&mut self, window: &Window, events: &mut EventsLog) {
        let placed = main_thread()
            .map_err(|error| error.code().to_owned())
            .and_then(|main| {
                let handle = window.window_handle().map_err(|error| error.to_string())?;
                place_system_buttons(&handle, main, &row(window.scale_factor()))
                    .map_err(|error| error.code().to_owned())
            });
        let answer = match &placed {
            Ok(ButtonsPlacement::Placed {
                group_pt, moved, ..
            }) => Answer::Placed(*group_pt, *moved),
            Ok(ButtonsPlacement::SystemPlaced) => Answer::System,
            Ok(ButtonsPlacement::NoButtons) => Answer::None,
            Ok(ButtonsPlacement::Unplaced { as_before }) => Answer::Unplaced(*as_before),
            Err(_) => Answer::Failed,
        };
        if let Err(error) = &placed
            && !self.failure_written
        {
            self.failure_written = true;
            eprintln!("p2-apercu: the buttons of the window left where they are: {error}");
        }
        if self.told != Some(answer) {
            events.fact(format_args!("system buttons: {answer:?}"));
            self.told = Some(answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::{PhysicalPosition, PhysicalSize};
    use winit::event::DeviceId;
    use winit::window::Theme;

    /// A new size (full screen in and out among them), a new theme, the focus gained or lost: the
    /// buttons are asked again; an image or a move of the pointer asks nothing. (A new density
    /// cannot be made outside the window library: it is in the same arm.)
    #[test]
    fn each_change_the_system_lays_its_buttons_out_at_asks_them_back_on_the_line() {
        for event in [
            WindowEvent::Resized(PhysicalSize::new(800, 600)),
            WindowEvent::ThemeChanged(Theme::Dark),
            WindowEvent::Focused(true),
            WindowEvent::Focused(false),
        ] {
            assert!(asks_placement(&event), "{event:?}");
        }
        for event in [
            WindowEvent::RedrawRequested,
            WindowEvent::CursorMoved {
                device_id: DeviceId::dummy(),
                position: PhysicalPosition::new(1.0, 1.0),
            },
        ] {
            assert!(!asks_placement(&event), "{event:?}");
        }
    }
}

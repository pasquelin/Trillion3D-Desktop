//! The buttons of Windows, asked through the boundary crate.

use t3dd_math::Rect;
use t3dd_platform::{HeaderWindow, WindowId};
use t3dd_win32_bridge::{Caption, CaptionForm};

use super::caption::{SystemCaption, SystemHabits};

/// The buttons of the windows served.
#[derive(Default)]
pub(crate) struct Win32Caption {
    held: Vec<(WindowId, Caption)>,
}

impl Win32Caption {
    /// Shows `form` in `window`, whose messages are read from the first time on: none when Windows
    /// refuses.
    fn show(
        &mut self,
        id: WindowId,
        window: &dyn HeaderWindow,
        form: CaptionForm,
    ) -> Option<&Caption> {
        let at = match self.held.iter().position(|(held, _)| *held == id) {
            Some(at) => at,
            None => {
                let caption = Caption::of(&window.handle()?).ok()?;
                self.held.push((id, caption));
                self.held.len() - 1
            }
        };
        let (_, caption) = self.held.get(at)?;
        caption.show(form).ok()?;
        Some(caption)
    }
}

impl SystemCaption for Win32Caption {
    fn draw(&mut self, id: WindowId, window: &dyn HeaderWindow, header_px: u32) -> Option<Rect> {
        self.show(id, window, CaptionForm::System { header_px })?
            .system_buttons_px()
    }

    fn leave(&mut self, id: WindowId, window: &dyn HeaderWindow, maximize_px: Option<Rect>) {
        // Refused, the buttons of the interface work all the same: only the menu of places is not there.
        let _refused = self.show(id, window, CaptionForm::Drawn { maximize_px });
    }

    fn habits(&self, window: &dyn HeaderWindow) -> Option<SystemHabits> {
        let hand = t3dd_win32_bridge::pointer_hand(&window.handle()?)?;
        Some(SystemHabits {
            double_click_ms: hand.double_click_ms,
            border_pt: f64::from(hand.border_px) / window.scale(),
        })
    }

    fn forget(&mut self, id: WindowId) {
        self.held.retain(|(held, _)| *held != id);
    }
}

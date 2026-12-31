//! An alert of Windows made of its request, and its end read.

use std::sync::Arc;

use t3dd_win32_bridge::{AlertButtons, AlertPicture, show_alert};

use super::system_words::laid;
use crate::alert::{AlertLevel, AlertRequest};
use crate::asked::AnswerOrigin;
use crate::settings::OsDialogSettings;
use crate::shell::win32::{Shows, Win32Box};

/// Fixed (standard): the most buttons of a message box of the system: Yes, No and Cancel.
const MESSAGE_BUTTONS_MOST: usize = 3;

impl Win32Box for AlertRequest {
    fn shows(&self, limits: &OsDialogSettings, caption: &Arc<str>) -> Option<Shows<Self>> {
        // Its buttons say the words of the system, three at most: too little for what a person alone
        // may choose, and for a fourth choice.
        if self.person_only || self.buttons.len() > MESSAGE_BUTTONS_MOST {
            return None;
        }
        let picture = match self.level {
            AlertLevel::Info => AlertPicture::Information,
            AlertLevel::Warning => AlertPicture::Warning,
            AlertLevel::Error => AlertPicture::Error,
        };
        let buttons = match self.buttons.len() {
            0 | 1 => AlertButtons::Ok,
            2 => AlertButtons::OkCancel,
            _ => AlertButtons::YesNoCancel,
        };
        let made = laid(self, limits);
        let caption = Arc::clone(caption);
        Some(Box::new(move |owner| {
            let pressed = show_alert(owner, &caption, &made.text, picture, buttons, made.enter);
            match pressed.and_then(|place| made.places.get(place).copied()) {
                Some(button) => (Some(button), AnswerOrigin::Person),
                None => (None, AnswerOrigin::System),
            }
        }))
    }
}

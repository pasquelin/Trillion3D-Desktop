//! The alerts of Windows, each held by a thread of its own: the box of the system does not give its
//! thread back before its answer, and the thread of the windows never waits.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_module::ModuleOpener;
use t3dd_platform::HeaderWindow;
use t3dd_tasks::{DedicatedClass, DedicatedContext, DedicatedSpec};
use t3dd_win32_bridge::{AlertButtons, AlertPicture, AlertThread, BoxOwner, show_alert};

use super::system_words::laid;
use crate::alert::{AlertLevel, AlertRequest};
use crate::asked::AnswerOrigin;
use crate::shell::door::ModalDoor;
use crate::shell::sheet::{Chosen, Opening, SheetsBridge};
use crate::state::Shared;

/// Fixed (format): the name of the thread that holds an alert, in the list of the threads.
const THREAD_NAME: &str = "t3dd-os-dialog";

/// An alert whose thread runs.
struct Held {
    request: u64,
    owner: BoxOwner,
    door: Arc<ModalDoor>,
    /// Its box is gone, and gave its window back.
    gone: Arc<AtomicBool>,
}

/// The alerts of Windows.
pub(crate) struct Win32Alerts {
    shared: Arc<Shared>,
    opener: ModuleOpener,
    class: DedicatedClass,
    /// What the title bar of an alert says.
    caption: Arc<str>,
    held: Vec<Held>,
}

impl Win32Alerts {
    pub(crate) fn new(
        shared: Arc<Shared>,
        opener: ModuleOpener,
        class: DedicatedClass,
        caption: &str,
    ) -> Self {
        Self {
            shared,
            opener,
            class,
            caption: caption.into(),
            held: Vec::new(),
        }
    }
}

impl SheetsBridge<AlertRequest> for Win32Alerts {
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        asked: &AlertRequest,
        chosen: Chosen<AlertRequest>,
    ) -> Opening {
        // Its buttons say the words of the system: too little for what a person alone may choose.
        if asked.person_only {
            return Opening::Absent;
        }
        let Some(owner) = window.handle().and_then(|handle| BoxOwner::of(&handle)) else {
            return Opening::Absent;
        };
        self.held.retain(|held| !held.gone.load(Ordering::Acquire));
        // A box that closes gives its window back, which would take it from the next one.
        if self.held.iter().any(|held| held.owner == owner) {
            return Opening::Busy;
        }
        let picture = match asked.level {
            AlertLevel::Info => AlertPicture::Information,
            AlertLevel::Warning => AlertPicture::Warning,
            AlertLevel::Error => AlertPicture::Error,
        };
        let buttons = match asked.buttons.len() {
            0 | 1 => AlertButtons::Ok,
            2 => AlertButtons::OkCancel,
            _ => AlertButtons::YesNoCancel,
        };
        let made = laid(asked, &self.shared.values.load().os_dialog);
        let caption = Arc::clone(&self.caption);
        let (door, gone) = (
            Arc::new(ModalDoor::default()),
            Arc::new(AtomicBool::new(false)),
        );
        let held = Held {
            request,
            owner,
            door: Arc::clone(&door),
            gone: Arc::clone(&gone),
        };
        let body = move |_: &DedicatedContext| {
            let here = AlertThread::here(owner);
            // A message refused leaves the alert to the person: nothing else closes it from here.
            let closes = Box::new(move || {
                let _taken = here.close_alert();
            });
            let mut pressed = None;
            if door.opens(request, closes) {
                pressed = show_alert(owner, &caption, &made.text, picture, buttons, made.enter);
                door.shut();
            }
            gone.store(true, Ordering::Release);
            // Closed by a command, it is answered already: this answer is then left out.
            match pressed.and_then(|place| made.places.get(place).copied()) {
                Some(button) => chosen(Some(button), AnswerOrigin::Person),
                None => chosen(None, AnswerOrigin::System),
            }
        };
        let spec = DedicatedSpec {
            class: Some(self.class.class()),
            ..DedicatedSpec::sleeping_service(THREAD_NAME)
        };
        match self.opener.spawn_dedicated(spec, Box::new(body)) {
            Ok(_thread) => {
                self.held.push(held);
                Opening::Open
            }
            // The module may stop as the thread starts: its box then never shows, or closes.
            Err(_) => {
                held.door.close(request);
                Opening::Absent
            }
        }
    }

    fn close(&mut self, request: u64) {
        for held in self.held.iter().filter(|held| held.request == request) {
            held.door.close(request);
        }
    }

    /// Only an alert for a person alone waits for the release, and none is shown here.
    fn mouse_held(&self) -> bool {
        false
    }
}

//! The boxes of files of the desktop of Linux: its portal shows them (`portal`), or the program `zenity`
//! (`zenity`), by the choice of `system_ui.os_dialog.linux_file_box`.
//!
//! Each box open has a thread of its own, which asks the desktop, sleeps until the person answers, and
//! ends with the box: the main thread starts it and closes it, and waits for it never. It holds the
//! window meanwhile, whose handle the desktop attaches the box to.

pub(crate) mod look;
mod portal;
#[cfg(test)]
mod tests;
pub(crate) mod zenity;

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Arc, Mutex};

use t3dd_base::ErrorCode;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_module::ModuleOpener;
use t3dd_platform::{HeaderWindow, WindowKeepAlive};
use t3dd_tasks::{DedicatedContext, DedicatedSpec};

use crate::asked::AnswerOrigin;
use crate::codes;
use crate::file_dialog::{FileDialogRequest, FileDialogShared, FileFilter};
use crate::settings::{LinuxFileBox, OsDialogSettings};
use crate::shell::sheet::{Chosen, Opening, SheetsBridge};
use crate::sleeper::Sleeper;
use crate::state::Shared;

/// Fixed (format): the name of the thread of a box, in the list of the threads, before its number.
const THREAD_NAME: &str = "system_ui.file_dialog";

/// How a box the desktop showed ended.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Ended {
    /// The person chose these paths, whole.
    Chosen(Vec<PathBuf>),
    /// The person closed the box, and chose nothing.
    GivenUp,
    /// The desktop ended it itself: why.
    Lost(ErrorCode),
}

/// What a way to show a box came to; an error where it showed none, and another way may.
type Shown = Result<Ended, ErrorCode>;

/// What closes a box from the main thread.
#[derive(Debug, Default)]
pub(crate) struct Closing {
    closed: AtomicBool,
    /// The thread of the box, asleep on the portal.
    sleeper: Sleeper,
    /// The program that shows the box, on whose end its thread waits.
    program: Mutex<Option<Child>>,
}

impl Closing {
    pub(crate) fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Takes the box off the screen. Returns at once.
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.sleeper.wake();
        self.end_program();
    }

    /// `program` shows the box from now on.
    fn holds(&self, program: Child) {
        *self.program.locked() = Some(program);
        // Closed before the program was held: nothing else would end it.
        if self.closed() {
            self.end_program();
        }
    }

    fn end_program(&self) {
        if let Some(program) = self.program.locked().as_ref() {
            // Its whole group: one that starts the true program would leave its box on the screen. The
            // number is still its own, not waited for yet; one that ended already has nothing to end.
            let group = rustix::process::Pid::from_child(program);
            let _ended = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
    }

    /// The program back, to wait for its end without holding the main thread.
    fn gives_back(&self) -> Option<Child> {
        self.program.locked().take()
    }
}

/// What hands the answer to the line of the boxes: always, even when its thread never ran.
struct Answering(Chosen<FileDialogRequest>);

impl Drop for Answering {
    fn drop(&mut self) {
        // Nothing, once the box is answered.
        let why = codes::FILE_DIALOG_NOT_STARTED;
        (self.0)(Some(Err(why)), AnswerOrigin::System);
    }
}

impl Answering {
    fn says(&self, ended: Ended) {
        match ended {
            Ended::Chosen(paths) => (self.0)(Some(Ok(paths)), AnswerOrigin::Person),
            Ended::GivenUp => (self.0)(None, AnswerOrigin::Person),
            Ended::Lost(why) => (self.0)(Some(Err(why)), AnswerOrigin::System),
        }
    }
}

/// What a box is asked of by the choice `chosen`, in the order it is.
const fn ways(chosen: LinuxFileBox) -> &'static [LinuxFileBox] {
    match chosen {
        LinuxFileBox::Auto => &[LinuxFileBox::Portal, LinuxFileBox::Zenity],
        LinuxFileBox::Portal => &[LinuxFileBox::Portal],
        LinuxFileBox::Zenity => &[LinuxFileBox::Zenity],
    }
}

/// How long the portal has for each question before it shows a box.
fn portal_within(rules: &OsDialogSettings) -> Duration {
    Duration::from_millis(u64::from(rules.portal_answer_ms))
}

/// The path written by `bytes`; none for one that is not whole.
fn whole_path(bytes: Vec<u8>) -> Option<PathBuf> {
    let path = PathBuf::from(OsString::from_vec(bytes));
    path.is_absolute().then_some(path)
}

/// The name of `filter` for the person, then its patterns: a filter without a name, which the portal
/// refuses, is named by its patterns.
fn shown_filter(filter: &FileFilter) -> (String, Vec<String>) {
    let patterns: Vec<_> = filter
        .extensions
        .iter()
        .map(|end| pattern_of(end))
        .collect();
    let mut name = filter.name.trim().to_owned();
    if name.is_empty() {
        let ends: Vec<_> = filter
            .extensions
            .iter()
            .map(|end| format!("*.{end}"))
            .collect();
        name = ends.join(", ");
    }
    (name, patterns)
}

/// The pattern of the files that end by `extension`, in small letters or in capitals: the desktop tells
/// them apart, and a person does not.
fn pattern_of(extension: &str) -> String {
    let mut pattern = "*.".to_owned();
    for letter in extension.chars() {
        let (small, capital) = (letter.to_ascii_lowercase(), letter.to_ascii_uppercase());
        if small != capital {
            pattern.extend(['[', small, capital, ']']);
        } else if letter == '[' {
            pattern.push_str("[[]");
        } else {
            pattern.push(letter);
        }
    }
    pattern
}

/// Asks `dialog` of the desktop over the window `hold`, and waits for its end, by each way `rules` let
/// it take, told to `says_way`; none once the box is closed.
fn asked(
    dialog: &FileDialogRequest,
    hold: &WindowKeepAlive,
    closing: &Closing,
    rules: &OsDialogSettings,
    says_way: &dyn Fn(&'static str),
) -> Option<Ended> {
    let mut why = codes::FILE_DIALOG_NO_DESKTOP_BOX;
    for &way in ways(rules.linux_file_box) {
        if closing.closed() {
            return None;
        }
        if way == LinuxFileBox::Zenity {
            // One that is not here says less than the portal did.
            if let Some(program) = zenity::started(dialog, hold) {
                says_way(way.name());
                return zenity::ended(program, dialog.many, closing);
            }
            continue;
        }
        says_way(way.name());
        let within = portal_within(rules);
        match portal::ask(dialog, hold, closing, within)? {
            Ok(ended) => return Some(ended),
            Err(refusal) => why = refusal,
        }
    }
    Some(Ended::Lost(why))
}

/// The boxes open, each on a thread of its own, closed with this value: the thread of one still open would
/// wait for the person for ever.
pub(crate) struct OpenBoxes {
    opener: ModuleOpener,
    /// Their requests, and what closes them.
    open: Vec<(u64, Arc<Closing>)>,
}

impl Drop for OpenBoxes {
    fn drop(&mut self) {
        for (_, closing) in &self.open {
            closing.close();
        }
    }
}

impl OpenBoxes {
    pub(crate) const fn new(opener: ModuleOpener) -> Self {
        Self {
            opener,
            open: Vec::new(),
        }
    }

    /// Starts the thread `name` that shows the box `request` by `body`. One refused lets `body` go, never
    /// run.
    pub(crate) fn starts(
        &mut self,
        name: &'static str,
        request: u64,
        body: impl FnOnce(&Closing) + Send + 'static,
    ) -> Opening {
        let closing = Arc::new(Closing::default());
        let closes = Arc::clone(&closing);
        let spec = DedicatedSpec::sleeping_service(name);
        let number = t3dd_base::saturated_u32(usize::try_from(request).unwrap_or(usize::MAX));
        let body = Box::new(move |_: &DedicatedContext| body(&closes));
        if self
            .opener
            .spawn_dedicated_indexed(spec, number, body)
            .is_err()
        {
            // The module stopped as the thread started: it ends too.
            closing.close();
            return Opening::Absent;
        }
        self.open.push((request, closing));
        Opening::Open
    }

    /// Takes the box `request` off the screen; nothing when it is not open.
    pub(crate) fn close(&mut self, request: u64) {
        self.open.retain(|(of, closing)| {
            if *of == request {
                closing.close();
            }
            *of != request
        });
    }
}

/// The boxes of files of the desktop, on the main thread.
pub(crate) struct DesktopBoxes {
    shared: Arc<Shared>,
    /// The boxes asked, where each says its way.
    asked: Arc<FileDialogShared>,
    open: OpenBoxes,
}

impl DesktopBoxes {
    pub(crate) fn new(
        shared: Arc<Shared>,
        asked: Arc<FileDialogShared>,
        opener: ModuleOpener,
    ) -> Self {
        Self {
            shared,
            asked,
            open: OpenBoxes::new(opener),
        }
    }
}

impl SheetsBridge<FileDialogRequest> for DesktopBoxes {
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        asked_for: &FileDialogRequest,
        chosen: Chosen<FileDialogRequest>,
    ) -> Opening {
        let Some(hold) = window.keep_alive() else {
            return Opening::Absent;
        };
        let answering = Answering(chosen);
        let dialog = asked_for.clone();
        let (shared, boxes) = (Arc::clone(&self.shared), Arc::clone(&self.asked));
        let rules = self.shared.values.load().os_dialog.clone();
        // A thread refused lets its body go, which answers the box.
        self.open.starts(THREAD_NAME, request, move |closing| {
            let says_way = |way| {
                shared.say_file_box_way(way);
                boxes.say_way(request, way);
            };
            let ended = asked(&dialog, &hold, closing, &rules, &says_way);
            // The window may close once its box is answered.
            drop(hold);
            if let Some(ended) = ended {
                answering.says(ended);
            }
        })
    }

    fn close(&mut self, request: u64) {
        self.open.close(request);
    }

    /// A box of files loses nothing: it opens though a button is held.
    fn mouse_held(&self) -> bool {
        false
    }
}

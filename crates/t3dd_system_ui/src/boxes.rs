//! The boxes of the system a program that hosts engines shows of its own, the editor first: its questions
//! and its boxes of files outlive the engine under it, so they live in none.
//!
//! They are those of the module, request, checks and drawing: nothing is written twice. And the two are
//! counted together: one box at a time, whoever asked it. A box of the program waits only for the one of
//! the module on the screen; the next ones of the module wait for it. A game that asks box after box thus
//! never keeps the question of the program, what to save before it closes, off the screen.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use t3dd_base::{EngineError, Nanos};
use t3dd_platform::{HeaderWindows, WindowId};

use crate::alert::{AlertRequest, AlertShared, AlertState};
use crate::file_dialog::{FileDialogRequest, FileDialogShared, FileDialogState};
use crate::popup::SystemBoxKind;
use crate::settings::Values;
use crate::shell::SystemPart as _;
use crate::shell::sheet::{SheetsBridge, SheetsLine};
use crate::state::{Shared, SystemUi};

/// The boxes of a program, on its main thread, over the windows it holds.
///
/// Ask one ([`Self::open_alert`], [`Self::open_file_dialog`]), call [`Self::serve`] at each turn of the
/// loop, and read the answer at a next one: nothing waits. The end of a box is a turn of the loop itself.
pub struct ProgramBoxes {
    shared: Arc<Shared>,
    alerts: Arc<AlertShared>,
    file_dialogs: Arc<FileDialogShared>,
    alerts_line: SheetsLine<AlertRequest>,
    file_dialogs_line: SheetsLine<FileDialogRequest>,
}

impl core::fmt::Debug for ProgramBoxes {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ProgramBoxes").finish_non_exhaustive()
    }
}

#[cfg(target_os = "macos")]
impl Default for ProgramBoxes {
    fn default() -> Self {
        use crate::shell::appkit::AppKitSheets;
        Self::over(
            Box::new(AppKitSheets::default()),
            Box::new(AppKitSheets::default()),
        )
    }
}

impl ProgramBoxes {
    fn over(
        alerts_bridge: Box<dyn SheetsBridge<AlertRequest>>,
        files_bridge: Box<dyn SheetsBridge<FileDialogRequest>>,
    ) -> Self {
        // No header is served here, hence no slot of one.
        let shared = Arc::new(Shared::new(0, Values::default()));
        // Nobody to tell: the program reads the answers at each turn, and the end of a box is one.
        let alerts = Arc::new(AlertShared::new(Box::new(|_, _| {})));
        let file_dialogs = Arc::new(FileDialogShared::new(Box::new(|_, _| {})));
        Self {
            alerts_line: SheetsLine::new(Arc::clone(&alerts), Arc::clone(&shared), alerts_bridge),
            file_dialogs_line: SheetsLine::new(
                Arc::clone(&file_dialogs),
                Arc::clone(&shared),
                files_bridge,
            ),
            shared,
            alerts,
            file_dialogs,
        }
    }

    /// Asks `alert` over `window` and returns at once: the number of the request.
    ///
    /// # Errors
    ///
    /// `system_ui.alert.invalid`; `system_ui.alert_destructive_default`; `system_ui.busy`.
    pub fn open_alert(&self, window: WindowId, alert: AlertRequest) -> Result<u64, EngineError> {
        alert.checked()?;
        let rooms = &self.shared.values.load().os_dialog;
        self.alerts
            .ask(Some(window), alert, AlertState::Asked, rooms)
    }

    /// Where the alert `request` stands.
    pub fn alert(&self, request: u64) -> Option<AlertState> {
        self.alerts.view(request).map(|kept| kept.state)
    }

    /// Takes the alert `request` away, answered by the button that loses nothing; nothing when it is
    /// answered already.
    pub fn close_alert(&self, request: u64) {
        self.alerts.close(request);
    }

    /// Asks the box of files `dialog` over `window` and returns at once: the number of the request.
    ///
    /// # Errors
    ///
    /// `system_ui.file_dialog.invalid`; `system_ui.busy`.
    pub fn open_file_dialog(
        &self,
        window: WindowId,
        dialog: FileDialogRequest,
    ) -> Result<u64, EngineError> {
        dialog.checked()?;
        let rooms = &self.shared.values.load().os_dialog;
        self.file_dialogs
            .ask(Some(window), dialog, FileDialogState::Asked, rooms)
    }

    /// Where the box of files `request` stands.
    pub fn file_dialog(&self, request: u64) -> Option<FileDialogState> {
        self.file_dialogs.view(request).map(|kept| kept.state)
    }

    /// Takes the box of files `request` away, nothing chosen; nothing when it is answered already.
    pub fn close_file_dialog(&self, request: u64) {
        self.file_dialogs.close(request);
    }

    /// Whether a box of the program shows or waits for its turn.
    pub fn waits(&self) -> bool {
        self.alerts.holds() || self.file_dialogs.holds()
    }

    /// A turn of the main thread, `service` the module of the engine served, if one is: the boxes that
    /// may show do, the answered ones go. Reads a few flags at rest: nothing is asked of the system.
    pub fn serve(
        &mut self,
        windows: &mut dyn HeaderWindows,
        service: Option<&SystemUi>,
        now: Nanos,
    ) {
        let shown = self.alerts_line.shows() || self.file_dialogs_line.shows();
        let waits = shown || self.waits();
        if let Some(service) = service {
            // The one of the module on the screen stays; its next ones come after those of the program.
            let blocked = !shown && service.box_shown();
            self.shared.boxes_held.store(blocked, Ordering::Release);
            service.hold_boxes(waits.then(|| {
                if self.alerts.holds() {
                    SystemBoxKind::Alert
                } else {
                    SystemBoxKind::Files
                }
            }));
            if waits {
                // The delays of the project served.
                self.shared.values.store(service.shared.values.load_full());
            }
        } else {
            self.shared.boxes_held.store(false, Ordering::Release);
        }
        self.alerts_line.serve(windows, now);
        self.file_dialogs_line.serve(windows, now);
    }

    /// The window `window` is about to close: its boxes go before it, answered by what loses nothing.
    pub fn closing(&mut self, window: WindowId) {
        self.alerts_line.let_go(window);
        self.file_dialogs_line.let_go(window);
    }

    /// When a box that could not show yet is tried again, by the clock given to [`Self::serve`].
    pub fn due(&self) -> Option<Nanos> {
        [self.alerts_line.due(), self.file_dialogs_line.due()]
            .into_iter()
            .flatten()
            .min()
    }
}

impl SystemUi {
    /// Whether a box of the module is on the screen. One the interface draws itself (`Absent`) covers
    /// nothing of the system. Takes no lock.
    fn box_shown(&self) -> bool {
        self.alerts.shown() || self.file_dialogs.shown()
    }

    /// The program shows a box of its own, of the kind `held`, or is about to; or none: the next boxes
    /// of the module wait meanwhile, and the surfaces close under it, as under one of theirs.
    fn hold_boxes(&self, held: Option<SystemBoxKind>) {
        let holds = held.is_some();
        if self.shared.boxes_held.load(Ordering::Acquire) == holds {
            return;
        }
        self.shared.boxes_held.store(holds, Ordering::Release);
        if let Some(kind) = held {
            self.box_opened(kind);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use t3dd_base::test_support::{allocations_of, handle_at};
    use t3dd_platform::HeaderWindow;

    use super::*;
    use crate::alert::tests::delete;
    use crate::asked::{AnswerOrigin, Asked};
    use crate::shell::alert::tests::StillWindow;
    use crate::shell::sheet::{Chosen, Opening};

    /// The system of the tests: the boxes it shows, whoever asked them.
    #[derive(Clone, Default)]
    struct Screen(Rc<RefCell<Vec<&'static str>>>);

    /// What asks the boxes of one side.
    struct Side(&'static str, Screen);

    impl<R: Asked> SheetsBridge<R> for Side {
        fn open(&mut self, _: u64, _: &dyn HeaderWindow, _: &R, _: Chosen<R>) -> Opening {
            self.1.0.borrow_mut().push(self.0);
            Opening::Open
        }
        fn close(&mut self, _: u64) {
            self.1.0.borrow_mut().retain(|side| *side != self.0);
        }
        fn mouse_held(&self) -> bool {
            false
        }
    }

    impl HeaderWindows for Screen {
        fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
            Some(&StillWindow)
        }
        fn asked(&self, _: WindowId) -> bool {
            false
        }
    }

    /// The boxes of a program and the module it serves, over one screen.
    struct Tried {
        screen: Screen,
        program: ProgramBoxes,
        module: SystemUi,
        module_line: SheetsLine<AlertRequest>,
        now: u64,
    }

    impl Tried {
        fn new() -> Self {
            let screen = Screen::default();
            let side = |name| Side(name, screen.clone());
            let (client, _none) = crate::popup::tests::windows(0);
            let shared = Arc::new(Shared::new(1, Values::default()));
            let popups = Arc::new(crate::popup::PopupShared::new(Box::new(|_| {})));
            let module = crate::popup::tests::served(&client, &shared, &popups);
            Self {
                program: ProgramBoxes::over(Box::new(side("program")), Box::new(side("program"))),
                module_line: SheetsLine::new(
                    Arc::clone(&module.alerts),
                    Arc::clone(&module.shared),
                    Box::new(side("module")),
                ),
                module,
                screen,
                now: 0,
            }
        }

        /// A turn of the loop of the program, past every delay: the module, then the program.
        fn turn(&mut self) -> Vec<&'static str> {
            self.now += t3dd_base::NanoDuration::from_millis(1_000).0;
            let now = Nanos(self.now);
            let mut windows = self.screen.clone();
            self.module_line.serve(&mut windows, now);
            self.program.serve(&mut windows, Some(&self.module), now);
            self.screen.0.borrow().clone()
        }

        fn module_asks(&self) -> u64 {
            let rooms = &self.module.shared.values.load().os_dialog;
            let asked =
                self.module
                    .alerts
                    .ask(Some(window(0)), delete(false), AlertState::Asked, rooms);
            asked.unwrap_or_else(|error| panic!("{error}"))
        }

        fn program_asks(&self) -> u64 {
            let asked = self.program.open_alert(window(1), delete(false));
            asked.unwrap_or_else(|error| panic!("{error}"))
        }
    }

    fn window(slot: u32) -> WindowId {
        WindowId::from_raw(handle_at(slot))
    }

    /// One box at a time, whoever asked it and over whatever window. Fault seen failing: the module not
    /// held, or the program not waiting: two boxes on the screen.
    #[test]
    fn the_program_and_the_module_show_one_box_at_a_time() {
        let mut tried = Tried::new();
        let first = tried.program_asks();
        assert_eq!(tried.turn(), ["program"]);
        let second = tried.module_asks();
        assert_eq!(tried.turn(), ["program"], "the module waits");
        assert!(tried.module_line.due().is_some(), "and looks again");
        tried.program.close_alert(first);
        assert_eq!(tried.turn(), [""; 0], "the box goes");
        assert_eq!(tried.turn(), ["module"]);
        let third = tried.program_asks();
        assert_eq!(tried.turn(), ["module"], "the program waits");
        assert!(tried.program.due().is_some(), "and looks again");
        tried.module.alerts.close(second);
        assert_eq!(tried.turn(), ["program"]);
        assert_eq!(tried.program.alert(third), Some(AlertState::Open));
    }

    /// Both asked before a turn: the one of the program shows, and none waits for ever. Fault seen
    /// failing: each held by the other.
    #[test]
    fn two_boxes_asked_at_once_never_hold_each_other() {
        let mut tried = Tried::new();
        // Held as the program asked first, then released.
        let ours = tried.program_asks();
        tried.program.serve(
            &mut tried.screen.clone(),
            Some(&tried.module),
            Nanos::default(),
        );
        tried.program.close_alert(ours);
        let (_theirs, ours) = (tried.module_asks(), tried.program_asks());
        tried.turn();
        assert_eq!(tried.turn(), ["program"]);
        tried.program.close_alert(ours);
        tried.turn();
        assert_eq!(tried.turn(), ["module"]);
    }

    /// A game that asks a box after each one answered never keeps the question of the program off the
    /// screen: it comes after the box shown. Fault seen failing: every box of the module goes first.
    #[test]
    fn a_module_that_asks_without_end_never_keeps_the_program_waiting() {
        let mut tried = Tried::new();
        let mut shown = tried.module_asks();
        let mut next = tried.module_asks();
        assert_eq!(tried.turn(), ["module"]);
        let ours = tried.program_asks();
        assert_eq!(tried.turn(), ["module"], "the one on the screen stays");
        let mut answered = 0;
        while tried.program.alert(ours) != Some(AlertState::Open) {
            assert!(answered < 3, "the program waits for ever");
            tried.module.alerts.close(shown);
            (shown, next) = (next, tried.module_asks());
            tried.turn();
            answered += 1;
        }
        assert_eq!(answered, 1);
        assert_eq!(tried.turn(), ["program"], "alone");
        tried.program.close_alert(ours);
        tried.turn();
        assert_eq!(tried.turn(), ["module"], "the next one comes after it");
    }

    /// One the interface draws holds nobody, and no module holds nobody.
    #[test]
    fn a_box_the_interface_draws_does_not_hold_the_program() {
        let mut tried = Tried::new();
        let drawn = tried.module_asks();
        tried.module.alerts.say(drawn, AlertState::Absent);
        tried.program_asks();
        assert_eq!(tried.turn(), ["program"]);
    }

    /// A window that closes takes its box with it, which loses nothing.
    #[test]
    fn a_window_that_closes_answers_its_box() {
        let mut tried = Tried::new();
        let asked = tried.program_asks();
        tried.turn();
        tried.program.closing(window(1));
        let answer = tried.program.alert(asked).and_then(AlertState::answer);
        let safe = delete(false).safe_button();
        assert_eq!(
            answer.map(|answer| (answer.button, answer.origin)),
            Some((safe, AnswerOrigin::System))
        );
        assert!(tried.turn().is_empty());
        assert!(!tried.program.waits());
    }

    /// At rest a turn allocates nothing.
    #[test]
    fn a_turn_without_a_box_allocates_nothing() {
        let mut tried = Tried::new();
        tried.turn();
        let mut windows = tried.screen.clone();
        let counted = allocations_of!(|| {
            for _ in 0..100 {
                tried
                    .program
                    .serve(&mut windows, Some(&tried.module), Nanos(5));
            }
        });
        assert_eq!(counted, 0);
        assert_eq!(tried.program.due(), None);
    }
}

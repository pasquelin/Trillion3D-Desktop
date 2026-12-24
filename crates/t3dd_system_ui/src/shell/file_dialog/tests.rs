//! The boxes of files followed over a double of the system: what differs from an alert.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use t3dd_base::Nanos;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::allocations_of;
use t3dd_platform::{DisplayKey, HeaderWindow, HeaderWindows, WindowId};

use crate::alert::tests::rooms;
use crate::asked::AnswerOrigin;
use crate::file_dialog::{FileDialogAnswer, FileDialogRequest, FileDialogShared, FileDialogState};
use crate::settings::Values;
use crate::shell::SystemPart;
use crate::shell::sheet::{Chosen, Opening, SheetsBridge, SheetsLine};
use crate::state::Shared;

/// The system of the tests: the box it shows, and whether it shows one.
#[derive(Clone, Default)]
struct Double {
    shown: Rc<RefCell<Option<Chosen<FileDialogRequest>>>>,
    absent: bool,
}

impl SheetsBridge<FileDialogRequest> for Double {
    fn open(
        &mut self,
        _: u64,
        _: &dyn HeaderWindow,
        _: &FileDialogRequest,
        chosen: Chosen<FileDialogRequest>,
    ) -> Opening {
        if self.absent {
            return Opening::Absent;
        }
        *self.shown.borrow_mut() = Some(chosen);
        Opening::Open
    }
    fn close(&mut self, _: u64) {
        *self.shown.borrow_mut() = None;
    }
    /// A box of files loses nothing: it opens though a button is held.
    fn mouse_held(&self) -> bool {
        true
    }
}

impl HeaderWindow for Double {
    fn handle(&self) -> Option<raw_window_handle::WindowHandle<'_>> {
        None
    }
    fn scale(&self) -> f64 {
        2.0
    }
    fn full_screen(&self) -> bool {
        false
    }
    fn maximized(&self) -> bool {
        false
    }
    fn display(&self) -> Option<DisplayKey> {
        None
    }
}

impl HeaderWindows for Double {
    fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
        Some(self)
    }
}

/// The answers told: the request, and the answer.
type Heard = Arc<Mutex<Vec<(u64, FileDialogAnswer)>>>;

/// A box of files asked over a window, the main thread come once: the line, what the threads share,
/// the system and the answers told.
fn asked(system: &Double) -> (SheetsLine<FileDialogRequest>, Arc<FileDialogShared>, Heard) {
    let heard = Heard::default();
    let tell = Arc::clone(&heard);
    let shared = Arc::new(FileDialogShared::new(Box::new(move |request, answer| {
        tell.locked().push((request, answer));
    })));
    let window = WindowId::from_raw(t3dd_base::test_support::handle_at(0));
    let dialog = FileDialogRequest::default();
    let request = shared.ask(Some(window), dialog, FileDialogState::Asked, &rooms());
    assert_eq!(request.map_err(|error| error.code), Ok(1));
    let mut line = SheetsLine::new(
        Arc::clone(&shared),
        Arc::new(Shared::new(1, Values::default())),
        Box::new(system.clone()),
    );
    line.serve(&mut system.clone(), Nanos(5));
    (line, shared, heard)
}

/// The turns of the main thread go on while a box is open: each returns at once, allocates nothing and
/// asks no other turn. Then the choice of the person is told once.
#[test]
fn file_dialog_never_blocks_the_main_loop() {
    let system = Double::default();
    let (mut line, shared, heard) = asked(&system);
    let state = || shared.view(1).map(|kept| kept.state);
    assert_eq!(state(), Some(FileDialogState::Open));
    let mut windows = system.clone();
    let mut turns = 0;
    let counted = allocations_of!(|| {
        for _ in 0..100 {
            line.serve(&mut windows, Nanos(5));
            turns += 1;
        }
    });
    assert_eq!((turns, counted), (100, 0));
    assert_eq!(line.due(), None, "no turn asked");
    assert_eq!(state(), Some(FileDialogState::Open));

    let paths = vec![
        PathBuf::from("/a/level.t3dd"),
        PathBuf::from("/a/other.t3dd"),
    ];
    let choose = system.shown.borrow();
    let choose = choose.as_ref().unwrap_or_else(|| panic!("a box"));
    choose(Some(paths.clone()), AnswerOrigin::Person);
    choose(None, AnswerOrigin::System);
    let answer = FileDialogAnswer {
        paths,
        origin: AnswerOrigin::Person,
    };
    assert_eq!(*heard.locked(), [(1, answer)], "one answer, the first");
}

/// The interface draws no box in the place of the system: one that cannot show ends, never waits.
#[test]
fn a_box_of_files_the_system_cannot_show_is_cancelled() {
    let system = Double {
        absent: true,
        ..Double::default()
    };
    let (line, _shared, heard) = asked(&system);
    let cancelled = FileDialogAnswer {
        paths: Vec::new(),
        origin: AnswerOrigin::System,
    };
    assert_eq!(*heard.locked(), [(1, cancelled)]);
    assert_eq!(line.due(), None);
}

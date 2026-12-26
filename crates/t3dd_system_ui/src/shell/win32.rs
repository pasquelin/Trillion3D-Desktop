//! The boxes of the system over Windows, alerts and boxes of files, each held by a thread of its own: the
//! system does not give the thread back before the answer, and the thread of the windows never waits.
//! Each kind says what its thread shows; the boundary crate (`t3dd_win32_bridge`) shows it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_module::ModuleOpener;
use t3dd_platform::HeaderWindow;
use t3dd_tasks::{DedicatedClass, DedicatedContext, DedicatedSpec};
use t3dd_win32_bridge::{BoxOwner, BoxThread};

use super::door::ModalDoor;
use super::sheet::{Chosen, Opening, SheetsBridge};
use crate::asked::{AnswerOrigin, Asked};
use crate::settings::OsDialogSettings;
use crate::state::Shared;

/// Fixed (format): the name of the thread that holds a box, in the list of the threads.
const THREAD_NAME: &str = "t3dd-os-dialog";

/// What the thread of a box does: it shows the box over the window until it is closed, and gives the
/// choice, none without one, and who ended it.
pub(crate) type Shows<R> =
    Box<dyn FnOnce(BoxOwner) -> (Option<<R as Asked>::Choice>, AnswerOrigin) + Send>;

/// A request Windows has a box for.
pub(crate) trait Win32Box: Asked {
    /// What the thread of the box does, `caption` the name of the program; none for a box Windows does
    /// not show.
    fn shows(&self, limits: &OsDialogSettings, caption: &Arc<str>) -> Option<Shows<Self>>
    where
        Self: Sized;
}

/// What the boxes of every kind share: the start of their threads, and the windows they are over.
pub(crate) struct BoxThreads {
    shared: Arc<Shared>,
    opener: ModuleOpener,
    class: DedicatedClass,
    /// What the title bar of an alert says.
    caption: Arc<str>,
    /// The windows a box is over, and whether it is gone and gave its window back.
    over: RefCell<Vec<(BoxOwner, Arc<AtomicBool>)>>,
}

impl BoxThreads {
    pub(crate) fn new(
        shared: Arc<Shared>,
        opener: ModuleOpener,
        class: DedicatedClass,
        caption: &str,
    ) -> Rc<Self> {
        Rc::new(Self {
            shared,
            opener,
            class,
            caption: caption.into(),
            over: RefCell::default(),
        })
    }

    /// Whether a box is over `owner`, or has not given it back yet.
    fn taken(&self, owner: BoxOwner) -> bool {
        let mut over = self.over.borrow_mut();
        over.retain(|(_, gone)| !gone.load(Ordering::Acquire));
        over.iter().any(|(of, _)| *of == owner)
    }
}

/// A box whose thread runs.
struct Held {
    request: u64,
    door: Arc<ModalDoor>,
    /// Its box is gone, and gave its window back.
    gone: Arc<AtomicBool>,
}

/// The boxes of one kind.
pub(crate) struct Win32Sheets {
    threads: Rc<BoxThreads>,
    held: Vec<Held>,
}

impl Win32Sheets {
    pub(crate) fn new(threads: &Rc<BoxThreads>) -> Self {
        Self {
            threads: Rc::clone(threads),
            held: Vec::new(),
        }
    }
}

impl<R: Win32Box> SheetsBridge<R> for Win32Sheets {
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        asked: &R,
        chosen: Chosen<R>,
    ) -> Opening {
        let threads = &self.threads;
        let limits = &threads.shared.values.load().os_dialog;
        let Some(shows) = asked.shows(limits, &threads.caption) else {
            return Opening::Absent;
        };
        let Some(owner) = window.handle().and_then(|handle| BoxOwner::of(&handle)) else {
            return Opening::Absent;
        };
        // A box that closes gives its window back, which would take it from the next one, of any kind.
        if threads.taken(owner) {
            return Opening::Busy;
        }
        self.held.retain(|held| !held.gone.load(Ordering::Acquire));
        let (door, gone) = (
            Arc::new(ModalDoor::default()),
            Arc::new(AtomicBool::new(false)),
        );
        let held = Held {
            request,
            door: Arc::clone(&door),
            gone: Arc::clone(&gone),
        };
        let body = move |_: &DedicatedContext| {
            let here = BoxThread::here(owner);
            // A message refused leaves the box to the person: nothing else closes it from here.
            let closes = Box::new(move || {
                let _taken = here.close_box();
            });
            let mut end = (None, AnswerOrigin::System);
            if door.opens(request, closes) {
                end = shows(owner);
                door.shut();
            }
            gone.store(true, Ordering::Release);
            // Closed by a command, it is answered already: this answer is then left out.
            let (choice, origin) = end;
            chosen(choice, origin);
        };
        let spec = DedicatedSpec {
            class: Some(threads.class.class()),
            stack_bytes: usize::try_from(limits.stack_bytes).ok(),
            ..DedicatedSpec::sleeping_service(THREAD_NAME)
        };
        match threads.opener.spawn_dedicated(spec, Box::new(body)) {
            Ok(_thread) => {
                let mut over = threads.over.borrow_mut();
                over.push((owner, Arc::clone(&held.gone)));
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

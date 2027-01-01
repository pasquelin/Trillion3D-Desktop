//! What is asked of a person through the system, an alert, a box of files or a notification: the requests
//! kept, which the threads share. The main thread shows them (`shell::sheet`, `shell::notification`).
//!
//! Nothing waits for an answer but the `wait` commands, on a thread of work: [`WaitJob`], which the
//! menus of the right click share. The mutex is taken when a
//! box is asked, answered or read alone, never at an image; at rest the main thread reads one flag.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use t3dd_base::EngineError;
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_command::JobCtx;
use t3dd_platform::WindowId;

use crate::codes;
use crate::settings::{OsDialogSettings, Values};
use crate::state::{Shared, SystemUi};

/// Fixed (format): the word of an answer the system gave, in an event; before it, 0 for a person and 1
/// for a command.
const SYSTEM_WORD: u64 = 2;

/// Fixed (format): the state a `wait` command gives of a box not answered yet.
pub(crate) const PENDING: &str = "pending";

/// Whether a person would see nothing of `words`: spaces, control characters, and those that only tell
/// how their neighbours are drawn.
pub(crate) fn says_nothing(words: &str) -> bool {
    words.chars().all(|one| {
        one.is_whitespace()
            || one.is_control()
            || matches!(
                one,
                '\u{AD}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{206F}'
                    | '\u{FE00}'..='\u{FE0F}'
                    | '\u{FEFF}'
                    | '\u{E0000}'..='\u{E0FFF}'
            )
    })
}

/// Who answered a box of the system.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AnswerOrigin {
    /// A person, in the box.
    Person,
    /// The program or a command, which closed it.
    Command,
    /// Nobody: its window closed, the module stopped, or the system took the box away.
    System,
}

impl AnswerOrigin {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Command => "command",
            Self::System => "system",
        }
    }

    /// Its word in an event.
    pub const fn word(self) -> u64 {
        match self {
            Self::Person => 0,
            Self::Command => 1,
            Self::System => SYSTEM_WORD,
        }
    }
}

/// A box a person answers: an alert, a box of files.
pub(crate) trait Asked: Send + Sync + 'static {
    /// What a person chooses in it.
    type Choice: 'static;
    /// Its answer, with who gave it.
    type Answer: Clone;
    /// Where it stands.
    type State: Clone + PartialEq + Send;

    /// The answer `choice` makes; with none, the one that chooses nothing and loses nothing.
    fn answer(&self, choice: Option<Self::Choice>, origin: AnswerOrigin) -> Self::Answer;

    /// Where it stands once answered.
    fn answered(answer: Self::Answer) -> Self::State;

    /// Whether `state` still waits for an answer.
    fn waits(state: &Self::State) -> bool;

    /// Whether `state` is that of a box the system shows, or shows at its turn.
    fn holds(state: &Self::State) -> bool {
        Self::waits(state)
    }
}

/// A request kept.
pub(crate) struct Kept<R: Asked> {
    /// The number of the request.
    pub(crate) request: u64,
    /// Where it stands.
    pub(crate) state: R::State,
    /// The window it is attached to; none when no window was open and the system shows no box.
    pub(crate) parent: Option<WindowId>,
    /// What was asked.
    pub(crate) asked: Arc<R>,
    /// The name in a command of what it was asked of last; none before, and where the system has one way
    /// alone.
    pub(crate) way: Option<&'static str>,
}

impl<R: Asked> Clone for Kept<R> {
    fn clone(&self) -> Self {
        Self {
            request: self.request,
            state: self.state.clone(),
            parent: self.parent,
            asked: Arc::clone(&self.asked),
            way: self.way,
        }
    }
}

/// What tells the other threads an answer: the request, then the answer.
pub(crate) type Tell<R> = Box<dyn Fn(u64, <R as Asked>::Answer) + Send + Sync>;

/// The requests: the last number given, and those kept: the answers in the order they came, and what
/// waits in the order it was asked.
struct Requests<R: Asked> {
    last: u64,
    kept: VecDeque<Kept<R>>,
}

impl<R: Asked> Requests<R> {
    fn of(&mut self, request: u64) -> Option<&mut Kept<R>> {
        self.kept.iter_mut().find(|kept| kept.request == request)
    }

    fn pending(&self) -> impl Iterator<Item = &Kept<R>> {
        self.kept.iter().filter(|kept| R::waits(&kept.state))
    }

    /// Answers `request` by `choice` when it still waits, and puts it after the answers before it.
    fn answer(
        &mut self,
        request: u64,
        choice: Option<R::Choice>,
        origin: AnswerOrigin,
    ) -> Option<R::Answer> {
        let waits = |kept: &Kept<R>| kept.request == request && R::waits(&kept.state);
        let mut kept = self.kept.remove(self.kept.iter().position(waits)?)?;
        let answer = kept.asked.answer(choice, origin);
        kept.state = R::answered(answer.clone());
        self.kept.push_back(kept);
        Some(answer)
    }

    /// How many wait for an answer; one more is refused when `queue` of them do.
    fn room(&self, queue: u32) -> Result<usize, EngineError> {
        let pending = self.pending().count();
        if t3dd_base::saturated_u32(pending) >= queue {
            return Err(busy());
        }
        Ok(pending)
    }
}

/// What the threads share of the boxes of one kind.
pub(crate) struct AskedShared<R: Asked> {
    requests: Mutex<Requests<R>>,
    /// Told at each answer.
    answered: Condvar,
    /// Something changed since the main thread last looked.
    changed: AtomicBool,
    /// Whether the system shows one of them, or shows it at its turn ([`Asked::holds`]): written with
    /// them, read without their lock.
    holds: AtomicBool,
    /// Whether one of them is on the screen: written by the main thread alone ([`Self::note_shown`]).
    shown: AtomicBool,
    ended: AtomicBool,
    tell: Tell<R>,
}

impl<R: Asked> core::fmt::Debug for AskedShared<R> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AskedShared").finish_non_exhaustive()
    }
}

impl<R: Asked> AskedShared<R> {
    pub(crate) fn new(tell: Tell<R>) -> Self {
        Self {
            requests: Mutex::new(Requests {
                last: 0,
                kept: VecDeque::new(),
            }),
            answered: Condvar::new(),
            changed: AtomicBool::new(false),
            holds: AtomicBool::new(false),
            shown: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            tell,
        }
    }

    /// Asks `asked` over `parent`, in `state`: the number of the request. At most `queue` of `rooms` wait
    /// for an answer; the oldest answers past `answers_kept` are forgotten.
    pub(crate) fn ask(
        &self,
        parent: Option<WindowId>,
        asked: R,
        state: R::State,
        rooms: &OsDialogSettings,
    ) -> Result<u64, EngineError> {
        let mut requests = self.requests.locked();
        let pending = requests.room(rooms.queue)?;
        let mut answers = requests.kept.len() - pending;
        while t3dd_base::saturated_u32(answers) >= rooms.answers_kept.max(1) {
            let oldest = requests.kept.iter().position(|kept| !R::waits(&kept.state));
            if let Some(oldest) = oldest {
                requests.kept.remove(oldest);
            }
            answers -= 1;
        }
        requests.last += 1;
        let request = requests.last;
        requests.kept.push_back(Kept {
            request,
            state,
            parent,
            asked: Arc::new(asked),
            way: None,
        });
        self.note_holds(&requests);
        drop(requests);
        self.note_changed();
        // The module stopped meanwhile: nothing would answer it any more.
        if self.ended.load(Ordering::Acquire) {
            self.answer(request, None, AnswerOrigin::System);
        }
        Ok(request)
    }

    /// Refuses one more when `queue` of them wait for an answer.
    pub(crate) fn has_room(&self, queue: u32) -> Result<(), EngineError> {
        self.requests.locked().room(queue)?;
        Ok(())
    }

    /// How many wait for an answer.
    pub(crate) fn waiting(&self) -> u32 {
        t3dd_base::saturated_u32(self.requests.locked().pending().count())
    }

    /// Where `request` stands; none when it is not kept.
    pub(crate) fn view(&self, request: u64) -> Option<Kept<R>> {
        self.requests.locked().of(request).cloned()
    }

    /// The box `request` is answered by `choice`, or by what loses nothing with none; written,
    /// then told. One answer alone is taken, the first.
    pub(crate) fn answer(
        &self,
        request: u64,
        choice: Option<R::Choice>,
        origin: AnswerOrigin,
    ) -> bool {
        let answer = {
            let mut requests = self.requests.locked();
            let answer = requests.answer(request, choice, origin);
            self.note_holds(&requests);
            answer
        };
        let Some(answer) = answer else {
            return false;
        };
        self.answered.notify_all();
        self.note_changed();
        (self.tell)(request, answer);
        true
    }

    /// Writes whether the system shows one of `requests`, or shows it at its turn; under their lock.
    fn note_holds(&self, requests: &Requests<R>) {
        let holds = requests.pending().any(|kept| R::holds(&kept.state));
        self.holds.store(holds, Ordering::Release);
    }

    /// The window of the last box asked that waits for an answer.
    fn last_parent(&self) -> Option<WindowId> {
        let requests = self.requests.locked();
        requests.pending().filter_map(|kept| kept.parent).last()
    }

    /// Whether a box that waits for an answer is attached to `window`, in a state `counts` counts.
    pub(crate) fn over(&self, window: WindowId, counts: impl Fn(&R::State) -> bool) -> bool {
        let requests = self.requests.locked();
        requests
            .pending()
            .any(|kept| kept.parent == Some(window) && counts(&kept.state))
    }

    /// Closes the box `request` for a command, by what loses nothing; nothing when it is answered
    /// already. Whether it is kept.
    pub(crate) fn close(&self, request: u64) -> bool {
        let kept = self.requests.locked().of(request).is_some();
        if kept {
            self.answer(request, None, AnswerOrigin::Command);
        }
        kept
    }

    /// The requests that wait for an answer, the oldest first.
    pub(crate) fn pending(&self) -> Vec<Kept<R>> {
        self.requests.locked().pending().cloned().collect()
    }

    /// The requests kept once answered, in the order of their answers.
    pub(crate) fn answers(&self) -> Vec<Kept<R>> {
        let requests = self.requests.locked();
        let answered = requests.kept.iter().filter(|kept| !R::waits(&kept.state));
        answered.cloned().collect()
    }

    /// Asks the main thread to look again.
    pub(crate) fn note_changed(&self) {
        self.changed.store(true, Ordering::Release);
    }

    /// The module stops: every box is answered by what loses nothing.
    pub(crate) fn end(&self) {
        self.ended.store(true, Ordering::Release);
        for view in self.pending() {
            self.answer(view.request, None, AnswerOrigin::System);
        }
    }
}

#[cfg(test)]
impl<R: Asked> AskedShared<R> {
    /// The first half of [`Self::end`]: the module stops, no box is answered yet.
    pub(crate) fn begin_end(&self) {
        self.ended.store(true, Ordering::Release);
    }
}

/// What the main thread reads and writes.
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
impl<R: Asked> AskedShared<R> {
    /// Whether the module stopped.
    pub(crate) fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// Whether the system shows one of them, or shows it at its turn. Takes no lock.
    pub(crate) fn holds(&self) -> bool {
        self.holds.load(Ordering::Acquire)
    }

    /// Writes whether one of them is on the screen.
    pub(crate) fn note_shown(&self, shown: bool) {
        self.shown.store(shown, Ordering::Release);
    }

    /// Whether one of them is on the screen. Takes no lock.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn shown(&self) -> bool {
        self.shown.load(Ordering::Acquire)
    }

    /// Whether something changed since the last call. Allocates nothing.
    pub(crate) fn take_changed(&self) -> bool {
        self.changed.load(Ordering::Acquire) && self.changed.swap(false, Ordering::AcqRel)
    }

    /// Writes that `request` is `state` now, unless it was answered meanwhile: whether it was not.
    pub(crate) fn say(&self, request: u64, state: R::State) -> bool {
        let mut requests = self.requests.locked();
        let kept = requests.of(request).filter(|kept| R::waits(&kept.state));
        let said = kept.map(|kept| kept.state = state).is_some();
        self.note_holds(&requests);
        said
    }

    /// Writes that `request` is `state` now, only while it is still `from`: a thread may have said more.
    pub(crate) fn passes(&self, request: u64, from: &R::State, state: R::State)
    where
        R::State: PartialEq,
    {
        let mut requests = self.requests.locked();
        if let Some(kept) = requests.of(request).filter(|kept| kept.state == *from) {
            kept.state = state;
        }
        self.note_holds(&requests);
    }

    /// Whether `request` still waits for an answer.
    pub(crate) fn waits(&self, request: u64) -> bool {
        let mut requests = self.requests.locked();
        requests
            .of(request)
            .is_some_and(|kept| R::waits(&kept.state))
    }
}

/// What the thread of a box writes, where the system has several ways to show one.
#[cfg(target_os = "linux")]
impl<R: Asked> AskedShared<R> {
    /// Writes that `request` is asked of `way` now.
    pub(crate) fn say_way(&self, request: u64, way: &'static str) {
        if let Some(kept) = self.requests.locked().of(request) {
            kept.way = Some(way);
        }
    }
}

/// Where a step of a `wait` command leaves its job.
pub(crate) enum WaitStep<S> {
    /// Not answered yet, and time is left: the job is taken again.
    Again,
    /// The wait is over: the box is answered, or the delay passed.
    Over(S),
    /// The request is not kept.
    Unknown,
}

/// Requests whose end a `wait` command awaits: the boxes of one kind, the menus of the right click.
pub(crate) trait Awaited: 'static {
    /// What a wait reads of a request: where it stands, and what is kept with it.
    type State;

    /// Where `request` stands once it is answered, or after `timeout`; none when it is not kept.
    fn waited(&self, request: u64, timeout: Duration) -> Option<Self::State>;

    /// Whether `state` still waits for an answer.
    fn waits(state: &Self::State) -> bool;

    /// The longest wait of a command, in milliseconds.
    fn wait_max_ms(values: &Values) -> u32;
}

impl<R: Asked> Awaited for AskedShared<R> {
    type State = Kept<R>;

    fn waited(&self, request: u64, timeout: Duration) -> Option<Kept<R>> {
        let requests = self.requests.locked();
        let (mut requests, _) =
            self.answered
                .wait_timeout_while_locked(requests, timeout, |requests| {
                    requests
                        .of(request)
                        .is_some_and(|kept| R::waits(&kept.state))
                });
        requests.of(request).cloned()
    }

    fn waits(kept: &Kept<R>) -> bool {
        R::waits(&kept.state)
    }

    fn wait_max_ms(values: &Values) -> u32 {
        values.os_dialog.wait_max_ms
    }
}

/// What the preparation of a `wait` command hands its job: the requests of one kind, the longest wait,
/// and the longest step of it.
///
/// A wait is cut in steps: between two, the thread serves the other jobs, and a job cancelled ends. The
/// engine that stops never waits for a person.
pub(crate) struct WaitJob<W: Awaited> {
    asked: Arc<W>,
    wait_max: Duration,
    step_max: Duration,
    /// When the wait ends, known at its first step.
    until: Option<Instant>,
}

impl<W: Awaited> WaitJob<W> {
    pub(crate) fn new(asked: &Arc<W>, shared: &Shared) -> Self {
        let values = shared.values.load();
        Self {
            asked: Arc::clone(asked),
            wait_max: Duration::from_millis(u64::from(W::wait_max_ms(&values))),
            step_max: Duration::from_millis(values.os_dialog.look_every_ms),
            until: None,
        }
    }

    /// One step of the job `ctx`, which waits for the answer of `request` for `timeout_ms`, the longest
    /// wait at most.
    pub(crate) fn step(ctx: &mut JobCtx<'_>, request: u64, timeout_ms: u32) -> WaitStep<W::State> {
        let handed = ctx.handed();
        let job = handed.and_then(|handed| handed.downcast_mut::<Self>());
        job.map_or(WaitStep::Unknown, |job| job.waited(request, timeout_ms))
    }

    /// One step of the wait.
    pub(crate) fn waited(&mut self, request: u64, timeout_ms: u32) -> WaitStep<W::State> {
        let now = Instant::now();
        let timeout = Duration::from_millis(u64::from(timeout_ms)).min(self.wait_max);
        let until = *self.until.get_or_insert(now + timeout);
        let left = until.saturating_duration_since(now);
        match self.asked.waited(request, left.min(self.step_max)) {
            None => WaitStep::Unknown,
            Some(state) if W::waits(&state) && left > self.step_max => WaitStep::Again,
            Some(state) => WaitStep::Over(state),
        }
    }
}

/// The refusal of one box too many.
fn busy() -> EngineError {
    EngineError::new(
        codes::BUSY,
        t3dd_base::message!("too many boxes of the system wait for an answer";
            hint = "answer or close one, or raise system_ui.os_dialog.queue"),
    )
}

impl SystemUi {
    /// The window a box is attached to: `asked` when it is known, else the window in use, else that of
    /// the last alert that waits, else of the last box of files, which took the keyboard from it, else
    /// the first one a person sees, else the first one open. None when none is open. Never a surface
    /// raised over a window, which closes as the box comes: the window under it.
    ///
    /// # Errors
    ///
    /// The refusals of `WindowClient::window`.
    pub(crate) fn parent_of(
        &self,
        asked: Option<WindowId>,
    ) -> Result<Option<WindowId>, EngineError> {
        if let Some(parent) = asked {
            self.known(parent)?;
            return Ok(Some(self.popups.state().root(parent)));
        }
        let popups = self.popups.state();
        let mut windows = Vec::new();
        let _being_written = self.windows.windows(&mut windows);
        let open = || {
            let ours = windows.iter().filter(|window| window.created);
            ours.filter(|window| !popups.pooled(window.id))
        };
        Ok(open()
            .find(|window| window.focused)
            .or_else(|| {
                let of = |last: Option<WindowId>| open().find(|window| Some(window.id) == last);
                of(self.alerts.last_parent()).or_else(|| of(self.file_dialogs.last_parent()))
            })
            .or_else(|| open().find(|window| window.visible && !window.minimized))
            .or_else(|| open().next())
            .map(|window| popups.root(window.id)))
    }
}

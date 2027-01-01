//! What the window does of a close that the scene may hold back: the savings the close waits for,
//! the questions asked first, and what each answer does. The decisions alone, with no window and no
//! disk: the window tells what it knows ([`Now`]) and does what comes back ([`CloseNext`]). The order
//! of a turn of the loop is here too ([`questions`], [`boundary`]), played by the window and by the
//! tests alike, so that every order of the events is tried as the loop plays it.

use std::time::{Duration, Instant};

use t3dd_command::InvocationId;

use crate::asks::Keep;
use crate::history::Point;
use crate::settings::SceneFileSettings;

/// What closes a scene with changes not saved, held while the person is asked (and, once she
/// asked to save, until the saving is written): the editor quits, a tab closes, another scene
/// opens.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Leaving {
    Quit,
    CloseScene,
    Open(String),
    /// The project of this folder opens in place of the one shown.
    Project(String),
    /// The project of this folder opens in a tab, the one shown staying in its own: nothing is lost.
    Tab(String),
    /// The project shown closes, no other in its place.
    CloseProject,
    /// The editor quits without waiting for the saving under way.
    QuitUnwaited,
}

impl Leaving {
    /// Whether the editor quits by it.
    pub(crate) fn quits(&self) -> bool {
        matches!(self, Self::Quit | Self::QuitUnwaited)
    }

    /// The folder of the project it opens, if it opens one.
    pub(crate) fn opens(&self) -> Option<&str> {
        match self {
            Self::Project(folder) | Self::Tab(folder) => Some(folder),
            _ => None,
        }
    }

    /// What closes once the saving `held` waited for is written, this asked since: the last asked,
    /// but an editor that quits quits still, it closes the scene too.
    pub(crate) fn over(self, held: Option<Self>) -> Self {
        held.filter(Self::quits).unwrap_or(self)
    }
}

/// The call that asked the window to close: its invocation; the state of the scene whose changes
/// not saved it forgets, if it does (never those made after it); whether it waits for no saving.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CloseCall {
    pub(crate) by: InvocationId,
    pub(crate) forgets: Option<Point>,
    pub(crate) unwaited: bool,
}

/// What the window asked to close does ([`close_step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseStep {
    /// It stays open for now: not asked to close, or a saving is not answered yet.
    Stay,
    /// It asks first what becomes of the changes not saved.
    Ask,
    /// It closes.
    Exit,
}

/// What the window asked to close by `call` does now, a saving being written or not (`writing`),
/// the scene at the point `unsaved` when it has changes not saved. It waits for the savings not
/// answered, one of which may keep it open, unless its call waits for none. Changes made since the
/// call are never forgotten without a word: the call ends and the person is asked.
pub(crate) fn close_step(
    call: &mut Option<CloseCall>,
    writing: bool,
    unsaved: Option<Point>,
) -> CloseStep {
    let Some(asked) = *call else {
        return CloseStep::Stay;
    };
    if writing && !asked.unwaited {
        return CloseStep::Stay;
    }
    if unsaved.is_some() && unsaved != asked.forgets {
        *call = None;
        return CloseStep::Ask;
    }
    CloseStep::Exit
}

/// The close `call` (none: the window waits for a saving to ask it) once the disk did not answer in
/// time, the scene at `point`, the last saving asked holding `asked_at`: waited for no more, and
/// the changes of that saving left to the disk; any made since is asked about ([`close_step`]).
pub(crate) fn late(call: Option<CloseCall>, point: Point, asked_at: Option<Point>) -> CloseCall {
    let forgotten = call.and_then(|call| call.forgets);
    CloseCall {
        by: call.map_or(InvocationId::NONE, |call| call.by),
        forgets: forgotten.filter(|held| *held == point).or(asked_at),
        unwaited: true,
    }
}

/// What closing the scene does first: close it at once (nothing to lose), ask the person, or save
/// it then close it (`editor.scene_file.ask_on_close` off, as macOS does with « Ask to keep changes
/// when closing documents » off).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closing {
    Close,
    Ask,
    SaveThenClose,
}

/// What closing a scene does first, `unsaved` whether it has changes not saved, `ask`
/// `editor.scene_file.ask_on_close`: the one rule of it.
fn closing_of(unsaved: bool, ask: bool) -> Closing {
    match (unsaved, ask) {
        (false, _) => Closing::Close,
        (true, true) => Closing::Ask,
        (true, false) => Closing::SaveThenClose,
    }
}

/// What `slot` holds for the saving `id`, taken out of it; nothing, and `slot` left as it is,
/// when it holds another saving's.
pub(crate) fn of_saving<T>(slot: &mut Option<(u64, T)>, id: u64) -> Option<T> {
    if slot.as_ref().is_some_and(|(known, _)| *known == id) {
        return slot.take().map(|(_, held)| held);
    }
    None
}

/// A call the window sent for a close, followed until it is answered.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Sent {
    /// It closes the scene for this.
    Close(Leaving),
    /// It closes the editor, the close given up since it was sent.
    GivenUp,
    /// It saves the scene, which closes for this once written.
    Save(Leaving),
}

/// What the answer to a call the window sent says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallAnswer {
    /// Done, or refused: nothing follows.
    Over,
    /// Refused for changes not saved, made since it was sent.
    Unsaved,
    /// The saving of this number is asked.
    Saving(u64),
}

/// What the window knows of the scene as it decides.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Now {
    /// Whether the scene has changes not saved.
    pub(crate) unsaved: bool,
    /// Whether the person is asked about them (`editor.scene_file.ask_on_close`).
    pub(crate) ask: bool,
    /// Whether a saving is asked or given, and not answered yet.
    pub(crate) writing: bool,
    /// Whether the window is asked to close.
    pub(crate) closing: bool,
    /// The last saving asked and not answered, by its number.
    pub(crate) last_save: Option<u64>,
}

/// How long a close waits for the disk: `notice` before the person is told of it, `most` before
/// the editor closes without waiting.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wait {
    pub(crate) notice: Duration,
    pub(crate) most: Duration,
}

impl Wait {
    /// That of `settings`: what the last files of the close are given is kept apart
    /// ([`CloseLimits`]).
    pub(crate) fn of(settings: &SceneFileSettings) -> Self {
        let (most, last) = spans(settings);
        Self {
            notice: Duration::from_millis(settings.close_notice_ms.into()),
            most: most.saturating_sub(last),
        }
    }
}

/// The longest a close waits for the disk in all, and the last part of it, kept for what is written
/// as the editor ends: never more than its share ([`LAST_SHARE`]), so that a saving keeps its own.
fn spans(settings: &SceneFileSettings) -> (Duration, Duration) {
    let most = Duration::from_millis(settings.close_wait_most_ms.into());
    let last = Duration::from_millis(settings.rescue_wait_most_ms.into());
    (most, last.min(most / LAST_SHARE))
}

/// Fixed (structure): the share of the whole close its last part takes at most: half.
const LAST_SHARE: u32 = 2;

/// Fixed (structure): the share of the part of the journal the end of the graphics card leaves to
/// it: half.
const GRAPHICS_SHARE: u32 = 2;

/// The last part of a close, in milliseconds, that leaves `stop_ms` to the stop of the engine host
/// beside the share of the journal of the events ([`JOURNAL_SHARE`]), rounded up.
pub(crate) fn last_needed_ms(stop_ms: u64) -> u64 {
    let shares = u64::from(JOURNAL_SHARE);
    stop_ms.saturating_mul(shares).div_ceil(shares - 1)
}

/// The last part of the close `settings` give and the one a stop of the engine host of `stop`
/// needs, in milliseconds, when it is too short for it.
pub(crate) fn last_too_short(settings: &SceneFileSettings, stop: Duration) -> Option<(u64, u64)> {
    let ms = |span: Duration| u64::try_from(span.as_millis()).unwrap_or(u64::MAX);
    let (given, needed) = (ms(spans(settings).1), last_needed_ms(ms(stop)));
    (given < needed).then_some((given, needed))
}

/// The last part of the close too short for the stop of the engine, said once for each values.
#[derive(Debug, Default)]
pub(crate) struct LastFiles {
    /// The versions of the settings it was last judged with; none before the first time.
    versions: Option<(u64, u64, u64)>,
    said: Option<(u64, u64)>,
}

impl LastFiles {
    /// What is to be said now of `short` ([`last_too_short`]), read only when the settings, at
    /// `versions`, changed: nothing when it is long enough, or when the same was said.
    pub(crate) fn told(
        &mut self,
        versions: (u64, u64, u64),
        short: impl FnOnce() -> Option<(u64, u64)>,
    ) -> Option<(u64, u64)> {
        if self.versions.replace(versions) == Some(versions) {
            return None;
        }
        let short = short();
        if std::mem::replace(&mut self.said, short) == short {
            return None;
        }
        short
    }
}

/// Fixed (structure): the share of the last part of the close kept for the journal of the events
/// alone, which says what the others came to: an eighth.
const JOURNAL_SHARE: u32 = 8;

/// Until when the close of the editor waits for each of its files: one limit for the whole close,
/// never one wait after another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CloseLimits {
    /// The savings; none when they are not waited for.
    pub(crate) savings: Option<Instant>,
    /// What is written as the editor ends: the rescue copy, the preferences, the files of the
    /// engine, all at the same time.
    pub(crate) files: Instant,
    /// The threads of presentation and the device: half of the share of the journal kept for it, so
    /// that a graphics card that answers no more is still told there.
    pub(crate) graphics: Instant,
    /// The journal of the events, the last.
    pub(crate) journal: Instant,
}

impl CloseLimits {
    /// Those of the end of the editor at `now`, whose close began to wait for the disk at `began`,
    /// asked `unwaited` or not. What is written at the end always has its part.
    pub(crate) fn of(
        settings: &SceneFileSettings,
        (began, now): (Instant, Instant),
        unwaited: bool,
    ) -> Self {
        let (most, last) = spans(settings);
        let journal = if unwaited {
            now + last
        } else {
            (began + most).max(now + last)
        };
        Self {
            savings: (!unwaited).then(|| journal - last),
            files: journal - last / JOURNAL_SHARE,
            graphics: journal - last / JOURNAL_SHARE / GRAPHICS_SHARE,
            journal,
        }
    }
}

/// What the window does next.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CloseNext {
    Nothing,
    /// It closes the scene by the command of this, its changes forgotten or not.
    Leave(Leaving, bool),
    /// It saves the scene, then closes it for this, if anything.
    Save(Option<Leaving>),
    /// It gives up the close asked (`editor.app.cancel_close`).
    GiveUp,
    /// It shows the question: the one of a close that waits for the disk (`true`), or the one of
    /// the changes not saved.
    Show(bool),
}

/// The question shown.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Shown {
    /// Whether it is the question of a close that waits for the disk.
    waits: bool,
    /// What it closes; none once the close is given up meanwhile.
    leaving: Option<Leaving>,
}

/// What the window holds for a close: what closes once a saving is written, the questions to ask
/// and the one shown, how long the close waits.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Leaves {
    /// What closes the scene once the saving of this number is written: the person asked to save
    /// before.
    pub(crate) after_save: Option<(u64, Leaving)>,
    /// The calls sent and not answered yet: one put off by its boundary is answered at a later one.
    calls: Vec<(InvocationId, Sent)>,
    /// The questions to ask, in their order, until they are shown.
    asked: Vec<Leaving>,
    shown: Option<Shown>,
    /// When the wait of the close began, and whether the person is told of it.
    since: Option<Instant>,
    told: bool,
}

impl Leaves {
    /// Whether the editor is to close once a saving under way is written: asked to close, or to
    /// save then close.
    pub(crate) fn waits(&self, now: &Now) -> bool {
        let after = matches!(self.after_save, Some((_, Leaving::Quit)));
        now.writing && (now.closing || after)
    }

    /// Whether nothing of it is under way: no question asked or shown, no saving, no call sent.
    pub(crate) fn idle(&self) -> bool {
        self.after_save.is_none()
            && self.calls.is_empty()
            && self.asked.is_empty()
            && self.shown.is_none()
    }

    /// The scene is to close for `leaving`: at once when nothing is lost, else the person is asked
    /// first, or it is saved first. The editor that waits for the disk already says so.
    pub(crate) fn leave(&mut self, leaving: Leaving, now: &Now) -> CloseNext {
        if leaving == Leaving::Quit && self.waits(now) {
            self.ask(Leaving::QuitUnwaited);
            return CloseNext::Nothing;
        }
        match closing_of(now.unsaved, now.ask) {
            Closing::Close => CloseNext::Leave(leaving, false),
            Closing::SaveThenClose => CloseNext::Save(Some(leaving)),
            Closing::Ask => {
                self.ask(leaving);
                CloseNext::Nothing
            }
        }
    }

    /// `leaving` closes the scene once the saving `id` is written ([`Leaving::over`]).
    fn after(&mut self, id: u64, leaving: Leaving) {
        let held = self.after_save.take().map(|(_, held)| held);
        self.after_save = Some((id, leaving.over(held)));
    }

    /// The window sent the call `call`, which does `sent`.
    pub(crate) fn sent(&mut self, call: InvocationId, sent: Sent) {
        self.calls.push((call, sent));
    }

    /// Whether `call` is one the window sent for a close and waits for.
    pub(crate) fn follows(&self, call: InvocationId) -> bool {
        self.calls.iter().any(|(known, _)| *known == call)
    }

    /// The call `call` is answered `answer`, the window asked to close by `close`, or its close
    /// given up at the same boundary (`given_up`): a saving is tied to what closes once it is
    /// written; a close refused for changes made since it was sent asks the person; one that quits
    /// though given up closes nothing.
    pub(crate) fn call_answered(
        &mut self,
        (call, answer): (InvocationId, CallAnswer),
        close: &mut Option<CloseCall>,
        given_up: bool,
        now: &Now,
    ) -> CloseNext {
        let Some(at) = self.calls.iter().position(|(known, _)| *known == call) else {
            return CloseNext::Nothing;
        };
        match (self.calls.swap_remove(at).1, answer) {
            (Sent::Save(leaving), CallAnswer::Saving(id)) => self.after(id, leaving),
            (Sent::GivenUp, _) => {
                close.take_if(|close| close.by == call);
            }
            (Sent::Close(leaving), _) if given_up && leaving.quits() => {
                close.take_if(|close| close.by == call);
            }
            (Sent::Close(leaving), CallAnswer::Unsaved) => return self.leave(leaving, now),
            (Sent::Save(_) | Sent::Close(_), _) => {}
        }
        CloseNext::Nothing
    }

    /// Asks the question of `leaving` once the one shown is answered; the same one asked or shown
    /// already is not asked twice, the last scene asked to open alone opens.
    fn ask(&mut self, leaving: Leaving) {
        let same =
            |known: &Leaving| std::mem::discriminant(known) == std::mem::discriminant(&leaving);
        let shown = self.shown.as_ref().and_then(|shown| shown.leaving.as_ref());
        if shown.is_some_and(same) {
            return;
        }
        match self.asked.iter().position(same) {
            Some(at) => self.asked[at] = leaving,
            None => self.asked.push(leaving),
        }
    }

    /// The next question, no other question nor box of the system being open: shown if it still
    /// stands; the disk no longer waited for, or nothing left to lose, nothing is asked.
    pub(crate) fn show(&mut self, now: &Now) -> CloseNext {
        while !self.asked.is_empty() {
            let leaving = self.asked.remove(0);
            let waits = leaving == Leaving::QuitUnwaited;
            if waits && !self.waits(now) {
                continue;
            }
            if !waits && !now.unsaved {
                return CloseNext::Leave(leaving, false);
            }
            self.shown = Some(Shown {
                waits,
                leaving: Some(leaving),
            });
            return CloseNext::Show(waits);
        }
        CloseNext::Nothing
    }

    /// The folder of the project that opens once the question shown is answered, if one does.
    pub(crate) fn opening(&self) -> Option<&str> {
        self.shown.as_ref()?.leaving.as_ref()?.opens()
    }

    /// The question shown is answered.
    pub(crate) fn answered(&mut self, answer: Keep, now: &Now) -> CloseNext {
        let Some(shown) = self.shown.take() else {
            return CloseNext::Nothing;
        };
        match (shown.waits, shown.leaving, answer) {
            // The close given up meanwhile: no answer closes the editor; asked to save, it saves.
            (false, None, Keep::Save) => CloseNext::Save(None),
            (_, None, _) => CloseNext::Nothing,
            // Left open: whatever else is held to close the editor is given up too.
            (_, Some(leaving), Keep::Stay) => {
                if leaving.quits() {
                    // At once: no question held is shown before the command is played.
                    self.given_up();
                    CloseNext::GiveUp
                } else {
                    CloseNext::Nothing
                }
            }
            // Answered by the disk meanwhile, and still open: what is not saved is asked about.
            (true, Some(_), _) if !self.waits(now) => self.leave(Leaving::Quit, now),
            // Asked to wait on: the longest wait begins again.
            (true, Some(_), Keep::Save) => {
                self.since = None;
                CloseNext::Nothing
            }
            (_, Some(leaving), Keep::Discard) => CloseNext::Leave(leaving, true),
            (false, Some(leaving), Keep::Save) => CloseNext::Save(Some(leaving)),
        }
    }

    /// The close of the editor is given up: nothing held for it closes it any more.
    pub(crate) fn given_up(&mut self) {
        self.after_save.take_if(|(_, leaving)| leaving.quits());
        self.calls
            .retain(|(_, sent)| !matches!(sent, Sent::Save(leaving) if leaving.quits()));
        for (_, sent) in &mut self.calls {
            if matches!(sent, Sent::Close(leaving) if leaving.quits()) {
                *sent = Sent::GivenUp;
            }
        }
        self.asked.retain(|leaving| !leaving.quits());
        if let Some(shown) = self.shown.as_mut() {
            shown.leaving.take_if(|leaving| leaving.quits());
        }
    }

    /// The saving `id` is written: what waited for it closes the scene. Changed meanwhile, the
    /// scene closes once a saving asked since is written, else the person is asked again.
    pub(crate) fn saved(&mut self, id: u64, now: &Now) -> CloseNext {
        let Some(leaving) = of_saving(&mut self.after_save, id) else {
            return CloseNext::Nothing;
        };
        if now.unsaved
            && let Some(last) = now.last_save
        {
            self.after(last, leaving);
            return CloseNext::Nothing;
        }
        self.leave(leaving, now)
    }

    /// Follows the wait of the close at `at`: the person is told of it once, `wait.notice` after it
    /// began. When the loop wakes to tell her, or to close without waiting ([`Self::too_long`]);
    /// none when nothing is waited for.
    pub(crate) fn follow_wait(&mut self, now: &Now, at: Instant, wait: Wait) -> Option<Instant> {
        if !self.waits(now) {
            (self.since, self.told) = (None, false);
            return None;
        }
        let since = *self.since.get_or_insert(at);
        let last = since + wait.most;
        if self.told {
            return Some(last);
        }
        let due = since + wait.notice;
        if due > at {
            return Some(due.min(last));
        }
        // Told once the question has its place among those to show, whatever is shown now.
        self.ask(Leaving::QuitUnwaited);
        self.told = true;
        Some(last)
    }

    /// When the close began to wait for the disk, if it waited up to now.
    pub(crate) fn began(&self) -> Option<Instant> {
        self.since
    }

    /// Whether the close waited for the disk as long as it may at `at`, followed there
    /// ([`Self::follow_wait`]): what waited for the saving to close the editor waits no more, the
    /// window closes ([`CloseWindow::close_late`]).
    fn too_long(&mut self, now: &Now, at: Instant, wait: Wait) -> bool {
        let over = self.waits(now) && self.since.is_some_and(|since| at >= since + wait.most);
        if over {
            self.after_save.take_if(|(_, leaving)| leaving.quits());
            self.asked
                .retain(|leaving| *leaving != Leaving::QuitUnwaited);
        }
        over
    }

    /// Whether the loop must not sleep yet: a question waits to be shown, none being open
    /// (`free`), a wait began that it has not followed, or a call was just sent (`woken`).
    pub(crate) fn turns_again(&self, now: &Now, free: bool, woken: bool) -> bool {
        (free && !self.asked.is_empty())
            || (self.since.is_none() && self.waits(now))
            || (woken && !self.calls.is_empty())
    }
}

/// What a turn of the loop plays a close on: the window, or the editor of the tests.
pub(crate) trait CloseWindow {
    fn leaves(&mut self) -> &mut Leaves;
    fn now(&self) -> Now;
    /// Whether no question nor box of the system is open.
    fn free(&self) -> bool;
    /// The answer to the question shown, once it came.
    fn answer(&mut self) -> Option<Keep>;
    /// Does what was decided.
    fn does(&mut self, next: CloseNext);
    /// Applies the calls waiting, and reads their answers ([`Leaves::call_answered`]).
    fn play_calls(&mut self);
    /// Reads what the disk answered ([`Leaves::saved`]).
    fn read_disk(&mut self);
    /// Whether the close was given up since it was last read; what is held out of [`Leaves`] for it
    /// is forgotten.
    fn take_given_up(&mut self) -> bool;
    /// The disk did not answer in time: the close asked waits for it no more, the changes made since
    /// the last saving asked never forgotten.
    fn close_late(&mut self);
    /// What it does of the close asked ([`close_step`]).
    fn close_step(&mut self) -> CloseStep;
    fn exit(&mut self);
}

/// The questions of a turn of the loop, before it draws or sleeps: the wait of the close followed
/// at `at` first, so that the question it asks is shown at this turn; then the next question shown,
/// and the answer read. A wait too long closes the window at once, or asks about the changes made
/// since. When the loop wakes for the wait ([`Leaves::follow_wait`]).
pub(crate) fn questions(window: &mut impl CloseWindow, at: Instant, wait: Wait) -> Option<Instant> {
    let now = window.now();
    let mut due = window.leaves().follow_wait(&now, at, wait);
    if window.leaves().too_long(&now, at, wait) {
        window.close_late();
        if settle(window) {
            return None;
        }
        due = None;
    }
    let now = window.now();
    if window.free() {
        let next = window.leaves().show(&now);
        // At rest, nothing wakes the loop.
        if next != CloseNext::Nothing {
            window.does(next);
        }
    }
    if let Some(answer) = window.answer() {
        let now = window.now();
        let next = window.leaves().answered(answer, &now);
        window.does(next);
    }
    due
}

/// The boundary of a turn of the loop: the calls, then the disk, then the close settled.
pub(crate) fn boundary(window: &mut impl CloseWindow) {
    window.play_calls();
    window.read_disk();
    settle(window);
}

/// The close settled once calls were applied or the disk read: one given up closes nothing; else
/// the window closes, waits, or asks the person first. Whether it closes.
pub(crate) fn settle(window: &mut impl CloseWindow) -> bool {
    if window.take_given_up() {
        window.leaves().given_up();
    }
    match window.close_step() {
        CloseStep::Stay => {}
        CloseStep::Ask => {
            let now = window.now();
            let next = window.leaves().leave(Leaving::Quit, &now);
            window.does(next);
        }
        CloseStep::Exit => {
            window.exit();
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests;

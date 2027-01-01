//! The menus of the system
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`):
//! the bar of menus of the application and the menu of the right click, both made of one kind of
//! table ([`MenuRow`]). Here are the table, its checks, and what the threads share; the main thread
//! shows it (`shell::menu`).
//!
//! A table is given whole and never written again: another one takes its place. The mutex is taken
//! when a menu is asked, answered or closed alone, never at an image; at rest the main thread reads
//! two pointers, and the queue of the clicks of `muda` while a menu of ours lives.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

use arc_swap::ArcSwapOption;
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_base::{EngineError, ErrorMessage};
use t3dd_collections::BoundedQueue;
use t3dd_math::Rect;
use t3dd_platform::WindowId;

use crate::alert::{AlertShared, AlertState};
use crate::asked::Awaited;
use crate::codes;
use crate::file_dialog::FileDialogShared;
use crate::settings::Values;
use crate::state::SystemUi;

/// What a row of a menu is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MenuRowKind {
    /// It is chosen.
    #[default]
    Action,
    /// It is chosen, and ticked or not: the tick shown is always the one of the table.
    Tick(bool),
    /// A line between two groups.
    Separator,
    /// The title of a group, never chosen.
    Heading,
    /// A menu that opens from it.
    Menu,
    /// In the bar: the menu where the system lists the windows of the application.
    WindowMenu,
    /// In the bar: the menu where the system puts its search.
    HelpMenu,
}

impl MenuRowKind {
    /// Fixed (format): its name in a command; the tick is said apart.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Action => "action",
            Self::Tick(_) => "tick",
            Self::Separator => "separator",
            Self::Heading => "heading",
            Self::Menu => "menu",
            Self::WindowMenu => "window_menu",
            Self::HelpMenu => "help_menu",
        }
    }

    /// The kind its name in a command gives, ticked when `on`.
    pub(crate) fn of_name(name: &str, on: bool) -> Option<Self> {
        [
            Self::Action,
            Self::Tick(on),
            Self::Separator,
            Self::Heading,
            Self::Menu,
            Self::WindowMenu,
            Self::HelpMenu,
        ]
        .into_iter()
        .find(|kind| kind.name() == name)
    }

    /// Whether rows may hang from it.
    pub(crate) fn holds_rows(self) -> bool {
        matches!(self, Self::Menu | Self::WindowMenu | Self::HelpMenu)
    }

    /// Whether a person may choose it.
    fn is_chosen(self) -> bool {
        matches!(self, Self::Action | Self::Tick(_))
    }
}

/// Fixed (format): the parts of a pixel of a picture, a byte each: red, green, blue, alpha.
const PIXEL_PARTS: u64 = 4;

/// The picture of a row: a square of pixels.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MenuPicture {
    /// Its side, in pixels; one at least.
    pub side_px: u32,
    /// Its pixels, line by line: red, green, blue, alpha, a byte each.
    pub rgba: Arc<[u8]>,
}

impl MenuPicture {
    /// Whether its pixels fill its square.
    fn is_full(&self) -> bool {
        let side = u64::from(self.side_px);
        let bytes = (side * side).checked_mul(PIXEL_PARTS);
        side > 0 && bytes == u64::try_from(self.rgba.len()).ok()
    }
}

/// A row of a menu. A table lists a menu before the rows that hang from it, and the rows of one menu
/// in the order they show.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct MenuRow {
    /// Its number, one of a kind in the table; not read for a separator or a heading.
    pub id: u32,
    /// The number of the menu it hangs from; none, at the top.
    pub under: Option<u32>,
    /// What it is.
    pub kind: MenuRowKind,
    /// Its words, already in the language of the person; none for a separator.
    pub words: String,
    /// Whether it shows greyed, never chosen, with what hangs from it.
    pub greyed: bool,
    /// Its shortcut: the keys held then the key, joined by `+` (`Shift+Meta+KeyS`). One sign alone at
    /// the end (`Meta+s`) is the sign the key types; a name (`KeyS`) is its place on the
    /// keyboard. macOS shows and hears the letter of that name, wherever the keyboard has it. Windows
    /// shows it and does not hear it; it has no sign for `Meta`: the row shows without a shortcut.
    pub keys: Option<String>,
    /// Its picture; shown by an action alone.
    pub picture: Option<MenuPicture>,
}

/// The rows of a menu, shared, never written again.
pub type MenuRows = Arc<Vec<MenuRow>>;

/// Where a row was chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuFrom {
    /// The bar of menus of the application.
    Bar,
    /// The menu of the right click opened by this request.
    Context(u64),
}

/// Who chose a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuOrigin {
    /// A person, in the menu the system shows.
    Person,
    /// A command (`system_ui.menu.simulate`).
    Command,
}

impl MenuOrigin {
    /// Fixed (format): its word in an event.
    pub const fn word(self) -> u64 {
        match self {
            Self::Person => 0,
            Self::Command => 1,
        }
    }
}

/// A row chosen, as the interface receives it, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MenuChoice {
    /// The menu.
    pub from: MenuFrom,
    /// The number of the row.
    pub row: u32,
    /// Who chose it.
    pub origin: MenuOrigin,
}

/// Where a menu of the right click stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContextMenuState {
    /// Asked; the main thread has not opened it yet.
    Asked,
    /// Open.
    Open,
    /// Closed by the choice of this row.
    Chosen(u32),
    /// Closed without a choice.
    Dismissed,
}

impl ContextMenuState {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Asked | Self::Open => "pending",
            Self::Chosen(_) => "chosen",
            Self::Dismissed => "dismissed",
        }
    }

    /// Whether it is not closed yet.
    fn pending(self) -> bool {
        matches!(self, Self::Asked | Self::Open)
    }
}

/// A menu of the right click that waits for its answer.
#[derive(Clone, PartialEq, Debug)]
pub struct ContextMenuView {
    /// The number of the request.
    pub request: u64,
    /// The window it opens over.
    pub window: WindowId,
    /// Where it stands.
    pub state: ContextMenuState,
    /// Its rows.
    pub rows: MenuRows,
}

/// What the menus tell, by an event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuTold {
    /// A row chosen.
    Chosen(MenuChoice),
    /// The menu of this request closed without a choice.
    Dismissed(u64),
    /// The menu of the application is about to open over a window.
    AppAsked,
}

/// What tells the other threads.
pub(crate) type MenuTell = Box<dyn Fn(MenuTold) + Send + Sync>;

/// What closes the menu of a request while the main thread is held by it; asked from any thread.
pub(crate) type MenuCloser = Box<dyn Fn(u64) + Send + Sync>;

/// A menu of the right click the main thread is to open.
#[derive(Debug)]
#[cfg_attr(
    not(any(target_os = "macos", windows, test)),
    expect(dead_code, reason = "no line opens it there yet")
)]
pub(crate) struct ContextAsked {
    pub(crate) request: u64,
    pub(crate) window: WindowId,
    /// Where its top left corner goes, in pixels from the top left corner of the window.
    pub(crate) at_px: [f64; t3dd_math::PAIR_PARTS],
    pub(crate) rows: MenuRows,
    /// Whether surfaces close as it comes: the loop hides them before it is opened, which holds the
    /// main thread.
    pub(crate) after_surfaces: bool,
}

/// The menu of the application to open over a window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct AppMenuAsk {
    pub(crate) window: WindowId,
    /// Where a person asked, by a second click, what Windows opens as the menu of the window, in pixels
    /// from its top left corner: the menu opens there, always with the rows of the window. None, and it
    /// opens under its icon.
    pub(crate) second_click_px: Option<[f64; t3dd_math::PAIR_PARTS]>,
}

/// The menu of the application asked, or open.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct AppMenuOpening {
    /// Its number, among those of the menus of the right click.
    pub(crate) request: u64,
    pub(crate) ask: AppMenuAsk,
    /// Whether the main thread opened it.
    pub(crate) open: bool,
}

/// A request kept: its window, its state, and its rows until it closes.
struct Kept {
    request: u64,
    window: WindowId,
    state: ContextMenuState,
    rows: Option<MenuRows>,
}

/// The menus closed at once: that of the application, and that of the right click with what it was.
struct Emptied {
    app: Option<AppMenuOpening>,
    context: Option<(u64, ContextMenuState)>,
}

/// The requests of menus of the right click: the last number given, and those kept.
#[derive(Default)]
struct Requests {
    last: u64,
    kept: VecDeque<Kept>,
    /// The menu of the application, until it closes.
    app: Option<AppMenuOpening>,
    /// Whether a call sleeps in [`MenuShared::waited`]: a test closes its menu only then.
    #[cfg(test)]
    awaited: bool,
}

impl Requests {
    fn of(&mut self, request: u64) -> Option<&mut Kept> {
        self.kept.iter_mut().find(|kept| kept.request == request)
    }

    /// The request that waits for its answer: one at most, a new one closes the one before.
    fn waiting(&self) -> Option<&Kept> {
        self.kept.iter().find(|kept| kept.state.pending())
    }

    /// Puts `state` in place of that of `request` when it is pending: the one before.
    fn ends(&mut self, request: u64, state: ContextMenuState) -> Option<ContextMenuState> {
        let kept = self.of(request).filter(|kept| kept.state.pending())?;
        kept.rows = None;
        Some(core::mem::replace(&mut kept.state, state))
    }
}

/// What the threads share of the menus.
pub(crate) struct MenuShared {
    /// The rows asked for the bar; none, and the bar is the system's.
    bar: ArcSwapOption<Vec<MenuRow>>,
    /// The rows the bar of the system shows.
    shown: ArcSwapOption<Vec<MenuRow>>,
    asked: ArcSwapOption<ContextAsked>,
    /// Whether the menu of the application is asked, and not opened yet.
    app_asked: AtomicBool,
    requests: Mutex<Requests>,
    /// Told at each change of a request.
    changed: Condvar,
    choices: BoundedQueue<MenuChoice>,
    /// The choices gone before anybody read them.
    choices_lost: AtomicU64,
    /// How long the menus opened over a window, and those of the bar, held the main thread, in nanoseconds.
    held_ns: AtomicU64,
    ended: AtomicBool,
    tell: MenuTell,
    close: MenuCloser,
}

impl core::fmt::Debug for MenuShared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("MenuShared").finish_non_exhaustive()
    }
}

impl MenuShared {
    pub(crate) fn new(choices_max: u32, tell: MenuTell, close: MenuCloser) -> Self {
        Self {
            bar: ArcSwapOption::empty(),
            shown: ArcSwapOption::empty(),
            asked: ArcSwapOption::empty(),
            app_asked: AtomicBool::new(false),
            requests: Mutex::default(),
            changed: Condvar::new(),
            choices: BoundedQueue::new(sized(choices_max)),
            choices_lost: AtomicU64::new(0),
            held_ns: AtomicU64::new(0),
            ended: AtomicBool::new(false),
            tell,
            close,
        }
    }

    /// The rows asked for the bar.
    pub(crate) fn bar(&self) -> Option<MenuRows> {
        self.bar.load_full()
    }

    /// Asks `rows` in the bar: the ones before.
    pub(crate) fn ask_bar(&self, rows: Option<MenuRows>) -> Option<MenuRows> {
        self.bar.swap(rows)
    }

    /// Whether the bar of the system shows the rows asked.
    pub(crate) fn bar_shown(&self) -> bool {
        let shown = self.shown.load_full();
        shown.is_some() && self.bar_is(shown.as_ref())
    }

    /// Whether the rows asked for the bar are `shown`. Allocates nothing.
    pub(crate) fn bar_is(&self, shown: Option<&MenuRows>) -> bool {
        self.bar.load().as_ref().map(Arc::as_ptr) == shown.map(Arc::as_ptr)
    }

    /// The choices gone before anybody read them, since the module started.
    pub(crate) fn choices_lost(&self) -> u64 {
        self.choices_lost.load(Ordering::Relaxed)
    }

    /// How long the menus opened over a window, and those of the bar, held the main thread, in milliseconds.
    pub(crate) fn held_ms(&self) -> u64 {
        let held = Duration::from_nanos(self.held_ns.load(Ordering::Relaxed));
        u64::try_from(held.as_millis()).unwrap_or(u64::MAX)
    }

    /// Asks `rows` opened, the menu asked or open before closed: the number of the request.
    pub(crate) fn ask(
        &self,
        window: WindowId,
        at_px: [f64; t3dd_math::PAIR_PARTS],
        rows: MenuRows,
        answers_kept: u32,
        after_surfaces: bool,
    ) -> u64 {
        let mut requests = self.requests.locked();
        // Under the lock that lists the new one: of two asked at once, one alone stays.
        let before = self.emptied(&mut requests);
        requests.last += 1;
        let request = requests.last;
        // The pending one closed just above: every one kept is an answer, and the new one comes
        // beside them.
        while requests.kept.len() > sized(answers_kept).get() {
            requests.kept.pop_front();
        }
        requests.kept.push_back(Kept {
            request,
            window,
            state: ContextMenuState::Asked,
            rows: Some(Arc::clone(&rows)),
        });
        self.asked.store(Some(Arc::new(ContextAsked {
            request,
            window,
            at_px,
            rows,
            after_surfaces,
        })));
        drop(requests);
        self.emptied_said(before);
        // The module stopped meanwhile: nothing would open it nor close it any more.
        if self.ended.load(Ordering::Acquire) {
            self.asked.store(None);
            self.dismiss(request);
        }
        request
    }

    /// Says the menu `request`, which was `was`, closed without a choice; closes it on the screen.
    fn dismissal_said(&self, request: u64, was: Option<ContextMenuState>) {
        let Some(was) = was else {
            return;
        };
        self.changed.notify_all();
        if was == ContextMenuState::Open {
            (self.close)(request);
        }
        (self.tell)(MenuTold::Dismissed(request));
    }

    /// The menu `request` ends without a choice, if it is pending.
    pub(crate) fn dismiss(&self, request: u64) {
        let was = self
            .requests
            .locked()
            .ends(request, ContextMenuState::Dismissed);
        self.dismissal_said(request, was);
    }

    /// Asks the menu of the application by `ask`, the menu asked or open before closed.
    pub(crate) fn ask_app(&self, ask: AppMenuAsk) {
        let mut requests = self.requests.locked();
        let before = self.emptied(&mut requests);
        requests.last += 1;
        requests.app = Some(AppMenuOpening {
            request: requests.last,
            ask,
            open: false,
        });
        self.app_asked.store(true, Ordering::Release);
        drop(requests);
        self.emptied_said(before);
        (self.tell)(MenuTold::AppAsked);
        // The module stopped meanwhile: a menu opened now would hold the main thread for ever.
        if self.ended.load(Ordering::Acquire) {
            self.close_app();
        }
    }

    /// The menu of the application asked or open now.
    pub(crate) fn app(&self) -> Option<AppMenuOpening> {
        self.requests.locked().app
    }

    /// The menu of the application, asked or open, closes without a choice.
    pub(crate) fn close_app(&self) {
        let app = self.without_app(&mut self.requests.locked());
        self.app_gone(app);
    }

    /// Takes the menu of the application out of `requests`: say it by [`Self::app_gone`], the lock let go.
    fn without_app(&self, requests: &mut Requests) -> Option<AppMenuOpening> {
        self.app_asked.store(false, Ordering::Release);
        requests.app.take()
    }

    /// Closes `app` on the screen, if it was open there.
    fn app_gone(&self, app: Option<AppMenuOpening>) {
        if let Some(app) = app.filter(|app| app.open) {
            (self.close)(app.request);
        }
    }

    /// The menu that waits for its answer, if any, ends without a choice, and so does that of the
    /// application.
    pub(crate) fn dismiss_waiting(&self) {
        let before = self.emptied(&mut self.requests.locked());
        self.emptied_said(before);
    }

    /// Ends every menu of `requests`: say it by [`Self::emptied_said`], the lock let go.
    fn emptied(&self, requests: &mut Requests) -> Emptied {
        let waiting = requests.waiting().map(|kept| kept.request);
        Emptied {
            app: self.without_app(requests),
            context: waiting.and_then(|request| {
                let was = requests.ends(request, ContextMenuState::Dismissed)?;
                Some((request, was))
            }),
        }
    }

    /// Says the menus `before` closed, and closes them on the screen.
    fn emptied_said(&self, before: Emptied) {
        self.app_gone(before.app);
        if let Some((request, was)) = before.context {
            self.dismissal_said(request, Some(was));
        }
    }

    /// Where `request` stands; none when it is not kept.
    fn state(&self, request: u64) -> Option<ContextMenuState> {
        self.requests.locked().of(request).map(|kept| kept.state)
    }

    /// The row `row` of `from` chosen by `origin`: written for the interface, then told. A menu of
    /// the right click takes one choice, while it is pending.
    pub(crate) fn chosen(&self, from: MenuFrom, row: u32, origin: MenuOrigin) -> bool {
        if let MenuFrom::Context(request) = from {
            let was = self
                .requests
                .locked()
                .ends(request, ContextMenuState::Chosen(row));
            match was {
                None => return false,
                Some(was) => {
                    self.changed.notify_all();
                    if was == ContextMenuState::Open && origin == MenuOrigin::Command {
                        (self.close)(request);
                    }
                }
            }
        }
        if from == MenuFrom::Bar && origin == MenuOrigin::Command {
            self.close_app();
        }
        let choice = MenuChoice { from, row, origin };
        // Nobody reads them when the menus are driven by commands alone: the oldest goes.
        while self.choices.push(choice).is_err() {
            if self.choices.pop().is_some() {
                self.choices_lost.fetch_add(1, Ordering::Relaxed);
            }
        }
        (self.tell)(MenuTold::Chosen(choice));
        true
    }

    /// The module stops: the bar is the system's again, no menu stays open.
    pub(crate) fn end(&self) {
        self.ended.store(true, Ordering::Release);
        self.bar.store(None);
        self.asked.store(None);
        self.dismiss_waiting();
    }
}

impl Awaited for MenuShared {
    type State = ContextMenuState;

    fn waited(&self, request: u64, timeout: Duration) -> Option<ContextMenuState> {
        let requests = self.requests.locked();
        let (mut requests, _) =
            self.changed
                .wait_timeout_while_locked(requests, timeout, |requests| {
                    let pending = requests
                        .of(request)
                        .is_some_and(|kept| kept.state.pending());
                    #[cfg(test)]
                    {
                        requests.awaited = pending;
                    }
                    pending
                });
        requests.of(request).map(|kept| kept.state)
    }

    fn waits(state: &ContextMenuState) -> bool {
        state.pending()
    }

    fn wait_max_ms(values: &Values) -> u32 {
        values.menu.wait_max_ms
    }
}

/// What the main thread reads and writes.
#[cfg(any(target_os = "macos", windows, test))]
impl MenuShared {
    /// Whether a person may choose the row `row` in the table of the application of now: the menu open may
    /// show the one before it.
    pub(crate) fn may_choose(&self, row: u32) -> bool {
        self.bar().is_some_and(|rows| may_choose(&rows, row))
    }

    /// Whether the module stopped.
    pub(crate) fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// Writes the rows the bar of the system shows.
    pub(crate) fn say_bar_shown(&self, shown: Option<MenuRows>) {
        self.shown.store(shown);
    }

    /// The menu to open, once, its request open from now on; none when nothing is asked, or when it
    /// was closed before. One that `waits` stays asked.
    pub(crate) fn take_asked(
        &self,
        waits: impl FnOnce(&ContextAsked) -> bool,
    ) -> Option<Arc<ContextAsked>> {
        if self.asked.load().is_none() {
            return None;
        }
        // Under the lock no other menu is asked: the one read is the one taken.
        let mut requests = self.requests.locked();
        let asked = self.asked.load_full()?;
        let kept = requests
            .of(asked.request)
            .filter(|kept| kept.state == ContextMenuState::Asked);
        if let Some(kept) = kept {
            if waits(&asked) {
                return None;
            }
            kept.state = ContextMenuState::Open;
            self.asked.store(None);
            return Some(asked);
        }
        self.asked.store(None);
        None
    }

    /// The menu of the application to open, once, open from now on; none when nothing is asked. One
    /// that `waits` stays asked.
    pub(crate) fn take_app(
        &self,
        waits: impl FnOnce(&AppMenuAsk) -> bool,
    ) -> Option<AppMenuOpening> {
        if !self.app_asked.load(Ordering::Acquire) {
            return None;
        }
        let mut requests = self.requests.locked();
        let app = requests.app.as_mut().filter(|app| !app.open)?;
        if waits(&app.ask) {
            return None;
        }
        app.open = true;
        self.app_asked.store(false, Ordering::Release);
        Some(*app)
    }

    /// The menu of the application `request` closed.
    pub(crate) fn app_closed(&self, request: u64) {
        let mut requests = self.requests.locked();
        if requests.app.is_some_and(|app| app.request == request) {
            requests.app = None;
        }
    }

    /// Whether the menu `request` still waits for its answer.
    pub(crate) fn pending(&self, request: u64) -> bool {
        self.state(request).is_some_and(ContextMenuState::pending)
    }

    /// The main thread was held `spent` by a menu.
    pub(crate) fn add_held(&self, spent: Duration) {
        let spent = t3dd_base::NanoDuration::from_duration(spent);
        self.held_ns.fetch_add(spent.0, Ordering::Relaxed);
    }
}

/// `count` as the size of a store, one at least.
fn sized(count: u32) -> NonZeroUsize {
    usize::try_from(count)
        .ok()
        .and_then(NonZeroUsize::new)
        .unwrap_or(NonZeroUsize::MIN)
}

/// The refusal of a table, `why`.
fn rows_refused(why: ErrorMessage) -> EngineError {
    EngineError::new(codes::ROWS_INVALID, why)
}

/// Whether the system reads the shortcut `keys`; asked only where the menus are served.
fn keys_read(keys: &str) -> bool {
    #[cfg(any(target_os = "macos", windows))]
    {
        crate::shell::menu::made::keys_read(keys)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        !keys.is_empty()
    }
}

/// Checks that `rows` make a menu, of at most `rows_max` rows; a bar when `bar`.
fn checked(rows: &[MenuRow], rows_max: u32, bar: bool) -> Result<(), EngineError> {
    if rows.is_empty() {
        return Err(rows_refused(t3dd_base::message!("the menu has no row")));
    }
    if rows.len() > sized(rows_max).get() {
        return Err(rows_refused(t3dd_base::message!(
            "the menu has {count} rows, more than it may", count = t3dd_base::saturated_u32(rows.len());
            hint = "raise system_ui.menu.rows_max"
        )));
    }
    // The rows met so far, and whether others may hang from each.
    let mut met: HashMap<u32, bool> = HashMap::with_capacity(rows.len());
    for (place, row) in rows.iter().enumerate() {
        let place = t3dd_base::saturated_u32(place);
        if let Some(under) = row.under
            && met.get(&under) != Some(&true)
        {
            return Err(rows_refused(t3dd_base::message!(
                "the row at place {place} hangs from no menu listed before it",
                place = place
            )));
        }
        if bar && row.under.is_none() && !row.kind.holds_rows() {
            return Err(rows_refused(t3dd_base::message!(
                "the row at place {place} is at the top of the bar, which holds menus alone",
                place = place
            )));
        }
        if matches!(row.kind, MenuRowKind::WindowMenu | MenuRowKind::HelpMenu)
            && !(bar && row.under.is_none())
        {
            return Err(rows_refused(t3dd_base::message!(
                "the row at place {place} is a menu of the windows or of the help out of the top of a bar",
                place = place
            )));
        }
        if row.words.is_empty() && row.kind != MenuRowKind::Separator {
            return Err(rows_refused(t3dd_base::message!(
                "the row at place {place} has no words",
                place = place
            )));
        }
        if row
            .keys
            .as_deref()
            .is_some_and(|keys| !row.kind.is_chosen() || !keys_read(keys))
        {
            return Err(rows_refused(t3dd_base::message!(
                "the row at place {place} has a shortcut that is not one, or is never chosen",
                place = place
            )));
        }
        if row
            .picture
            .as_ref()
            .is_some_and(|picture| !picture.is_full())
        {
            return Err(rows_refused(t3dd_base::message!(
                "the row at place {place} has a picture whose pixels do not fill its square",
                place = place
            )));
        }
        if (row.kind.is_chosen() || row.kind.holds_rows())
            && met.insert(row.id, row.kind.holds_rows()).is_some()
        {
            return Err(rows_refused(t3dd_base::message!(
                "the row at place {place} has the number of another row",
                place = place
            )));
        }
    }
    Ok(())
}

/// Whether the row `row` of `rows` may be chosen now: neither it nor a menu above it is greyed.
fn may_choose(rows: &[MenuRow], row: u32) -> bool {
    let of = |id: u32| {
        rows.iter()
            .find(|row| row.id == id && (row.kind.is_chosen() || row.kind.holds_rows()))
    };
    let Some(row) = of(row).filter(|row| row.kind.is_chosen()) else {
        return false;
    };
    // A menu is listed before what hangs from it: the walk ends.
    let mut at = Some(row);
    while let Some(row) = at {
        if row.greyed {
            return false;
        }
        at = row.under.and_then(of);
    }
    true
}

/// The box of the system that holds `window`, or waits for it. An alert the interface shows itself holds
/// nothing.
pub(crate) fn box_over(
    alerts: &AlertShared,
    file_dialogs: &FileDialogShared,
    window: WindowId,
) -> Option<&'static str> {
    if alerts.over(window, |state| *state != AlertState::Absent) {
        Some("an alert")
    } else if file_dialogs.over(window, |_| true) {
        Some("a box of files")
    } else {
        None
    }
}

impl SystemUi {
    /// Shows `rows` in the bar of menus of the application, at the next turn of the main thread; or,
    /// with none, gives back the bar that was there before. The rows before. Where the system has no
    /// bar of its own, they open from an icon ([`SystemUi::app_menu_behind_icon`]).
    ///
    /// The menus are the rows at the top, the first one under the name of the application. A new
    /// table of the same shape (the same numbers, in the same order, of the same kinds, under the same
    /// menus, with the same shortcuts, the same words of the headings and pictures on the same rows)
    /// writes only the rows that changed; another one makes the bar again.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`; `system_ui.menu.rows_invalid`.
    pub fn set_app_menu(
        &self,
        rows: Option<Vec<MenuRow>>,
    ) -> Result<Option<MenuRows>, EngineError> {
        self.checked_app_menu(rows.as_deref())?;
        let before = self.menus.ask_bar(rows.map(Arc::new));
        self.windows.wake_loop();
        Ok(before)
    }

    /// Opens the menu of the application over `window`, under its icon, at the next turn of the main
    /// thread, as a person does by a click there; the menu asked or open before is closed. For a system
    /// whose menus open from an icon ([`SystemUi::app_menu_behind_icon`]).
    ///
    /// The main thread is held while the menu is open; the images and the simulation go on.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`; `system_ui.menu.unknown` when no rows are asked
    /// ([`SystemUi::set_app_menu`]); `system_ui.menu.window_held`; the refusals of
    /// `WindowClient::window`.
    pub fn open_app_menu(&self, window: WindowId) -> Result<(), EngineError> {
        self.checked_app_menu_opening(window)?;
        self.menus.ask_app(AppMenuAsk {
            window,
            second_click_px: None,
        });
        self.windows.wake_loop();
        Ok(())
    }

    /// The checks of [`SystemUi::open_app_menu`], nothing asked.
    pub(crate) fn checked_app_menu_opening(&self, window: WindowId) -> Result<(), EngineError> {
        if self.app_menu_available() && !self.app_menu_behind_icon() {
            return Err(EngineError::new(
                codes::UNAVAILABLE,
                t3dd_base::message!("the bar of this system always shows the menus of the application";
                    hint = "choose a row by system_ui.menu.simulate"),
            ));
        }
        self.serving_where(
            self.app_menu_behind_icon(),
            "a menu of the application that opens from a window",
        )?;
        if self.menus.bar().is_none() {
            return Err(unknown_request());
        }
        self.known(window)?;
        self.held_by_no_box(window)
    }

    /// Refuses a menu over `window` while an alert or a box of files of the system holds it, or waits for
    /// it: its rows would act on a window the person must answer first, and close it under the box.
    pub(crate) fn held_by_no_box(&self, window: WindowId) -> Result<(), EngineError> {
        let Some(holds) = box_over(&self.alerts, &self.file_dialogs, window) else {
            return Ok(());
        };
        Err(EngineError::new(
            codes::MENU_WINDOW_HELD,
            t3dd_base::message!("{holds} of the system holds this window: no menu opens over it", holds = holds;
                hint = "answer it, or close it by system_ui.alert.destroy or \
                        system_ui.file_dialog.destroy, then ask the menu again"),
        ))
    }

    /// Closes the menu of the application open over a window, without a choice; nothing when none is.
    pub fn close_app_menu(&self) {
        self.menus.close_app();
    }

    /// The window the menu of the application is asked or open over; none when it is closed.
    pub fn app_menu_window(&self) -> Option<WindowId> {
        self.menus.app().map(|app| app.ask.window)
    }

    /// The checks of [`SystemUi::set_app_menu`], nothing asked.
    pub(crate) fn checked_app_menu(&self, rows: Option<&[MenuRow]>) -> Result<(), EngineError> {
        self.serving_where(self.app_menu_available(), "the bar of menus")?;
        rows.map_or(Ok(()), |rows| checked(rows, self.menu_values().0, true))
    }

    /// The rows asked for the bar; none when it is the system's.
    pub fn app_menu(&self) -> Option<MenuRows> {
        self.menus.bar()
    }

    /// Whether the bar of the system shows the rows asked: not before the turn of the main thread that
    /// follows them. Another owner that puts its bar over it since is not seen.
    pub fn app_menu_shown(&self) -> bool {
        self.menus.bar_shown()
    }

    /// Opens `rows` as a menu of the system over `window`, at the next turn of the main thread, under
    /// the rectangle `anchor_px` (pixels from the top left corner of the window; no size for a menu at
    /// the pointer): the number of the request. A menu asked or open before is closed, and so are the
    /// surfaces raised over the windows: a menu asked over one of them opens at the same place of the
    /// screen, over the window under it.
    ///
    /// The main thread is held while the menu is open; the images and the simulation go on.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`; `system_ui.menu.rows_invalid`; `system_ui.menu.window_held`; the refusals
    /// of `WindowClient::window`.
    pub fn open_context_menu(
        &self,
        window: WindowId,
        anchor_px: Rect,
        rows: Vec<MenuRow>,
    ) -> Result<u64, EngineError> {
        self.checked_context_menu(window, anchor_px, &rows)?;
        let at_px = [anchor_px.left, anchor_px.top + anchor_px.height];
        // A surface closes as the menu comes: the menu goes to the window under it, at the same place.
        let (window, at_px) = self.popups.state().under(window, at_px);
        let closes = self.box_opened(crate::popup::SystemBoxKind::Menu);
        let request = self
            .menus
            .ask(window, at_px, Arc::new(rows), self.menu_values().1, closes);
        self.windows.wake_loop();
        Ok(request)
    }

    /// The checks of [`SystemUi::open_context_menu`], nothing asked.
    pub(crate) fn checked_context_menu(
        &self,
        window: WindowId,
        anchor_px: Rect,
        rows: &[MenuRow],
    ) -> Result<(), EngineError> {
        self.serving_where(self.context_menu_available(), "the menu of the right click")?;
        if !anchor_px.parts().iter().all(|part| part.is_finite()) {
            return Err(rows_refused(t3dd_base::message!(
                "the place of the menu is not finite"
            )));
        }
        checked(rows, self.menu_values().0, false)?;
        self.known(window)?;
        let root = self.popups.state().root(window);
        self.held_by_no_box(root)
    }

    /// Where the menu of the right click `request` stands; none when its answer is no longer kept
    /// (`system_ui.menu.answers_kept`).
    pub fn context_menu(&self, request: u64) -> Option<ContextMenuState> {
        self.menus.state(request)
    }

    /// The menu of the right click that waits for its answer; none when none does.
    pub fn waiting_context_menu(&self) -> Option<ContextMenuView> {
        let requests = self.menus.requests.locked();
        let kept = requests.waiting()?;
        Some(ContextMenuView {
            request: kept.request,
            window: kept.window,
            state: kept.state,
            rows: kept.rows.clone()?,
        })
    }

    /// Closes the menu of the right click `request` without a choice; nothing when it is closed.
    ///
    /// # Errors
    ///
    /// `system_ui.menu.unknown`.
    pub fn close_context_menu(&self, request: u64) -> Result<(), EngineError> {
        if self.menus.state(request).is_none() {
            return Err(unknown_request());
        }
        self.menus.dismiss(request);
        Ok(())
    }

    /// The next row chosen, for the interface, in the order they were; none when all are read. Read
    /// by one owner, after each wake of the loop: a choice wakes it.
    pub fn next_menu_choice(&self) -> Option<MenuChoice> {
        self.menus.choices.pop()
    }

    /// Chooses `row` as a person would: of the menu of the right click `request`, or of the bar with
    /// none. A greyed row is never chosen.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`; `system_ui.menu.unknown`.
    pub fn choose_menu_row(&self, request: Option<u64>, row: u32) -> Result<(), EngineError> {
        self.checked_choice(request, row)?;
        let from = request.map_or(MenuFrom::Bar, MenuFrom::Context);
        if !self.menus.chosen(from, row, MenuOrigin::Command) {
            return Err(unknown_request());
        }
        self.windows.wake_loop();
        Ok(())
    }

    /// The checks of [`SystemUi::choose_menu_row`], nothing chosen.
    pub(crate) fn checked_choice(&self, request: Option<u64>, row: u32) -> Result<(), EngineError> {
        if request.is_some() {
            self.serving_where(self.context_menu_available(), "the menu of the right click")?;
        } else {
            self.serving_where(self.app_menu_available(), "the bar of menus")?;
        }
        let rows = match request {
            None => self.menus.bar(),
            Some(request) => self
                .menus
                .requests
                .locked()
                .of(request)
                .filter(|kept| kept.state.pending())
                .and_then(|kept| kept.rows.clone()),
        };
        let rows = rows.ok_or_else(unknown_request)?;
        if may_choose(&rows, row) {
            return Ok(());
        }
        let why = if request.is_some() {
            t3dd_base::message!("the menu has no row of this number to choose now";
                hint = "read the rows by system_ui.context_menu.list: a greyed row is never chosen")
        } else {
            t3dd_base::message!("the bar has no row of this number to choose now";
                hint = "read the rows by system_ui.app_menu.get: a greyed row is never chosen")
        };
        Err(EngineError::new(codes::MENU_UNKNOWN, why))
    }

    /// `system_ui.menu.rows_max` and `system_ui.menu.answers_kept`.
    fn menu_values(&self) -> (u32, u32) {
        let values = self.shared.values.load();
        (values.menu.rows_max, values.menu.answers_kept)
    }
}

/// The refusal of a request that is not kept, or closed.
pub(crate) fn unknown_request() -> EngineError {
    EngineError::new(
        codes::MENU_UNKNOWN,
        t3dd_base::message!("no menu of this request waits, or no bar is asked";
            hint = "open one by system_ui.context_menu.create, or give the bar by system_ui.app_menu.set"),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Instant;

    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};

    use super::*;
    use crate::asked::{WaitJob, WaitStep};
    use crate::state::Shared;

    /// A row of `kind` under `under`, its words from its number.
    pub(crate) fn row(id: u32, under: Option<u32>, kind: MenuRowKind) -> MenuRow {
        MenuRow {
            id,
            under,
            kind,
            words: if kind == MenuRowKind::Separator {
                String::new()
            } else {
                format!("row {id}")
            },
            ..MenuRow::default()
        }
    }

    /// The menus of a test, and what they tell and close.
    pub(crate) type Heard<T> = Arc<Mutex<Vec<T>>>;

    pub(crate) fn shared(choices_max: u32) -> (Arc<MenuShared>, Heard<MenuTold>, Heard<u64>) {
        let (told, closed) = (Heard::default(), Heard::default());
        let (tell, close) = (Arc::clone(&told), Arc::clone(&closed));
        let menus = MenuShared::new(
            choices_max,
            Box::new(move |one| tell.locked().push(one)),
            Box::new(move |one| close.locked().push(one)),
        );
        (Arc::new(menus), told, closed)
    }

    /// The window of the menus of the tests.
    pub(crate) fn window() -> WindowId {
        WindowId::from_raw(t3dd_base::test_support::handle_at(0))
    }

    /// Asks a menu of one action of number 7.
    pub(crate) fn ask(menus: &MenuShared) -> u64 {
        let rows = Arc::new(vec![row(7, None, MenuRowKind::Action)]);
        menus.ask(window(), [20.0, 40.0], rows, 1, false)
    }

    impl MenuShared {
        /// Returns once a call sleeps in [`MenuShared::waited`], its lock let go.
        pub(crate) fn until_awaited(&self) {
            let came = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                self.requests.locked().awaited
            });
            assert!(came, "a call waits");
        }

        /// A request the main thread never hears of: it is pending until the test closes it.
        pub(crate) fn unheard(&self) -> u64 {
            let mut requests = self.requests.locked();
            requests.last += 1;
            let request = requests.last;
            requests.kept.push_back(Kept {
                request,
                window: window(),
                state: ContextMenuState::Asked,
                rows: Some(Arc::new(vec![MenuRow {
                    greyed: true,
                    ..row(7, None, MenuRowKind::Action)
                }])),
            });
            request
        }
    }

    /// Fault seen failing: the rows of every answer kept, their pictures with them.
    #[test]
    fn a_menu_closed_keeps_its_answer_without_its_rows() {
        let (menus, _, _) = shared(8);
        let rows = Arc::new(vec![row(7, None, MenuRowKind::Action)]);
        let request = menus.ask(window(), [0.0; 2], Arc::clone(&rows), 1, false);
        assert!(menus.take_asked(|_| false).is_some());
        assert!(Arc::strong_count(&rows) > 1, "listed while it is open");
        menus.dismiss(request);
        assert_eq!(Arc::strong_count(&rows), 1);
        assert_eq!(menus.state(request), Some(ContextMenuState::Dismissed));
    }

    /// The menu of the application is asked by another thread just as a menu of the right click closes the
    /// one before: one alone stays. Fault seen failing: the menu open closed before the new one was listed,
    /// and both then opened, one after the other.
    #[test]
    fn of_two_menus_asked_at_once_one_alone_stays() {
        let ask_app = |menus: &MenuShared| {
            menus.ask_app(AppMenuAsk {
                window: window(),
                second_click_px: None,
            });
        };
        let late = Arc::new(std::sync::OnceLock::<std::sync::Weak<MenuShared>>::new());
        let other = Arc::clone(&late);
        let once = AtomicBool::new(true);
        let menus = Arc::new(MenuShared::new(
            8,
            Box::new(|_| {}),
            Box::new(move |_| {
                if once.swap(false, Ordering::Relaxed)
                    && let Some(menus) = other.get().and_then(std::sync::Weak::upgrade)
                {
                    ask_app(&menus);
                }
            }),
        ));
        assert!(late.set(Arc::downgrade(&menus)).is_ok());
        ask_app(&menus);
        assert!(menus.take_app(|_| false).is_some());
        let request = ask(&menus);
        assert!(menus.app().is_some(), "asked last");
        assert!(!menus.pending(request), "both wait");
    }

    /// A menu asked as the module stops is closed, and the main thread opens none. Faults seen failing:
    /// the menu of the right click asked for ever; that of the application opened after the stop.
    #[test]
    fn a_menu_asked_as_the_module_stops_never_opens() {
        let (menus, told, _) = shared(8);
        menus.end();
        let request = ask(&menus);
        assert_eq!(menus.state(request), Some(ContextMenuState::Dismissed));
        assert_eq!(told.locked().last(), Some(&MenuTold::Dismissed(request)));
        menus.ask_app(AppMenuAsk {
            window: window(),
            second_click_px: None,
        });
        assert!(menus.app().is_none());
        assert!(menus.take_asked(|_| false).is_none() && menus.take_app(|_| false).is_none());
    }

    #[test]
    fn one_table_makes_a_bar_or_a_menu_and_a_wrong_one_is_refused() {
        let file = row(1, None, MenuRowKind::Menu);
        let save = row(2, Some(1), MenuRowKind::Action);
        let rule = row(0, Some(1), MenuRowKind::Separator);
        let rows = [file.clone(), save.clone(), rule.clone(), rule];
        assert!(checked(&rows, 4, true).is_ok());
        assert!(checked(&rows, 4, false).is_ok());
        assert!(checked(&rows, 3, true).is_err(), "too many");
        let pictured = |side_px: u32, bytes: usize| MenuRow {
            picture: Some(MenuPicture {
                side_px,
                rgba: vec![0; bytes].into(),
            }),
            ..row(2, None, MenuRowKind::Action)
        };
        assert!(checked(&[pictured(2, 16)], 4, false).is_ok());
        let wrong: [(&str, Vec<MenuRow>, bool); 10] = [
            ("a picture of no side", vec![pictured(0, 0)], false),
            ("a picture not full", vec![pictured(2, 15)], false),
            ("empty", Vec::new(), false),
            (
                "an action at the top of a bar",
                vec![row(2, None, MenuRowKind::Action)],
                true,
            ),
            (
                "a row before its menu",
                vec![save.clone(), file.clone()],
                false,
            ),
            (
                "a row under an action",
                vec![
                    file.clone(),
                    save.clone(),
                    row(3, Some(2), MenuRowKind::Action),
                ],
                true,
            ),
            (
                "a number twice",
                vec![file.clone(), row(1, Some(1), MenuRowKind::Action)],
                true,
            ),
            (
                "no words",
                vec![MenuRow {
                    words: String::new(),
                    ..save.clone()
                }],
                false,
            ),
            (
                "the menu of the windows out of a bar",
                vec![row(1, None, MenuRowKind::WindowMenu)],
                false,
            ),
            (
                "keys on a menu",
                vec![MenuRow {
                    keys: Some("Meta+KeyS".into()),
                    ..file
                }],
                true,
            ),
        ];
        for (what, rows, bar) in wrong {
            let refused = checked(&rows, 16, bar).map_err(|error| error.code);
            assert_eq!(refused, Err(codes::ROWS_INVALID), "{what}");
        }
    }

    #[test]
    fn a_greyed_row_and_what_hangs_from_a_greyed_menu_are_never_chosen() {
        let mut rows = vec![
            row(1, None, MenuRowKind::Menu),
            row(2, Some(1), MenuRowKind::Action),
            row(3, Some(1), MenuRowKind::Tick(true)),
        ];
        rows[2].greyed = true;
        assert!(may_choose(&rows, 2));
        assert!(!may_choose(&rows, 3), "greyed");
        assert!(!may_choose(&rows, 1), "a menu");
        assert!(!may_choose(&rows, 9), "unknown");
        rows[0].greyed = true;
        assert!(!may_choose(&rows, 2), "under a greyed menu");
    }

    #[test]
    fn a_new_menu_closes_the_one_before_and_the_answers_kept_are_bounded() {
        let (menus, told, closed) = shared(4);
        let first = ask(&menus);
        assert!(
            menus
                .take_asked(|_| false)
                .is_some_and(|asked| asked.request == first)
        );
        assert_eq!(menus.state(first), Some(ContextMenuState::Open));
        let second = ask(&menus);
        assert_eq!(menus.state(first), Some(ContextMenuState::Dismissed));
        assert_eq!(*told.locked(), [MenuTold::Dismissed(first)]);
        assert_eq!(
            *closed.locked(),
            [first],
            "the one open is closed on the screen"
        );
        // Never opened: nothing to close on the screen.
        let third = ask(&menus);
        assert_eq!(*closed.locked(), [first]);
        assert_eq!(menus.state(first), None, "one answer kept");
        assert_eq!(menus.state(second), Some(ContextMenuState::Dismissed));
        assert_eq!(menus.state(third), Some(ContextMenuState::Asked));
    }

    #[test]
    fn a_menu_closed_before_it_opens_never_opens() {
        let (menus, _, _) = shared(4);
        let request = ask(&menus);
        menus.dismiss(request);
        assert!(menus.take_asked(|_| false).is_none());
        assert!(!menus.chosen(MenuFrom::Context(request), 7, MenuOrigin::Person));
        assert_eq!(menus.choices.pop(), None);
    }

    #[test]
    fn menu_choice_arrives_as_a_record() {
        let (menus, told, _) = shared(2);
        let request = ask(&menus);
        let _open = menus.take_asked(|_| false);
        assert!(menus.chosen(MenuFrom::Bar, 3, MenuOrigin::Person));
        assert!(menus.chosen(MenuFrom::Context(request), 7, MenuOrigin::Person));
        assert!(
            !menus.chosen(MenuFrom::Context(request), 7, MenuOrigin::Person),
            "one choice"
        );
        let choices = [
            MenuChoice {
                from: MenuFrom::Bar,
                row: 3,
                origin: MenuOrigin::Person,
            },
            MenuChoice {
                from: MenuFrom::Context(request),
                row: 7,
                origin: MenuOrigin::Person,
            },
        ];
        assert_eq!(*told.locked(), choices.map(MenuTold::Chosen));
        assert_eq!(
            [menus.choices.pop(), menus.choices.pop()],
            choices.map(Some),
            "in order"
        );
        assert_eq!(menus.state(request), Some(ContextMenuState::Chosen(7)));
        assert_eq!(menus.choices_lost(), 0);
        // Nobody reads them: the oldest goes, counted, the newest stays.
        for row in 1..=3 {
            assert!(menus.chosen(MenuFrom::Bar, row, MenuOrigin::Person));
        }
        assert_eq!(menus.choices.pop().map(|choice| choice.row), Some(2));
        assert_eq!(menus.choices_lost(), 1);
    }

    #[test]
    fn menu_choice_carries_its_origin() {
        let (menus, _, closed) = shared(4);
        for origin in [MenuOrigin::Person, MenuOrigin::Command] {
            let request = ask(&menus);
            let _open = menus.take_asked(|_| false);
            assert!(menus.chosen(MenuFrom::Context(request), 7, origin));
            assert_eq!(
                menus.choices.pop().map(|choice| choice.origin),
                Some(origin)
            );
            // The choice of a person closes the menu by itself; a command has it closed.
            let asked = usize::from(origin == MenuOrigin::Command);
            assert_eq!(closed.locked().len(), asked);
        }
        assert_ne!(MenuOrigin::Person.word(), MenuOrigin::Command.word());
    }

    /// Between two steps the job gives its thread back.
    #[test]
    fn a_wait_for_a_menu_is_cut_in_steps() {
        let (menus, _, _) = shared(4);
        let request = ask(&menus);
        let mut values = Values::default();
        values.os_dialog.look_every_ms = 1;
        values.menu.wait_max_ms = u32::MAX;
        let mut job = WaitJob::new(&menus, &Shared::new(1, values));
        assert!(matches!(job.waited(request, u32::MAX), WaitStep::Again));
        menus.dismiss(request);
        let over = job.waited(request, u32::MAX);
        assert!(matches!(over, WaitStep::Over(ContextMenuState::Dismissed)));
        assert!(matches!(job.waited(9, 0), WaitStep::Unknown));
    }

    #[test]
    fn a_wait_ends_with_the_menu_and_says_pending_at_its_end() {
        let (menus, _, _) = shared(4);
        let request = ask(&menus);
        assert_eq!(
            menus.waited(request, Duration::ZERO),
            Some(ContextMenuState::Asked)
        );
        assert_eq!(menus.waited(request + 1, Duration::ZERO), None);
        std::thread::scope(|scope| {
            let started = Instant::now();
            let waits = scope.spawn(|| menus.waited(request, TEST_WAIT_LIMIT));
            menus.until_awaited();
            menus.dismiss(request);
            assert_eq!(
                waits.join().ok().flatten(),
                Some(ContextMenuState::Dismissed)
            );
            assert!(
                started.elapsed() < TEST_WAIT_LIMIT,
                "told of the end, not found once its time passed"
            );
        });
    }
}

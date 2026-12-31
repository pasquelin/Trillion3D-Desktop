//! What the server of X11 says that winit does not hand on: a window the manager maximised, minimised
//! or gave back, one left on another virtual desktop, and the windows put in another order. A menu or a
//! tooltip is out of the hands of the manager (`system::FLOATING_UNMANAGED`): the engine alone hides
//! it with its window, and puts it over that window again.
//!
//! Its own connection, on its own thread, `t3dd-x11-watch`: winit reads neither the root of the
//! screen, where the order of the windows and the desktop shown are told, nor gives a way to wait for
//! one more connection. The thread sleeps in the server while nothing changes. It lives from the first
//! window to the last one, in no life of the engine: the loop of the system outlives them.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, CreateWindowAux,
    EventMask, WindowClass,
};
use x11rb::rust_connection::RustConnection;

use super::system::{Asked, WORD_BITS, keep_stacked, x11_window};
use super::{
    ProxyWaker, Windows, floating_over, managed_under, native, opening_level, winit_id, write_level,
};
use crate::backend::{LoopWaker as _, NativeWindowId, PlatformEvent};

/// Fixed (format): the name of the thread, as the list of the threads of the system gives it.
const THREAD_NAME: &str = "t3dd-x11-watch";

/// Fixed (format): the desktop of a window shown on all of them, as the manager writes it.
const EVERY_DESKTOP: u32 = u32::MAX;

/// Fixed (structure): what the main thread asks of the thread, the first word of a message to its
/// window; any other ends it.
const HOLD: u32 = 1;
/// Fixed (structure): as [`HOLD`]: the order of the windows is watched, or no longer.
const ORDER: u32 = 2;
/// Fixed (structure): as [`HOLD`]: the thread ends.
const END: u32 = 3;

/// What the thread tells the main one, by the number of the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Word {
    /// The manager maximised it, or gave it back.
    Maximized(u32, bool),
    /// The manager minimised it, or gave it back.
    Minimized(u32, bool),
    /// It was left on another desktop than the one shown, or is shown again.
    Away(u32, bool),
    /// The windows of the screen are in another order.
    Order,
}

/// What the main thread hears of the server of X11; nothing under Wayland.
pub(super) struct SystemWatch {
    waker: Arc<ProxyWaker>,
    link: Option<Link>,
    /// The server refused the connection or the system the thread: not asked again.
    refused: bool,
    /// The windows the thread was asked to watch.
    held: HashSet<winit::window::WindowId>,
    /// The menus and the tooltips put just over their windows as the person went to another program,
    /// still shown since. One asked while the person is elsewhere is not: it opens over all.
    lowered: HashSet<winit::window::WindowId>,
    /// Whether the order of the windows is watched: a menu or a tooltip is shown.
    ordered: bool,
    /// Whether that order changed since it was last looked at.
    moved: bool,
    /// What is to be told, in order.
    said: VecDeque<PlatformEvent<'static>>,
}

/// The connection of the thread, which the main thread writes to alone, and what it tells.
struct Link {
    server: Arc<RustConnection>,
    /// A window never shown, which takes what the main thread asks.
    inbox: u32,
    words: Receiver<Word>,
}

impl Link {
    /// Asks the thread `what` (`HOLD`, `ORDER`, `END`) of `of`.
    fn ask(&self, what: u32, of: u32) {
        let event = ClientMessageEvent::new(
            WORD_BITS,
            self.inbox,
            AtomEnum::CARDINAL,
            [what, of, 0, 0, 0],
        );
        // A connection that fell ended the thread too: nothing is told any more.
        let _fallen = self
            .server
            .send_event(false, self.inbox, EventMask::NO_EVENT, event)
            .map(|_| self.server.flush());
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.ask(END, 0);
    }
}

impl SystemWatch {
    pub(super) fn new(waker: Arc<ProxyWaker>) -> Self {
        Self {
            waker,
            link: None,
            refused: false,
            held: HashSet::new(),
            lowered: HashSet::new(),
            ordered: false,
            moved: false,
            said: VecDeque::new(),
        }
    }

    /// Watches what `windows` are now: those opened since, and the order of all while a menu or a
    /// tooltip is shown. Nothing without a window.
    pub(super) fn follow(&mut self, windows: &Windows) {
        self.held.retain(|id| windows.contains_key(id));
        self.lowered
            .retain(|id| windows.get(id).is_some_and(|entry| entry.shown));
        if windows.is_empty() {
            self.link = None;
            self.ordered = false;
            return;
        }
        for (id, entry) in windows.iter() {
            if !self.held.insert(*id) {
                continue;
            }
            if let Some(number) = x11_window(&entry.window)
                && !entry.floats
                && let Some(link) = self.linked()
            {
                link.ask(HOLD, number);
            }
        }
        let ordered = windows.values().any(|entry| entry.floats && entry.shown);
        if ordered != self.ordered
            && let Some(link) = &self.link
        {
            self.ordered = ordered;
            link.ask(ORDER, u32::from(ordered));
        }
    }

    /// The menus and the tooltips of `windows` were just stacked: over all (`front`), else each over its
    /// window.
    pub(super) fn stacked(&mut self, windows: &Windows, front: bool) {
        self.lowered.clear();
        if !front {
            let shown = windows
                .iter()
                .filter(|(_, entry)| entry.floats && entry.shown);
            self.lowered.extend(shown.map(|(id, _)| *id));
        }
    }

    /// The connection, made with its thread at the first window.
    fn linked(&mut self) -> Option<&Link> {
        if self.link.is_none() && !self.refused {
            self.link = started(&self.waker).ok();
            self.refused = self.link.is_none();
        }
        self.link.as_ref()
    }

    /// The next thing to tell of `windows`, whose children are over their parents or not (`front`);
    /// `follows` says whether a menu is hidden with its window left on another desktop.
    pub(super) fn next(
        &mut self,
        windows: &mut Windows,
        front: bool,
        follows: impl Fn() -> bool,
    ) -> Option<PlatformEvent<'static>> {
        loop {
            if let Some(event) = self.said.pop_front() {
                return Some(event);
            }
            match self.link.as_ref()?.words.try_recv() {
                Ok(Word::Maximized(window, maximized)) => {
                    return Some(PlatformEvent::Maximized {
                        window: NativeWindowId(u64::from(window)),
                        maximized,
                    });
                }
                Ok(Word::Minimized(window, minimized)) => {
                    let window = NativeWindowId(u64::from(window));
                    if let Some(entry) = windows.get_mut(&winit_id(window)) {
                        entry.minimized = minimized;
                    }
                    return Some(PlatformEvent::Minimized { window, minimized });
                }
                Ok(Word::Away(window, away)) => {
                    let window = winit_id(NativeWindowId(u64::from(window)));
                    put_away(windows, window, away && follows(), front, &mut self.said);
                }
                Ok(Word::Order) => self.moved = true,
                Err(_) => break,
            }
        }
        if core::mem::take(&mut self.moved) {
            let (lowered, others): (Vec<_>, Vec<_>) = floating_over(windows)
                .into_iter()
                .partition(|[window, _]| self.lowered.contains(&window.id()));
            keep_stacked(&lowered, front, true);
            keep_stacked(&others, front, false);
        }
        None
    }
}

/// Hides the menus and the tooltips over the window `under`, left on another desktop (`away`), or
/// shows them again; `said` takes what is told of each.
fn put_away(
    windows: &mut Windows,
    under: winit::window::WindowId,
    away: bool,
    front: bool,
    said: &mut VecDeque<PlatformEvent<'static>>,
) {
    let Some(entry) = windows.get_mut(&under) else {
        return;
    };
    if core::mem::replace(&mut entry.away, away) == away {
        return;
    }
    for (id, entry) in windows.iter() {
        let over = entry.shown
            && managed_under(windows, entry).is_some_and(|over| over.window.id() == under);
        if !over {
            continue;
        }
        entry.window.set_visible(!away);
        if !away {
            write_level(&entry.window, opening_level(front, true));
        }
        said.push_back(PlatformEvent::Occluded {
            window: native(*id),
            occluded: away,
            minimized: None,
        });
    }
}

/// The names of the properties read, as the server numbers them.
#[derive(Clone, Copy)]
struct Names {
    state: u32,
    wide: u32,
    high: u32,
    hidden: u32,
    desktop: u32,
    shown: u32,
}

impl Names {
    fn of(server: &RustConnection) -> Asked<Self> {
        let asked = [
            "_NET_WM_STATE",
            "_NET_WM_STATE_MAXIMIZED_HORZ",
            "_NET_WM_STATE_MAXIMIZED_VERT",
            "_NET_WM_STATE_HIDDEN",
            "_NET_WM_DESKTOP",
            "_NET_CURRENT_DESKTOP",
        ]
        .map(|name| server.intern_atom(false, name.as_bytes()));
        let [state, wide, high, hidden, desktop, shown] = asked;
        Ok(Self {
            state: state?.reply()?.atom,
            wide: wide?.reply()?.atom,
            high: high?.reply()?.atom,
            hidden: hidden?.reply()?.atom,
            desktop: desktop?.reply()?.atom,
            shown: shown?.reply()?.atom,
        })
    }
}

/// The connection made, and its thread, which wakes the loop by `waker`.
fn started(waker: &Arc<ProxyWaker>) -> Asked<Link> {
    let (server, screen) = x11rb::connect(None)?;
    let root = server
        .setup()
        .roots
        .get(screen)
        .ok_or("the server has no such screen")?
        .root;
    let inbox = server.generate_id()?;
    let (class, none) = (WindowClass::INPUT_ONLY, &CreateWindowAux::new());
    server
        .create_window(0, inbox, root, 0, 0, 1, 1, 0, class, 0, none)?
        .check()?;
    let names = Names::of(&server)?;
    let server = Arc::new(server);
    let (tell, words) = channel();
    let mut thread = Thread {
        server: Arc::clone(&server),
        root,
        inbox,
        names,
        held: HashMap::new(),
        shown: None,
        order: Order::default(),
        tell,
        waker: Arc::clone(waker),
    };
    std::thread::Builder::new()
        .name(THREAD_NAME.to_owned())
        // The connection fell, with winit's: nothing is told any more.
        .spawn(move || drop(thread.listen()))?;
    Ok(Link {
        server,
        inbox,
        words,
    })
}

/// What the thread last read of a window.
#[derive(Clone, Copy, Default)]
struct Held {
    maximized: bool,
    minimized: bool,
    desktop: Option<u32>,
    away: bool,
}

/// The thread, and what it keeps.
struct Thread {
    server: Arc<RustConnection>,
    root: u32,
    inbox: u32,
    names: Names,
    held: HashMap<u32, Held>,
    /// The desktop shown.
    shown: Option<u32>,
    order: Order,
    tell: Sender<Word>,
    waker: Arc<ProxyWaker>,
}

impl Thread {
    /// Hears the server until the main thread asks the end.
    fn listen(&mut self) -> Asked<()> {
        self.select(self.root, EventMask::PROPERTY_CHANGE)?;
        self.shown = self.words(self.root, self.names.shown).first().copied();
        loop {
            match self.server.wait_for_event()? {
                Event::ClientMessage(asked) if asked.window == self.inbox => {
                    match asked.data.as_data32() {
                        [HOLD, window, ..] => self.hold(window)?,
                        [ORDER, on, ..] => self.watch_order(on != 0)?,
                        _ => return Ok(()),
                    }
                }
                Event::PropertyNotify(changed) => self.changed(changed.window, changed.atom),
                Event::DestroyNotify(gone) if gone.event == gone.window => {
                    self.held.remove(&gone.window);
                }
                Event::ConfigureNotify(at) if at.event == self.root => {
                    if self.order.changed(at.window, at.above_sibling) {
                        self.say(Word::Order);
                    }
                }
                Event::CirculateNotify(_) => {
                    self.order = Order::default();
                    self.say(Word::Order);
                }
                _ => {}
            }
        }
    }

    /// Asks the server the events `events` of `window` on this connection alone.
    fn select(&self, window: u32, events: EventMask) -> Asked<()> {
        let events = ChangeWindowAttributesAux::new().event_mask(events);
        // A window gone meanwhile is refused: the next event says so, read as nothing.
        self.server.change_window_attributes(window, &events)?;
        Ok(self.server.flush()?)
    }

    fn hold(&mut self, window: u32) -> Asked<()> {
        self.select(
            window,
            EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY,
        )?;
        self.held.insert(window, Held::default());
        for name in [self.names.state, self.names.desktop] {
            self.changed(window, name);
        }
        Ok(())
    }

    fn watch_order(&mut self, on: bool) -> Asked<()> {
        self.order = Order::default();
        let order = if on {
            EventMask::SUBSTRUCTURE_NOTIFY
        } else {
            EventMask::NO_EVENT
        };
        self.select(self.root, EventMask::PROPERTY_CHANGE | order)?;
        if on {
            // What moved before it was watched.
            self.say(Word::Order);
        }
        Ok(())
    }

    /// The property `name` of `window` changed: read, then told when it says something new.
    fn changed(&mut self, window: u32, name: u32) {
        let Names {
            state,
            wide,
            high,
            hidden,
            desktop,
            shown,
        } = self.names;
        if window == self.root && name == shown {
            self.shown = self.words(window, name).first().copied();
            let held: Vec<u32> = self.held.keys().copied().collect();
            for window in held {
                self.tell_away(window);
            }
        } else if name == state && self.held.contains_key(&window) {
            let states = self.words(window, name);
            let maximized = [wide, high].iter().all(|side| states.contains(side));
            if let Some(held) = self.held.get_mut(&window)
                && core::mem::replace(&mut held.maximized, maximized) != maximized
            {
                self.say(Word::Maximized(window, maximized));
            }
            let minimized = states.contains(&hidden);
            if let Some(held) = self.held.get_mut(&window)
                && core::mem::replace(&mut held.minimized, minimized) != minimized
            {
                self.say(Word::Minimized(window, minimized));
            }
        } else if name == desktop && self.held.contains_key(&window) {
            let on = self.words(window, name).first().copied();
            if let Some(held) = self.held.get_mut(&window) {
                held.desktop = on;
            }
            self.tell_away(window);
        }
    }

    /// Tells whether `window` is on another desktop than the one shown, when that changed.
    fn tell_away(&mut self, window: u32) {
        let shown = self.shown;
        if let Some(held) = self.held.get_mut(&window) {
            let away = is_away(held.desktop, shown);
            if core::mem::replace(&mut held.away, away) != away {
                self.say(Word::Away(window, away));
            }
        }
    }

    /// The words of the property `name` of `window`; none for one gone, or that has it not.
    fn words(&self, window: u32, name: u32) -> Vec<u32> {
        /// Fixed (format): the most words read: the states of a window are a dozen.
        const MOST: u32 = 64;
        let read = self
            .server
            .get_property(false, window, name, AtomEnum::ANY, 0, MOST);
        read.ok()
            .and_then(|read| read.reply().ok())
            .and_then(|read| read.value32().map(Iterator::collect))
            .unwrap_or_default()
    }

    fn say(&self, word: Word) {
        // The main thread let it go: its end is asked already.
        if self.tell.send(word).is_ok() {
            self.waker.wake();
        }
    }
}

/// Whether a window of the desktop `on` is out of sight while `shown` is shown; never where the
/// manager says one of the two not.
fn is_away(on: Option<u32>, shown: Option<u32>) -> bool {
    on.zip(shown)
        .is_some_and(|(on, shown)| on != shown && on != EVERY_DESKTOP)
}

/// The window just under each window that moved or changed place, as last told: a window dragged, or
/// sized, tells its place at each step, always over the same one.
#[derive(Default)]
struct Order(HashMap<u32, u32>);

impl Order {
    /// Whether `window`, now just over `under`, may have changed the order.
    fn changed(&mut self, window: u32, under: u32) -> bool {
        if self.0.get(&window) == Some(&under) {
            return false;
        }
        // Those it left and those it joined have another neighbour too, which nothing says.
        self.0.clear();
        self.0.insert(window, under);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window dragged tells the same neighbour at each step: the order is looked at once. One put
    /// elsewhere is seen, then every other is unknown again. Fault seen failing: each step told.
    #[test]
    fn a_window_dragged_changes_the_order_once() {
        let mut order = Order::default();
        let told = [(7, 3), (7, 3), (7, 3), (7, 5), (7, 5), (4, 3), (7, 5)];
        assert_eq!(
            told.map(|(window, under)| order.changed(window, under)),
            [true, false, false, true, false, true, true]
        );
    }

    /// Fault seen failing: a window shown on every desktop said away from all of them.
    #[test]
    fn a_window_is_away_on_another_desktop_alone() {
        assert!(is_away(Some(0), Some(1)));
        assert!(!is_away(Some(1), Some(1)));
        assert!(!is_away(Some(EVERY_DESKTOP), Some(1)));
        assert!(!is_away(None, Some(1)) && !is_away(Some(1), None));
    }
}

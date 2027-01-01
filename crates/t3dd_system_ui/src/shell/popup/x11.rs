//! What a desktop of X11 says to the surfaces, asked of its server. Main thread only, no `unsafe`. Their
//! windows are made, tied to their owner and stacked by `t3dd_platform`. A session of Wayland raises no
//! surface: nothing is asked there.
//!
//! The work areas come from the manager of the windows. The property every manager writes,
//! `_NET_WORKAREA`, is one rectangle for all the screens: with several, what each bar reserves is read
//! instead, unless the manager writes one area for each screen.

use core::cell::RefCell;

use std::sync::Arc;

use t3dd_math::{PAIR_PARTS, RECT_PARTS, Rect};
use t3dd_platform::{HeaderWindow, WindowClient};
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;

use super::DesktopSystem;
use crate::state::Shared;

/// Fixed (format): X11 counts the desktop in pixels, whatever the scale of a screen.
const UNIT_PX: f64 = 1.0;

/// Fixed (format): the names of the properties read: the virtual desktop shown, the area of each, the
/// windows the manager lists, what a bar reserves with its start and its end, and without.
const NAMES: [&[u8]; 5] = [
    b"_NET_CURRENT_DESKTOP",
    b"_NET_WORKAREA",
    b"_NET_CLIENT_LIST",
    b"_NET_WM_STRUT_PARTIAL",
    b"_NET_WM_STRUT",
];

/// Fixed (format): the area of each screen, of the virtual desktop whose number follows.
const AREAS_OF_DESKTOP: &str = "_GTK_WORKAREAS_D";

/// What the server answers, or why it does not.
type Asked<T> = Result<T, Box<dyn core::error::Error>>;

/// The edge of the desktop a bar is along.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Fixed (format): the edges, in the order a bar gives what it reserves.
const EDGES: [Edge; RECT_PARTS] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];

/// What a bar reserves along one edge.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Bar {
    edge: Edge,
    area: Rect,
}

/// What the manager of the windows and the bars say of the desktop.
#[derive(Clone, PartialEq, Debug, Default)]
struct Said {
    /// The area of each screen, where the manager writes them.
    by_screen: Vec<Rect>,
    /// The one area for all the screens.
    whole: Option<Rect>,
    /// What each bar reserves.
    bars: Vec<Bar>,
}

/// The rectangle of four numbers: left, top, width, height.
fn rect_of(numbers: &[u32; RECT_PARTS]) -> Rect {
    Rect::of(numbers.map(f64::from))
}

/// What a bar reserves by `numbers`, on a desktop of `size`: how thick it is along each edge, then, where
/// it says it, where it starts and ends along each.
fn bars_of(numbers: &[u32], size: [f64; PAIR_PARTS]) -> impl Iterator<Item = Bar> {
    let [width, height] = size;
    let (thick, spans) = numbers.split_at(numbers.len().min(EDGES.len()));
    let spans = spans
        .as_chunks::<PAIR_PARTS>()
        .0
        .iter()
        .map(Some)
        .chain(core::iter::repeat(None));
    let bars = EDGES.into_iter().zip(thick).zip(spans);
    bars.filter(|((_, thick), _)| **thick > 0)
        .map(move |((edge, thick), span)| {
            let thick = f64::from(*thick);
            let along = match edge {
                Edge::Left | Edge::Right => height,
                Edge::Top | Edge::Bottom => width,
            };
            // The last pixel is said, not the one after it.
            let (start, length) = match span {
                Some([start, end]) => {
                    let start = f64::from(*start);
                    (start, f64::from(*end) + 1.0 - start)
                }
                None => (0.0, along),
            };
            let area = match edge {
                Edge::Left => [0.0, start, thick, length],
                Edge::Right => [width - thick, start, thick, length],
                Edge::Top => [start, 0.0, length, thick],
                Edge::Bottom => [start, height - thick, length, thick],
            };
            Bar {
                edge,
                area: Rect::of(area),
            }
        })
}

/// What `bar` leaves of `work`. A bar between two screens is counted from the edge of the desktop, so
/// through the whole of the screen before it: that one keeps its area.
fn cut(work: Rect, bar: &Bar) -> Rect {
    let Some(under) = work.common(&bar.area) else {
        return work;
    };
    let [mut left, mut top, mut right, mut bottom] =
        [work.left, work.top, work.right(), work.bottom()];
    match bar.edge {
        Edge::Left => left = under.right(),
        Edge::Right => right = under.left,
        Edge::Top => top = under.bottom(),
        Edge::Bottom => bottom = under.top,
    }
    let rest = Rect::of([left, top, right - left, bottom - top]);
    if rest.width > 0.0 && rest.height > 0.0 {
        rest
    } else {
        work
    }
}

/// The work area of each screen of `wholes`: that the manager writes for it; else the one of the desktop
/// when it is alone; else what the bars leave of it. None for one nothing is said of.
fn areas(wholes: &[Rect], said: &Said) -> Vec<Option<Rect>> {
    let alone = wholes.len() == 1;
    let area = |whole: &Rect| {
        let shares = said.by_screen.iter().filter_map(|area| area.common(whole));
        let surface = |area: &Rect| area.width * area.height;
        let own = shares.max_by(|first, second| surface(first).total_cmp(&surface(second)));
        if own.is_some() {
            return own;
        }
        if alone && let Some(work) = said.whole {
            return work.common(whole);
        }
        Some(said.bars.iter().fold(*whole, cut))
    };
    wholes.iter().map(area).collect()
}

/// The server of X11, asked by a connection of the surfaces.
struct Server {
    x11: RustConnection,
    root: Window,
    /// The numbers it gives to [`NAMES`].
    names: [Atom; NAMES.len()],
}

impl Server {
    fn new() -> Asked<Self> {
        let (x11, screen) = x11rb::connect(None)?;
        let root = x11.setup().roots.get(screen).ok_or("no screen")?.root;
        let asked = NAMES.map(|name| x11.intern_atom(false, name));
        let mut names = [x11rb::NONE; NAMES.len()];
        for (name, asked) in names.iter_mut().zip(asked) {
            *name = asked?.reply()?.atom;
        }
        Ok(Self { x11, root, names })
    }

    /// The numbers of the properties `names` of each of `windows`, all asked before the first is read:
    /// the server is waited for once. Empty for one a window does not have, or a window that is gone.
    fn numbers<const N: usize>(
        &self,
        windows: &[Window],
        names: [Atom; N],
    ) -> Asked<Vec<[Vec<u32>; N]>> {
        let most = u32::try_from(self.x11.maximum_request_bytes())?;
        let any = AtomEnum::ANY;
        let ask = |&window: &Window| {
            names.map(|name| self.x11.get_property(false, window, name, any, 0, most))
        };
        let asked: Vec<_> = windows.iter().map(ask).collect();
        let mut read = Vec::with_capacity(windows.len());
        for asked in asked {
            let mut numbers = [const { Vec::new() }; N];
            for (numbers, asked) in numbers.iter_mut().zip(asked) {
                if let Ok(reply) = asked?.reply() {
                    numbers.extend(reply.value32().into_iter().flatten());
                }
            }
            read.push(numbers);
        }
        Ok(read)
    }

    /// [`Self::numbers`] of the root alone.
    fn root_numbers<const N: usize>(&self, names: [Atom; N]) -> Asked<[Vec<u32>; N]> {
        let read = self.numbers(&[self.root], names)?;
        Ok(read.into_iter().next().ok_or("no answer")?)
    }

    /// What the manager and the bars say of the desktop, whose `screens` are so many.
    fn said(&self, screens: usize) -> Asked<Said> {
        let [current, work_area, clients, strut_partial, strut] = self.names;
        let [current, work_areas, clients] = self.root_numbers([current, work_area, clients])?;
        let current = current.first().copied().unwrap_or(0);
        let by_screen = self.x11.intern_atom(
            // One the manager never wrote has no number.
            true,
            format!("{AREAS_OF_DESKTOP}{current}").as_bytes(),
        )?;
        let [by_screen] = self.root_numbers([by_screen.reply()?.atom])?;
        let [by_screen, work_areas] =
            [&by_screen, &work_areas].map(|numbers| numbers.as_chunks::<RECT_PARTS>().0);
        let at = usize::try_from(current)?;
        let mut said = Said {
            by_screen: by_screen.iter().map(rect_of).collect(),
            whole: work_areas.get(at).map(rect_of),
            bars: Vec::new(),
        };
        if !said.by_screen.is_empty() || (screens == 1 && said.whole.is_some()) {
            return Ok(said);
        }
        // The size of now: the one told as the connection opened stays that of then.
        let size = self.x11.get_geometry(self.root)?.reply()?;
        let size = [size.width, size.height].map(f64::from);
        for [partial, full] in self.numbers(&clients, [strut_partial, strut])? {
            // The older property is ignored by a manager that finds the newer one.
            let numbers = if partial.is_empty() { full } else { partial };
            said.bars.extend(bars_of(&numbers, size));
        }
        Ok(said)
    }
}

/// The desktop of X11, counted in pixels.
pub(crate) struct X11Desktop {
    windows: WindowClient,
    shared: Arc<Shared>,
    /// Kept from the first reading: the work areas are read again each time a surface opens or closes.
    server: RefCell<Option<Server>>,
}

impl X11Desktop {
    pub(crate) const fn new(windows: WindowClient, shared: Arc<Shared>) -> Self {
        Self {
            windows,
            shared,
            server: RefCell::new(None),
        }
    }

    /// What the desktop says; a connection that fails is dropped, and made again the next time.
    fn said(&self, screens: usize) -> Asked<Said> {
        let mut kept = self.server.borrow_mut();
        let server = match kept.take() {
            Some(server) => server,
            None => Server::new()?,
        };
        let said = server.said(screens)?;
        *kept = Some(server);
        Ok(said)
    }
}

impl DesktopSystem for X11Desktop {
    fn unit_px(&self, _scale: f64) -> f64 {
        UNIT_PX
    }

    fn work_areas(&self, wholes: &[Rect]) -> Vec<Option<Rect>> {
        if !self.windows.floats_children() {
            return vec![None; wholes.len()];
        }
        self.said(wholes.len())
            .map_or_else(|_| vec![None; wholes.len()], |said| areas(wholes, &said))
    }

    /// Every window of the program tells its focus: without one, another program is in use. A box of the
    /// desktop is one of another program too.
    fn active(&self) -> bool {
        false
    }

    /// The portal of the settings says it, X11 or Wayland.
    fn bars_hide(&self) -> Option<bool> {
        self.shared.desktop.choices().bars_hide
    }

    /// `winit` shows it: the manager never gives the focus to a window out of its hands.
    fn show(&self, _window: &dyn HeaderWindow) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen of 1920 by 1080, then a lower one of 1280 by 1024 at its right.
    const SCREENS: [Rect; PAIR_PARTS] = [
        Rect::of([0.0, 0.0, 1920.0, 1080.0]),
        Rect::of([1920.0, 0.0, 1280.0, 1024.0]),
    ];
    const DESKTOP: [f64; PAIR_PARTS] = [3200.0, 1080.0];

    fn with_bars(bars: &[&[u32]]) -> Said {
        Said {
            whole: Some(rect_of(&[0, 0, 3200, 1080])),
            bars: bars
                .iter()
                .flat_map(|numbers| bars_of(numbers, DESKTOP))
                .collect(),
            ..Said::default()
        }
    }

    /// Faults seen failing: the one area of the desktop taken for each of two screens; the last pixel of
    /// a bar left out.
    #[test]
    fn a_bar_is_cut_from_its_own_screen() {
        let [first, second] = SCREENS;
        // 30 at the top of the first; then 96 at the bottom of the desktop, 40 of them on the second.
        let top: &[u32] = &[0, 0, 30, 0, 0, 0, 0, 0, 0, 1919, 0, 0];
        let bottom: &[u32] = &[0, 0, 0, 96, 0, 0, 0, 0, 0, 0, 1920, 3199];
        let expected = [
            Some(Rect::of([0.0, 30.0, 1920.0, 1050.0])),
            Some(Rect::of([1920.0, 0.0, 1280.0, 984.0])),
        ];
        assert_eq!(areas(&SCREENS, &with_bars(&[top, bottom])), expected);
        // Without a start and an end, a bar takes the whole edge.
        let older = areas(&SCREENS, &with_bars(&[&[0, 0, 30, 0]]));
        let under = |whole: Rect| Rect::of([whole.left, 30.0, whole.width, whole.height - 30.0]);
        assert_eq!(older, [Some(under(first)), Some(under(second))]);
        // To the last pixel of its screen, and of no other.
        let narrow = bars_of(top, DESKTOP).next().map(|bar| bar.area.right());
        assert_eq!(narrow, Some(first.right()));
    }

    /// A bar at the left of the second screen is counted through the first one. Fault seen failing: the
    /// first screen left without an area.
    #[test]
    fn a_bar_between_two_screens_leaves_the_one_before_it() {
        let [first, second] = SCREENS;
        let between: &[u32] = &[1970, 0, 0, 0, 0, 1023, 0, 0, 0, 0, 0, 0];
        let left = Rect::of([1970.0, 0.0, 1230.0, 1024.0]);
        let read = areas(&[second, first], &with_bars(&[between]));
        assert_eq!(read, [Some(left), Some(first)]);
    }

    /// Faults seen failing: the areas of the screens not read; the one of the desktop not read for a
    /// screen alone.
    #[test]
    fn what_the_manager_writes_is_taken_first() {
        let own = [
            Rect::of([0.0, 27.0, 1920.0, 1053.0]),
            Rect::of([1920.0, 0.0, 1280.0, 1024.0]),
        ];
        let mut said = with_bars(&[&[0, 0, 90, 0]]);
        // In another order than the screens.
        said.by_screen = vec![own[1], own[0]];
        assert_eq!(areas(&SCREENS, &said), own.map(Some));
        said.by_screen.clear();
        said.whole = Some(rect_of(&[0, 24, 3200, 1056]));
        let alone = Rect::of([0.0, 24.0, 1920.0, 1056.0]);
        assert_eq!(areas(&SCREENS[..1], &said), [Some(alone)]);
    }
}

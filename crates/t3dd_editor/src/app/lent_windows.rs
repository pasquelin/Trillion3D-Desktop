//! The windows of the editor in the module `window` of its host
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md).
//!
//! The editor makes its windows itself, for it outlives its engine, and **lends** them to the module:
//! it asks the module a window by its client, and where the module asks the system to make it, the
//! one already open is given ([`Lending`]). `window.list` then says every window of the editor, and
//! `window.*` reads and changes them; the editor alone closes them.
//!
//! The main window is asked by a command ([`super::engine_window`]); the others follow it
//! ([`LentWindows::follow`]), each under its parent. At rest a turn compares, and asks nothing.

use std::rc::{Rc, Weak};

use t3dd_math::PAIR_PARTS;
use t3dd_platform::{
    ChildRole, ChildWindow, DisplayKey, DisplaySource, HeaderWindow, NativeCreated, NativeWindowId,
    NativeWindows, PlatformEvent, PumpHost, WindowChange, WindowClient, WindowEdge, WindowError,
    WindowFrame, WindowHeader, WindowId, WindowKeepAlive, WindowMode, WindowPlace, WindowSpec,
};

use super::EngineWindow;
use crate::desk::{Desk, Known};

/// Fixed (format): what `window.list` calls a menu and a bubble of help, which have no title.
const MENU: &str = "menu";
/// Fixed (format): as `MENU`, for a bubble of help.
const TOOLTIP: &str = "tooltip";

/// The refusal of the editor of what is asked of its windows.
pub(super) fn refused(why: &str) -> WindowError {
    WindowError::new(
        t3dd_platform::codes::SYSTEM_REFUSED,
        t3dd_base::message!("the editor holds its windows: {why}", why = why.to_owned()),
    )
}

/// Where the lending of a window is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// Asked of the module, which has not taken it yet.
    Asked(WindowId),
    /// The module holds it.
    Held(WindowId),
    /// Refused: asked again once the module let go of a window, which may have made room.
    Refused,
}

/// A window of the editor other than the main one, as the module is told of it.
#[derive(Debug)]
struct Row {
    window: NativeWindowId,
    /// The window itself: a system may give its identity again to the next one it opens, a menu
    /// closed as another opens.
    known: Weak<Known>,
    /// What it is asked with, its title and whether it is shown as last told.
    told: WindowSpec,
    stage: Stage,
}

/// The windows of the editor lent to the module `window`.
#[derive(Debug, Default)]
pub(super) struct LentWindows {
    /// The main window of the editor, open, and whether the module holds it.
    main: Option<NativeWindowId>,
    main_lent: bool,
    /// Whether the module let go of the main window, not told yet.
    main_let_go: bool,
    /// The windows the module just took, whose focus it is still to be told.
    taken: Vec<NativeWindowId>,
    /// Whether the module let go of a window since those refused were last asked.
    ask_refused: bool,
    rows: Vec<Row>,
    /// The windows the editor hid, which the module was asked to let go of and still names: what it keeps
    /// on them with the system (the text of a bubble of help) is taken back as it does.
    leaving: Vec<NativeWindowId>,
    /// The windows a program destroyed through the module, not told yet.
    destroyed: Vec<NativeWindowId>,
}

impl LentWindows {
    /// The main window of the editor, once open: what the module is given for the request the editor
    /// makes of it.
    pub(super) fn set_main(&mut self, main: NativeWindowId) {
        self.main = Some(main);
    }

    /// Whether the module holds the main window.
    pub(super) fn main_is_lent(&self) -> bool {
        self.main_lent
    }

    /// Whether `window` is the main one, held by the module.
    pub(super) fn is_main(&self, window: NativeWindowId) -> bool {
        self.main_lent && self.main == Some(window)
    }

    /// Whether the module holds `window`.
    pub(super) fn holds(&self, window: NativeWindowId) -> bool {
        self.is_main(window) || self.held_row(window).is_some()
    }

    fn held_row(&self, window: NativeWindowId) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.window == window && matches!(row.stage, Stage::Held(_)))
    }

    /// Whether the module let go of the main window since the last call.
    pub(super) fn take_main_let_go(&mut self) -> bool {
        std::mem::take(&mut self.main_let_go)
    }

    /// The windows `desk` still holds that a program destroyed through the module since the last
    /// call: the editor closes each as by its button. None when the main window went with them (the
    /// module stops): they stay open, to be lent again.
    pub(super) fn take_destroyed(&mut self, desk: &Desk) -> Vec<NativeWindowId> {
        let mut destroyed = std::mem::take(&mut self.destroyed);
        if !self.main_lent {
            destroyed.clear();
        }
        destroyed.retain(|window| desk.known(*window).is_some());
        destroyed
    }

    /// The module served its requests: a window asked that it did not take is refused. Why, when one
    /// is.
    pub(super) fn served(&mut self) -> Option<String> {
        let mut any = false;
        for row in &mut self.rows {
            if matches!(row.stage, Stage::Asked(_)) {
                row.stage = Stage::Refused;
                any = true;
            }
        }
        any.then(|| refused("its loop did not take it").to_string())
    }

    /// Tells the module, by `client`, the windows of `desk` as they are now, the main one held under
    /// `main`: those closed, those opened, the titles, those shown or hidden. Nothing before the
    /// module holds the main window. Never waits; nothing allocated when nothing changed. Why a
    /// window was refused, when one was.
    pub(super) fn follow(
        &mut self,
        desk: &Desk,
        client: &WindowClient,
        main: Option<WindowId>,
    ) -> Option<String> {
        let main = main.filter(|_| self.main_lent)?;
        if std::mem::take(&mut self.ask_refused) {
            self.rows.retain(|row| row.stage != Stage::Refused);
        }
        let leaving = &mut self.leaving;
        self.rows.retain(|row| {
            let known = desk.known(row.window).filter(|known| row.is_of(known));
            if known.as_ref().is_some_and(|known| is_open(known)) {
                return true;
            }
            let (Stage::Asked(id) | Stage::Held(id)) = row.stage else {
                return false;
            };
            // Kept while the queue is full, which its loop reads at once.
            let busy = client
                .request_destroy(id)
                .is_err_and(|error| error.code() == t3dd_platform::codes::BUSY);
            if !busy && known.is_some() && row.stage == Stage::Held(id) {
                leaving.push(row.window);
            }
            busy
        });
        let mut why = None;
        for known in desk.windows().iter() {
            if self.main == Some(known.id()) || !is_open(known) {
                continue;
            }
            match self.rows.iter().position(|row| row.is_of(known)) {
                Some(place) => {
                    if let Some(row) = self.rows.get_mut(place) {
                        row.tell(known, client);
                    }
                }
                None => match self.ask(known, client, main) {
                    Ok(row) => self.rows.push(row),
                    Err(error) if error.code() == t3dd_platform::codes::BUSY => {}
                    Err(error) => {
                        why = Some(error.to_string());
                        self.rows.push(Row {
                            window: known.id(),
                            known: Rc::downgrade(known),
                            told: known.asked().clone(),
                            stage: Stage::Refused,
                        });
                    }
                },
            }
        }
        why
    }

    /// Asks the module `known`, over its parent when it is a child.
    fn ask(
        &self,
        known: &Rc<Known>,
        client: &WindowClient,
        main: WindowId,
    ) -> Result<Row, WindowError> {
        let child = match known.asked().placement.child {
            Some(child) => {
                let parent = known
                    .parent()
                    .ok_or_else(|| refused("no window is under it"))
                    .and_then(|parent| self.identity(parent, main))?;
                Some(ChildWindow { parent, ..child })
            }
            None => None,
        };
        let told = lent_spec(known, child);
        let id = client.request_create(&told)?;
        Ok(Row {
            window: known.id(),
            known: Rc::downgrade(known),
            told,
            stage: Stage::Asked(id),
        })
    }

    /// What the module knows `window` by, the main one by `main`.
    ///
    /// # Errors
    ///
    /// Refused with that window; `window.busy` when it is still to be asked, the queue full.
    pub(super) fn identity(
        &self,
        window: NativeWindowId,
        main: WindowId,
    ) -> Result<WindowId, WindowError> {
        if self.main == Some(window) {
            return Ok(main);
        }
        let stage = self.rows.iter().find(|row| row.window == window);
        match stage.map(|row| row.stage) {
            Some(Stage::Asked(id) | Stage::Held(id)) => Ok(id),
            Some(Stage::Refused) => Err(refused("the window under it is not lent")),
            None => Err(WindowError::new(
                t3dd_platform::codes::BUSY,
                t3dd_base::message!("the window under it is not asked yet"),
            )),
        }
    }

    /// Tells the module, by `host`, which of the windows it just took has the focus: the event of
    /// the system came before it held that window.
    pub(super) fn tell_focus(&mut self, desk: &Desk, host: &mut dyn PumpHost) {
        for window in self.taken.drain(..) {
            if let Some(known) = desk.known(window).filter(|known| known.has_focus()) {
                let focus = PlatformEvent::Focus {
                    window,
                    focused: true,
                    minimized: Some(known.is_minimized()),
                };
                let now = host.now();
                host.on_event(&focus, now);
            }
        }
    }

    /// The windows of `desk`, over those of the system `natives`, lent to the module for the length
    /// of a call.
    pub(super) fn lending<'a>(
        &'a mut self,
        desk: &'a Desk,
        natives: &'a mut dyn NativeWindows,
    ) -> Lending<'a> {
        Lending {
            natives,
            desk,
            windows: self,
        }
    }
}

impl Row {
    /// Whether it is the row of `known`, never of a window closed since that had its identity.
    fn is_of(&self, known: &Rc<Known>) -> bool {
        std::ptr::eq(Rc::as_ptr(known), self.known.as_ptr())
    }

    /// Tells the module the title of `known` and whether it is shown, when they changed. One it does
    /// not take now is told at the next turn, which comes at once.
    fn tell(&mut self, known: &Known, client: &WindowClient) {
        let Stage::Held(id) = self.stage else {
            return;
        };
        let title = title_of(known);
        if *self.told.title != *title {
            let title: Box<str> = (*title).into();
            let change = WindowChange::Title(title.clone());
            if client.request_changes(id, &[change]).is_ok() {
                self.told.title = title;
            }
        }
        let visible = known.is_visible();
        if self.told.placement.visible != visible
            && client
                .request_changes(id, &[WindowChange::Visible(visible)])
                .is_ok()
        {
            self.told.placement.visible = visible;
        }
    }
}

/// What the module calls `known`: its title, or what it is for a surface, which has none.
fn title_of(known: &Known) -> std::cell::Ref<'_, str> {
    let role = known.asked().placement.child.map(|child| child.role);
    std::cell::Ref::map(known.title(), |title| match role {
        Some(ChildRole::Menu) => MENU,
        Some(ChildRole::Tooltip) => TOOLTIP,
        Some(ChildRole::Palette) | None => title,
    })
}

/// Whether `known` is a menu or a tooltip.
fn floats(known: &Known) -> bool {
    let child = known.asked().placement.child;
    child.is_some_and(|child| child.role.floats())
}

/// Whether the person sees `known` as open: a menu and a tooltip closed keep their window, hidden, for
/// the next one.
fn is_open(known: &Known) -> bool {
    known.is_visible() || !floats(known)
}

/// What the module is asked for `known`, over `child`: as it is now, its size comprised, its header
/// left to the system, for `system_ui` serves the one of the main window alone. A menu and a tooltip
/// have no button to close them: the editor alone does.
fn lent_spec(known: &Known, child: Option<ChildWindow>) -> WindowSpec {
    let mut spec = known.asked().clone();
    spec.title = (*title_of(known)).into();
    spec.size_px = Some(known.created().size_px);
    spec.header = WindowHeader::System;
    spec.placement.child = child;
    spec.placement.visible = known.is_visible();
    spec.placement.own_close = floats(known);
    spec
}

/// The windows of the editor, lent to the module for the length of a call: its main window and those
/// it asked the module.
pub(super) struct Lending<'a> {
    natives: &'a mut dyn NativeWindows,
    desk: &'a Desk,
    windows: &'a mut LentWindows,
}

impl Lending<'_> {
    /// `id`, when the module holds that window: never the next one the system gave its identity to.
    fn held(&self, id: NativeWindowId) -> Option<NativeWindowId> {
        (self.windows.is_main(id) || self.row(id).is_some()).then_some(id)
    }

    /// The row of the window `id` the module holds, which the editor still has.
    fn row(&self, id: NativeWindowId) -> Option<&Row> {
        let row = self.windows.rows.get(self.windows.held_row(id)?)?;
        let known = self.desk.known(id)?;
        row.is_of(&known).then_some(row)
    }

    /// What the system is asked for the module to change `known`, the main window or not (`main`), by
    /// `change`: nothing for what the editor did of its own, which is known already, or was `told` to the
    /// module and changed again since; a size never under the least of the window.
    ///
    /// # Errors
    ///
    /// `window.system_refused`, with why.
    fn changes(
        known: &Known,
        (main, told): (bool, Option<&WindowSpec>),
        change: &WindowChange,
    ) -> Result<Option<WindowChange>, WindowError> {
        let placement = &known.asked().placement;
        match change {
            WindowChange::Title(title) if told.is_some_and(|told| told.title == *title) => {
                return Ok(None);
            }
            WindowChange::Visible(on) if told.is_some_and(|told| told.placement.visible == *on) => {
                return Ok(None);
            }
            WindowChange::Title(title) if **title == *title_of(known) => return Ok(None),
            WindowChange::Visible(on) if *on == known.is_visible() => return Ok(None),
            WindowChange::Title(_) => return Err(refused("it alone gives them their title")),
            WindowChange::Visible(_) => return Err(refused("it alone shows and hides them")),
            _ if floats(known) => {
                return Err(refused("a menu and a tooltip stay as it opened them"));
            }
            WindowChange::Position(_) | WindowChange::Place(_) | WindowChange::Size(_)
                if known.fills_screen() =>
            {
                return Err(refused(
                    "this one fills the screen, which gives its place and its size",
                ));
            }
            WindowChange::Size(_) | WindowChange::Minimized(_) | WindowChange::Maximized(_)
                if !placement.resizable =>
            {
                return Err(refused("this one keeps its size"));
            }
            WindowChange::Mode(WindowMode::Windowed | WindowMode::Borderless { display: None })
                if main => {}
            WindowChange::Focus
            | WindowChange::Position(_)
            | WindowChange::Place(_)
            | WindowChange::Minimized(_)
            | WindowChange::Maximized(_) => {}
            WindowChange::Size(size) => {
                return Ok(Some(WindowChange::Size(known.size_within(*size))));
            }
            _ => return Err(refused("its own commands change them")),
        }
        Ok(Some(change.clone()))
    }
}

impl NativeWindows for Lending<'_> {
    /// The main window of the editor, which it asks once open ([`super::engine_window`]), held at one
    /// place at a time; or the first window the editor asked as `spec`.
    fn create(
        &mut self,
        spec: &WindowSpec,
        _: Option<NativeWindowId>,
    ) -> Result<NativeCreated, WindowError> {
        let windows = &mut *self.windows;
        if !windows.main_lent && EngineWindow::asks_it(spec) {
            let main = windows
                .main
                .and_then(|main| self.desk.known(main))
                .ok_or_else(|| refused("its main window is not open"))?;
            windows.main_lent = true;
            windows.taken.push(main.id());
            // Its close is that of the editor, which asks what to save (`editor.app.close`).
            return Ok(NativeCreated {
                own_close: true,
                ..main.created()
            });
        }
        windows
            .rows
            .iter_mut()
            .find_map(|row| match row.stage {
                Stage::Asked(id) if row.told == *spec => {
                    let known = self.desk.known(row.window)?;
                    row.stage = Stage::Held(id);
                    windows.taken.push(row.window);
                    Some(known.created())
                }
                _ => None,
            })
            .ok_or_else(|| refused("it lends its own windows alone"))
    }

    /// Of a window with a frame, where it is, its size, the focus, the window put away; of the main
    /// one, the full screen too, which its header asks. The rest (a title, a window hidden) is the
    /// editor's own.
    fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError> {
        let id = self.held(id).ok_or_else(|| refused("this is not one"))?;
        let known = self
            .desk
            .known(id)
            .ok_or_else(|| refused("this one closes"))?;
        let told = self.row(id).map(|row| &row.told);
        match Self::changes(&known, (self.windows.is_main(id), told), change)? {
            Some(change) => self.natives.change(id, &change),
            None => Ok(()),
        }
    }

    /// The module lets go of the window, which stays open: the editor alone closes it, one a program
    /// destroyed as by its button ([`LentWindows::take_destroyed`]).
    fn destroy(&mut self, id: NativeWindowId) {
        let same = self.row(id).is_some();
        let windows = &mut *self.windows;
        windows.ask_refused = true;
        windows.leaving.retain(|leaving| *leaving != id);
        if windows.is_main(id) {
            windows.main_lent = false;
            windows.main_let_go = true;
        } else if let Some(place) = windows.held_row(id) {
            windows.rows.remove(place);
            if same {
                windows.destroyed.push(id);
            }
        }
    }

    fn keep_alive(&mut self, id: NativeWindowId) -> Option<WindowKeepAlive> {
        let id = self.held(id)?;
        self.natives.keep_alive(id)
    }

    fn display_of(&mut self, id: NativeWindowId) -> Option<DisplayKey> {
        let id = self.held(id)?;
        self.natives.display_of(id)
    }

    fn header_window(&mut self, id: NativeWindowId) -> Option<&dyn HeaderWindow> {
        let leaving = self.windows.leaving.contains(&id).then_some(id);
        let id = self.held(id).or(leaving)?;
        self.natives.header_window(id)
    }

    fn frame_of(&mut self, id: NativeWindowId) -> Option<WindowFrame> {
        let id = self.held(id)?;
        self.natives.frame_of(id)
    }

    fn place_of(&mut self, id: NativeWindowId) -> Option<WindowPlace> {
        let id = self.held(id)?;
        self.natives.place_of(id)
    }

    fn drag(&mut self, id: NativeWindowId) -> Result<(), WindowError> {
        let id = self.held(id).ok_or_else(|| refused("this is not one"))?;
        self.natives.drag(id)
    }

    fn drag_edge(&mut self, id: NativeWindowId, edge: WindowEdge) -> Result<(), WindowError> {
        let id = self.held(id).ok_or_else(|| refused("this is not one"))?;
        self.natives.drag_edge(id, edge)
    }

    fn window_menu(
        &mut self,
        id: NativeWindowId,
        at_px: [f64; PAIR_PARTS],
    ) -> Result<(), WindowError> {
        let id = self.held(id).ok_or_else(|| refused("this is not one"))?;
        self.natives.window_menu(id, at_px)
    }

    fn window_menu_on_release(&self) -> bool {
        self.natives.window_menu_on_release()
    }

    fn hear_motions(&mut self, on: bool) {
        self.natives.hear_motions(on);
    }

    fn displays(&mut self) -> &mut dyn DisplaySource {
        self.natives.displays()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, Sender, channel};

    use t3dd_base::Nanos;
    use t3dd_platform::conformance::{
        NativeLog, NativeOp, ReferenceBackend, ReferenceNatives, one_display,
    };
    use t3dd_platform::{HeaderMoment, LoopWaker, WindowBackend, WindowPlacement};

    use super::super::hosted::tests::{answered, beside_the_conductor_on};
    use super::*;
    use crate::desk::{LoopTurn, SystemWindow};
    use crate::engine_host::EngineHostLink;
    use crate::test_kit::until;

    /// Fixed (test): the title the windows are given once the module let go of them.
    const GOES_ON: &str = "goes on";

    /// What a test asks of the loop of the editor it plays.
    enum Step {
        /// The module holds the main window under this identity.
        Main(WindowId),
        Open(WindowSpec),
        Title(usize, &'static str),
        Show(usize, bool),
        Close(usize),
        /// The system gives the window the focus, before the module holds it.
        Focus(usize),
        /// The window hidden: whether the module reaches it still at the end of that turn.
        Hide(usize, Sender<bool>),
        /// A turn with nothing to tell: what it allocates, given back.
        Rest(Sender<u64>),
    }

    /// The loop of an editor that has windows and nothing else.
    struct DeskLoop {
        backend: ReferenceBackend,
        steps: Receiver<Step>,
        /// The titles of the windows a program destroyed, as the editor is asked to close them.
        asked_to_close: Sender<String>,
    }

    impl WindowBackend for DeskLoop {
        fn waker(&self) -> Arc<dyn LoopWaker> {
            self.backend.waker()
        }

        fn floats_children(&self) -> bool {
            self.backend.floats_children()
        }

        fn run(self: Box<Self>, host: &mut dyn PumpHost) -> Result<(), WindowError> {
            let Self {
                backend,
                steps,
                asked_to_close,
            } = *self;
            Box::new(backend).run(&mut DeskHost {
                host,
                desk: Desk::default(),
                windows: LentWindows::default(),
                held: Vec::new(),
                main: None,
                steps,
                asked_to_close,
            })
        }
    }

    struct DeskHost<'a> {
        host: &'a mut dyn PumpHost,
        desk: Desk,
        windows: LentWindows,
        /// The main window first.
        held: Vec<Option<SystemWindow>>,
        main: Option<WindowId>,
        steps: Receiver<Step>,
        asked_to_close: Sender<String>,
    }

    impl DeskHost<'_> {
        fn window(&self, place: usize) -> &SystemWindow {
            match self.held.get(place) {
                Some(Some(window)) => window,
                _ => panic!("the window {place} is open"),
            }
        }

        fn open(&mut self, spec: &WindowSpec, out: &mut dyn NativeWindows) {
            let over = self.held.first().and_then(Option::as_ref);
            let made = LoopTurn::lending(&self.desk, out).create(spec, over);
            match made {
                Ok(window) => self.held.push(Some(window)),
                Err(why) => panic!("{why}"),
            }
        }
    }

    impl PumpHost for DeskHost<'_> {
        fn on_event(&mut self, event: &PlatformEvent<'_>, received: Nanos) {
            self.host.on_event(event, received);
        }

        fn take_requests(&mut self, out: &mut dyn NativeWindows) {
            if self.held.is_empty() {
                self.open(&spec("main", None), out);
                let main = self.window(0).id();
                self.windows.set_main(main);
            }
            let mut lending = self.windows.lending(&self.desk, out);
            self.host.take_requests(&mut lending);
            self.windows.tell_focus(&self.desk, &mut *self.host);
            let _refused = self.windows.served();
            for window in self.windows.take_destroyed(&self.desk) {
                if let Some(known) = self.desk.known(window) {
                    let _told = self.asked_to_close.send(known.title().to_owned());
                }
            }
            let mut rest = None;
            let mut hidden = None;
            while let Ok(step) = self.steps.try_recv() {
                match step {
                    Step::Main(id) => self.main = Some(id),
                    Step::Open(spec) => self.open(&spec, out),
                    Step::Title(place, title) => self.window(place).set_title(title),
                    Step::Show(place, on) => self.window(place).set_visible(on),
                    Step::Focus(place) => self.desk.note(&PlatformEvent::Focus {
                        window: self.window(place).id(),
                        focused: true,
                        minimized: None,
                    }),
                    Step::Close(place) => {
                        if let Some(window) = self.held.get_mut(place) {
                            *window = None;
                        }
                    }
                    Step::Hide(place, told) => {
                        self.window(place).set_visible(false);
                        hidden = Some((self.window(place).id(), told));
                    }
                    Step::Rest(told) => rest = Some(told),
                }
            }
            self.desk.apply(out);
            if let Some(client) = self.host.client() {
                let mut follow = || {
                    let _why = self.windows.follow(&self.desk, &client, self.main);
                };
                follow();
                if let Some(told) = rest {
                    let counted = allocation_counter::measure(follow);
                    let _told = told.send(counted.count_total);
                }
            }
            if let Some((window, told)) = hidden {
                let mut lending = self.windows.lending(&self.desk, out);
                let _told = told.send(lending.header_window(window).is_some());
            }
        }

        fn header_moment(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: HeaderMoment) {
        }

        fn header_pointer(
            &mut self,
            _: &mut dyn NativeWindows,
            _: NativeWindowId,
            _: Option<[f64; PAIR_PARTS]>,
        ) {
        }

        fn header_pressed(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) -> bool {
            false
        }

        fn header_released(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) {}

        fn header_second(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: bool) -> bool {
            false
        }

        fn displays_notified(&mut self) {
            self.host.displays_notified();
        }

        fn next_turn_due(&self) -> Option<Nanos> {
            self.host.next_turn_due()
        }

        fn now(&self) -> Nanos {
            self.host.now()
        }

        fn leave_asked(&self) -> bool {
            self.host.leave_asked()
        }

        fn leaving(&mut self) {
            self.host.leaving();
        }

        fn exiting(&mut self, out: &mut dyn NativeWindows) {
            self.host
                .exiting(&mut self.windows.lending(&self.desk, out));
            for window in self.held.iter().flatten() {
                window.set_title(GOES_ON);
            }
            self.desk.apply(out);
            self.held.clear();
            self.desk.apply(out);
        }
    }

    /// A window titled `title`; a child of the main one when it has a `role`.
    fn spec(title: &str, role: Option<ChildRole>) -> WindowSpec {
        let floats = role.is_some_and(ChildRole::floats);
        WindowSpec {
            title: title.into(),
            size_px: Some([320, 240]),
            mode: WindowMode::Windowed,
            decorations: !floats,
            header: WindowHeader::System,
            ime: false,
            placement: WindowPlacement {
                child: role.map(|role| ChildWindow {
                    parent: WindowId::from_raw(t3dd_base::RawHandle::new(
                        0,
                        std::num::NonZeroU32::MIN,
                    )),
                    role,
                }),
                resizable: !floats,
                ..WindowPlacement::default()
            },
        }
    }

    /// What a test holds of a [`DeskLoop`].
    struct Played {
        log: NativeLog,
        waker: Arc<dyn LoopWaker>,
        steps: Sender<Step>,
        closes: Receiver<String>,
    }

    impl Played {
        fn play(&self, steps: Vec<Step>) {
            for step in steps {
                let _given = self.steps.send(step);
            }
            self.waker.wake();
        }
    }

    /// The loop of an editor on a system that gives the identity of a window closed to the next.
    fn desk_loop() -> (Box<DeskLoop>, Played) {
        let log = NativeLog::default();
        let (backend, _events, _passages) = ReferenceBackend::new(log.clone(), vec![one_display()]);
        let waker = backend.waker();
        let (send, steps) = channel();
        let (asked_to_close, closes) = channel();
        let given = Box::new(DeskLoop {
            backend: backend.reusing_ids(),
            steps,
            asked_to_close,
        });
        let played = Played {
            log,
            waker,
            steps: send,
            closes,
        };
        (given, played)
    }

    /// The titles of the windows `window.list` says open, those with the focus apart, in the order
    /// of the letters.
    fn open_and_focused(link: &mut EngineHostLink) -> (Vec<String>, Vec<String>) {
        let answer = answered(link, "window.list", "{}");
        let windows = answer["result"]["windows"].as_array();
        let mut open = Vec::new();
        let mut focused = Vec::new();
        for window in windows.into_iter().flatten() {
            if window["state"] == "open" {
                let title = window["title"].as_str().unwrap_or_default().to_owned();
                if window["focused"] == true {
                    focused.push(title.clone());
                }
                open.push(title);
            }
        }
        open.sort_unstable();
        (open, focused)
    }

    /// A window whose focus came before the module held it is listed with it; one refused, the table
    /// full, is listed once another closed. Faults posed: the focus not told → no window has it;
    /// those refused not asked again → never listed.
    #[test]
    fn a_window_has_its_focus_and_one_refused_is_asked_again() {
        let (given, played) = desk_loop();
        beside_the_conductor_on(given, &["--set=window.max=2"], move |link, main| {
            let mut comes = |titles: [&str; 2], focus: &str| {
                let mut last = (Vec::new(), Vec::new());
                let came = until(|| {
                    last = open_and_focused(link);
                    last.0 == titles && last.1 == [focus]
                });
                assert!(came, "{last:?}, expected: {titles:?}, {focus} focused");
            };
            played.play(vec![
                Step::Main(main),
                Step::Open(spec("Settings", None)),
                Step::Focus(1),
            ]);
            comes(["Settings", "editor"], "Settings");
            // No room for this one until the settings close.
            played.play(vec![
                Step::Open(spec("Colour", Some(ChildRole::Palette))),
                Step::Focus(2),
            ]);
            played.play(vec![Step::Close(1)]);
            comes(["Colour", "editor"], "Colour");
        });
    }

    /// The main window takes a place, a size never under its least, and the focus, as the others do;
    /// neither place nor size while it fills the screen; its title stays the editor's. Faults posed:
    /// the main window refused as before → no place taken; the least size forgotten → the size asked
    /// goes to the system; the full screen not read → the place is taken.
    #[test]
    fn the_main_window_takes_a_place_a_size_and_the_focus() {
        let log = NativeLog::default();
        let mut natives = ReferenceNatives::new(log.clone(), vec![one_display()]);
        let desk = Desk::default();
        let mut asked = spec("main", None);
        asked.placement.least_size_px = Some([200, 100]);
        let made = LoopTurn::lending(&desk, &mut natives).create(&asked, None);
        let window = made.unwrap_or_else(|why| panic!("{why}"));
        let main = window.id();
        let mut windows = LentWindows {
            main: Some(main),
            main_lent: true,
            ..LentWindows::default()
        };
        let mut change = |change: &WindowChange| {
            let mut lending = windows.lending(&desk, &mut natives);
            lending.change(main, change).map_err(|why| why.to_string())
        };
        let moved = WindowChange::Position([30, 40]);
        for asked in [&moved, &WindowChange::Size([10, 400]), &WindowChange::Focus] {
            assert_eq!(change(asked), Ok(()), "{asked:?}");
        }
        assert!(change(&WindowChange::Title("other".into())).is_err());
        let ops: Vec<_> = log.ops().into_iter().map(|(op, _)| op).collect();
        let changes = [
            moved.clone(),
            WindowChange::Size([200, 400]),
            WindowChange::Focus,
        ];
        let expected = changes.map(|change| NativeOp::Changed(main, change));
        assert!(ops.ends_with(&expected), "{ops:?}");
        let full = WindowChange::Mode(WindowMode::Borderless { display: None });
        assert_eq!(change(&full), Ok(()));
        desk.refresh(&mut natives);
        let mut lending = windows.lending(&desk, &mut natives);
        assert!(
            lending.change(main, &moved).is_err(),
            "the screen places it"
        );
        assert!(
            lending
                .change(main, &WindowChange::Size([300, 300]))
                .is_err()
        );
        assert!(lending.change(main, &WindowChange::Focus).is_ok());
    }

    /// A window a module asks for itself over the main one, as those of `system_ui.popup.*`, is refused
    /// at each try, and the system is asked nothing. Fault posed: any window asked is made by the system.
    #[test]
    fn a_window_the_editor_did_not_open_is_refused() {
        let log = NativeLog::default();
        let mut natives = ReferenceNatives::new(log.clone(), vec![one_display()]);
        let desk = Desk::default();
        let made = LoopTurn::lending(&desk, &mut natives).create(&spec("main", None), None);
        let window = made.unwrap_or_else(|why| panic!("{why}"));
        let main = window.id();
        let mut windows = LentWindows {
            main: Some(main),
            main_lent: true,
            ..LentWindows::default()
        };
        let before = log.ops().len();
        for role in [ChildRole::Menu, ChildRole::Tooltip] {
            let mut lending = windows.lending(&desk, &mut natives);
            assert!(lending.create(&spec("", Some(role)), Some(main)).is_err());
        }
        assert_eq!(log.ops().len(), before);
    }

    /// What the editor told the module, changed again before its loop served it, is its own: never refused
    /// nor asked of the system. A window closed whose identity the system gave to another takes nothing
    /// for it. Faults to see failing: a title the editor gave said refused to every program; the settings
    /// closed by a request made for the window before them.
    #[test]
    fn what_the_editor_told_is_its_own_and_a_window_gone_takes_nothing() {
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let desk = Desk::default();
        let made = LoopTurn::lending(&desk, &mut natives).create(&spec("one", None), None);
        let window = made.unwrap_or_else(|why| panic!("{why}"));
        let row = |known: &Rc<Known>| Row {
            window: known.id(),
            known: Rc::downgrade(known),
            told: lent_spec(known, None),
            stage: Stage::Held(WindowId::from_raw(t3dd_base::RawHandle::new(
                0,
                std::num::NonZeroU32::MIN,
            ))),
        };
        let Some(known) = desk.known(window.id()) else {
            panic!("the window is known");
        };
        let mut windows = LentWindows {
            main_lent: true,
            rows: vec![row(&known)],
            ..LentWindows::default()
        };
        window.set_title("two");
        let mut lending = windows.lending(&desk, &mut natives);
        let title = |text: &str| WindowChange::Title(text.into());
        assert!(lending.change(window.id(), &title("one")).is_ok(), "told");
        assert!(lending.change(window.id(), &title("two")).is_ok(), "known");
        assert!(lending.change(window.id(), &title("other")).is_err());
        // The row of a window gone, whose identity is that of the window open.
        windows.rows[0].known = Weak::new();
        let mut lending = windows.lending(&desk, &mut natives);
        assert!(lending.change(window.id(), &WindowChange::Focus).is_err());
        lending.destroy(window.id());
        assert!(windows.rows.is_empty());
        assert!(
            windows.take_destroyed(&desk).is_empty(),
            "not asked to close"
        );
    }

    /// The engine stops under the windows of the editor: the module lets go of them, none is closed
    /// nor asked to close, and each takes the changes of the editor still. Faults posed: a window
    /// destroyed closed by the module → closed before its change; those destroyed with the main one
    /// told to the editor → it is asked to close them.
    #[test]
    fn the_windows_of_the_editor_stay_open_once_its_engine_stopped() {
        let (given, played) = desk_loop();
        let log = played.log.clone();
        let played = beside_the_conductor_on(given, &[], move |link, main| {
            played.play(vec![
                Step::Main(main),
                Step::Open(spec("Settings", None)),
                Step::Open(spec("Colour", Some(ChildRole::Palette))),
                Step::Open(spec("", Some(ChildRole::Menu))),
            ]);
            let held = until(|| {
                let answer = answered(link, "window.list", "{}");
                let windows = answer["result"]["windows"].as_array();
                let open = windows
                    .into_iter()
                    .flatten()
                    .filter(|window| window["state"] == "open");
                open.count() == 4
            });
            assert!(held, "the module holds the four windows");
            played
        });
        let ops: Vec<_> = log.ops().into_iter().map(|(op, _)| op).collect();
        let changed = ops
            .iter()
            .take_while(|op| !matches!(op, NativeOp::Destroyed(_)))
            .filter(
                |op| matches!(op, NativeOp::Changed(_, WindowChange::Title(t)) if **t == *GOES_ON),
            )
            .count();
        assert_eq!(changed, 4, "each open after the engine: {ops:?}");
        let asked: Vec<_> = played.closes.try_iter().collect();
        assert!(asked.is_empty(), "none asked to close: {asked:?}");
    }

    /// `window.list` says every window of the editor, its menus and its palettes comprised, with their
    /// titles, whether they are shown, and says those closed no more; `window.set` moves one and never
    /// renames it, which `window.get` says with its reason; one destroyed by a program is closed by the editor, which may keep it open: it is
    /// listed again. A window opened as a menu closes, which the system gives the same identity, is
    /// another one. At rest, nothing is allocated. Faults posed: the windows not asked of the module →
    /// the main one alone listed; the title not told again → the one before listed; a window destroyed
    /// taken as closed → the editor never asked; a menu hidden out of reach at once → the text of its
    /// bubble left on it for the next menu; a window destroyed closed by the module → the window
    /// of the system gone under the editor; a row known by the identity of the system alone → the new
    /// window taken for the menu.
    #[test]
    fn the_module_window_lists_every_window_of_the_editor() {
        let (given, played) = desk_loop();
        let seen = beside_the_conductor_on(given, &[], move |link, main| {
            let play = |steps: Vec<Step>| played.play(steps);
            // The windows listed: their title, their identity, whether they are shown.
            let list = || -> Vec<(String, String, bool)> {
                let answer = answered(link, "window.list", "{}");
                let windows = answer["result"]["windows"].as_array();
                windows
                    .into_iter()
                    .flatten()
                    .filter(|window| window["state"] == "open")
                    .map(|window| {
                        (
                            window["title"].as_str().unwrap_or_default().to_owned(),
                            window["id"].as_str().unwrap_or_default().to_owned(),
                            window["visible"] == true,
                        )
                    })
                    .collect()
            };
            let lists = |titles: &[(&str, bool)]| {
                let mut last = Vec::new();
                let same = until(|| {
                    last = list();
                    let mut now: Vec<_> = last
                        .iter()
                        .map(|(title, _, shown)| (title.as_str(), *shown))
                        .collect();
                    now.sort_unstable();
                    now == titles
                });
                assert!(same, "listed: {last:?}, expected: {titles:?}");
                last
            };
            play(vec![
                Step::Main(main),
                Step::Open(spec("Settings", None)),
                Step::Open(spec("Colour", Some(ChildRole::Palette))),
                Step::Open(spec("", Some(ChildRole::Menu))),
            ]);
            lists(&[
                ("Colour", true),
                ("Settings", true),
                ("editor", true),
                (MENU, true),
            ]);
            // The menu closed keeps its window, hidden, for the next one: listed no more until then. The
            // module reaches it until it let go of it, to take back the text of its bubble of help.
            let hide = || {
                let (told, reached) = channel();
                play(vec![Step::Hide(3, told)]);
                reached.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT)
            };
            assert_eq!(hide(), Ok(true));
            lists(&[("Colour", true), ("Settings", true), ("editor", true)]);
            assert_eq!(hide(), Ok(false), "let go");
            play(vec![Step::Show(3, true)]);
            lists(&[
                ("Colour", true),
                ("Settings", true),
                ("editor", true),
                (MENU, true),
            ]);
            play(vec![
                Step::Title(1, "Preferences"),
                Step::Show(2, false),
                Step::Close(3),
            ]);
            let listed = lists(&[("Colour", false), ("Preferences", true), ("editor", true)]);
            let (told, allocated) = channel();
            play(vec![Step::Rest(told)]);
            assert_eq!(
                allocated.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT),
                Ok(0),
                "at rest"
            );
            let settings = listed
                .iter()
                .find(|(title, _, _)| title == "Preferences")
                .map(|(_, id, _)| id.clone())
                .unwrap_or_default();
            let set = format!(r#"{{"id":"{settings}","title":"other","position_px":[30,40]}}"#);
            let asked = answered(link, "window.set", &set);
            assert_eq!(asked["result"]["asked"], 2, "taken by the module: {asked}");
            let id = format!(r#"{{"id":"{settings}"}}"#);
            let mut read = serde_json::Value::Null;
            let served = until(|| {
                read = answered(link, "window.get", &id);
                read["result"]["waiting"] == false
            });
            assert!(served, "the request is served: {read}");
            let refusals = read["result"]["refused"].as_array();
            let refusals: Vec<_> = refusals.into_iter().flatten().collect();
            let [refusal] = refusals.as_slice() else {
                panic!("the title alone is refused: {read}");
            };
            assert_eq!(refusal["change"], "title");
            assert_eq!(refusal["code"], "window.system_refused");
            let why = refusal["message"].as_str().unwrap_or_default();
            assert!(why.contains("title"), "its reason: {why}");
            let destroyed = answered(link, "window.destroy", &id);
            assert_eq!(destroyed["result"]["window"]["id"], *settings);
            let closed = played
                .closes
                .recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
            assert_eq!(closed.as_deref(), Ok("Preferences"), "asked of the editor");
            let again = lists(&[("Colour", false), ("Preferences", true), ("editor", true)]);
            assert!(again.iter().all(|(_, id, _)| *id != settings), "lent anew");
            let id_of = |listed: &[(String, String, bool)], title: &str| {
                let named = listed.iter().find(|(name, _, _)| name == title);
                named.map(|(_, id, _)| id.clone())
            };
            play(vec![Step::Open(spec("", Some(ChildRole::Menu)))]);
            let with_menu = lists(&[
                ("Colour", false),
                ("Preferences", true),
                ("editor", true),
                (MENU, true),
            ]);
            // A menu has no button: refused to a program, with its reason, never asked of the editor.
            let menu = id_of(&with_menu, MENU).unwrap_or_default();
            let refused = answered(link, "window.destroy", &format!(r#"{{"id":"{menu}"}}"#));
            assert_eq!(
                refused["error"]["code"], "window.program_closes",
                "{refused}"
            );
            // Nor the main window, whose close asks what to save: it stays open, under its identity.
            let main = id_of(&with_menu, "editor").unwrap_or_default();
            let refused = answered(link, "window.destroy", &format!(r#"{{"id":"{main}"}}"#));
            assert_eq!(
                refused["error"]["code"], "window.program_closes",
                "{refused}"
            );
            // Closed, and another opened in the same turn.
            play(vec![
                Step::Close(4),
                Step::Open(spec("Help", Some(ChildRole::Palette))),
            ]);
            let with_help = lists(&[
                ("Colour", false),
                ("Help", true),
                ("Preferences", true),
                ("editor", true),
            ]);
            assert_ne!(
                id_of(&with_menu, MENU),
                id_of(&with_help, "Help"),
                "another window than the menu"
            );
            let ops = played.log.ops().into_iter().map(|(op, _)| op);
            ops.collect::<Vec<_>>()
        });
        let moved = seen
            .iter()
            .any(|op| matches!(op, NativeOp::Changed(_, WindowChange::Position([30, 40]))));
        assert!(moved, "the program moves it: {seen:?}");
        let renamed = seen.iter().any(
            |op| matches!(op, NativeOp::Changed(_, WindowChange::Title(t)) if **t == *"other"),
        );
        assert!(!renamed, "the editor alone names it");
        let destroyed = seen
            .iter()
            .filter(|op| matches!(op, NativeOp::Destroyed(_)))
            .count();
        assert_eq!(destroyed, 2, "the menus alone closed: {seen:?}");
    }
}

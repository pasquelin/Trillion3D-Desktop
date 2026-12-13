//! The part of the loop of events the self-test plays (`--self-test`, `crate::selftest`): its
//! orders given to the window, the gestures it plays as a person would with the mouse and the
//! keys, what it reads of each image, and its end. Only in a build that turns on the feature
//! `self-test`: the editor shipped holds none of it (docs/design/editeur.md, step 4b).

use super::*;
use crate::selftest::{Gesture, KeptSeen, LinePart, Next, Order, Target, WindowOrder};
use crate::ui::Look;
use winit::keyboard::NativeKey;

/// Fixed (structure): the script of the self-test: where it points away from any button and from
/// the box of the scene: these shares of the view across and down.
const AWAY_SHARE: (f64, f64) = (0.3, 0.8);

/// Fixed (structure): the script of the self-test: where it drags in the picker of a colour, from
/// and to, as shares of the content of its window across and down: within its square, at its top.
const PICKER_DRAG: ((f32, f32), (f32, f32)) = ((0.3, 0.15), (0.7, 0.3));

/// Fixed (structure): the script of the self-test: the events of a press in a list, then those of
/// its release.
const PRESS_EVENTS: usize = 2;

/// Fixed (structure): the script of the self-test: how far under the top of a control it reads
/// its colour, in pixels.
const PROBE_DOWN: i64 = 2;

/// The folders of the person the self-test gives its host (`os.user_config_dir` and its two
/// neighbours): its own, in the folder of the temporary files, so that it never reads nor writes the
/// file of the player of the person; removed when the editor ends.
pub(super) struct SelfTestFolders {
    root: std::path::PathBuf,
}

impl SelfTestFolders {
    /// Folders of its own, made.
    pub(super) fn new() -> Self {
        let root =
            std::env::temp_dir().join(format!("t3dd-editor-self-test-{}", std::process::id()));
        let _made = std::fs::create_dir_all(&root);
        Self { root }
    }

    /// The facts the host is given: the folders of the person, under this one.
    pub(super) fn facts(&self) -> Vec<String> {
        crate::engine_host::person_facts(
            crate::engine_host::PERSON_FOLDER_FACTS.map(|fact| self.root.join(fact)),
        )
    }
}

impl Drop for SelfTestFolders {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.root);
    }
}

/// How the button `hit` looks in `frame`, read from its pixels: its ground under the middle of
/// its top edge (a button drawn on no ground, as those of the status bar, always reads at rest).
fn look_in(ui: &Ui, frame: &Canvas, hit: Hit) -> Option<Look> {
    let rect = ui.rect_of(hit)?;
    let pixel = frame.pixel(rect.middle_px().0, rect.y + PROBE_DOWN)?;
    let chart = crate::theme::chart();
    Some(if pixel == chart.accent {
        Look::Pressed
    } else if pixel == chart.elevated {
        Look::Hovered
    } else {
        Look::Resting
    })
}

/// Gives `order` to the main window of `running` (to all its windows that present, for
/// [`WindowOrder::ShowAll`]: shown again, only those it hid), through the window library, as a
/// person would by hand.
fn apply(running: &mut Running, order: WindowOrder) {
    let window = &running.window;
    match order {
        WindowOrder::Resize(size) => {
            let _ = window.request_inner_size(size);
        }
        WindowOrder::Minimize(minimized) => window.set_minimized(minimized),
        WindowOrder::Show(visible) => window.set_visible(visible),
        WindowOrder::ShowAll(false) => {
            let mut hidden = std::mem::take(&mut running.hidden_together);
            hidden.clear();
            for window in running.presenting_windows() {
                if window.is_visible() != Some(false) {
                    window.set_visible(false);
                    hidden.push(window.id());
                }
            }
            running.hidden_together = hidden;
        }
        WindowOrder::ShowAll(true) => {
            for window in running.presenting_windows() {
                if running.hidden_together.contains(&window.id()) {
                    window.set_visible(true);
                }
            }
            running.hidden_together.clear();
        }
    }
}

/// Enter, as the keyboard gives it: a line of text typed by the self-test is left by it.
const ENTER: (winit::keyboard::NamedKey, winit::keyboard::KeyCode) = (
    winit::keyboard::NamedKey::Enter,
    winit::keyboard::KeyCode::Enter,
);

/// Tab, as the keyboard gives it: a box where Enter breaks a line is left by it.
const TAB: (winit::keyboard::NamedKey, winit::keyboard::KeyCode) = (
    winit::keyboard::NamedKey::Tab,
    winit::keyboard::KeyCode::Tab,
);

/// Tells the self-test what the image just composed showed (`shown`: handed over, refused, or
/// composed while the window is covered), the window at `window_size` and its layer at `extent`,
/// the view read as `fingerprint`.
pub(super) fn report_image(
    test: &mut SelfTest,
    running: &mut Running,
    shown: Option<bool>,
    (window_size, extent): (PhysicalSize<u32>, LayerExtent),
    fingerprint: Option<u64>,
) {
    match shown {
        // Handed over, or composed while the window is covered: checked all the same.
        Some(true) | None => {
            // The size the layer took, behind the one asked while the surface is lent.
            let surface = running.presenter.taken();
            let no_image_run = running.presenter.times().longest_no_image_run;
            let look = test
                .watched()
                .and_then(|action| look_in(&running.ui, &running.frame, action));
            let mut panels = [false; crate::session::PANEL_COUNT];
            for panel in PanelId::ALL {
                let editor = &running.session.editor;
                panels[panel.index()] =
                    running.zones.of(editor.kept().layout.zone(panel)).is_some()
                        && editor.open(panel);
            }
            // The bubble asked, if one is, read once: whether it says « not yet ».
            let not_yet = Label::NotYet.text(running.language);
            let tip = tip_asked(running.tip_sources()).map(|(.., tip, _)| tip.name == not_yet);
            // The line of the speed of the camera, looked for again only when it changed.
            let speed = running
                .tools
                .speed_line(running.session.editor.camera.speed(), running.language);
            test.composed(&Seen {
                kept: running.kept_seen(),
                composed: PhysicalSize::new(running.frame.width(), running.frame.height()),
                surface: PhysicalSize::new(surface.width, surface.height),
                no_image_run,
                window: window_size,
                showing: running.open(),
                entities: running.session.swarm.entities(),
                making: running.making.is_some(),
                paused: running.session.swarm.paused(),
                moving: running.session.swarm.moving(),
                steps: running.session.swarm.steps(),
                layout: running.zones.check(extent.width, extent.height),
                look,
                last: running
                    .log
                    .last()
                    .map(|line| (line.text.clone(), line.level == LogLevel::Error)),
                logged: running.log.version,
                view: fingerprint,
                panels,
                tool_moves: running.session.editor.kept().moving,
                chosen: running.session.editor.kept().chosen.map(swarm::number),
                rows: running.tree_rows.read().count(),
                settings: running.config.is_some() && running.settings_pane.is_some(),
                settings_shown: running
                    .settings_pane
                    .as_ref()
                    .is_some_and(|pane| pane.window.is_visible() != Some(false)),
                busy: running.busy_counts(),
                dialog: running.question.is_some(),
                windows: WindowKind::ALL
                    .map(|kind| running.windows.iter().any(|window| window.kind == kind)),
                modules: std::array::from_fn(|place| {
                    running
                        .session
                        .editor
                        .kept()
                        .modules
                        .get(place)
                        .copied()
                        .unwrap_or_default()
                }),
                kind: running.windows.iter().find_map(EditorWindow::kind_chosen),
                folder: running.windows.iter().find_map(EditorWindow::folder_chosen),
                language: running.language,
                opening_language: running.opening_language,
                boost_option: running
                    .session
                    .settings
                    .followed()
                    .navigation
                    .now()
                    .boost_key
                    == crate::settings::BoostKey::Alt,
                focus: running.focus,
                typed: running
                    .inputs
                    .forms
                    .iter()
                    .map(|form| match form.value(0) {
                        Some(widgets::FormValue::Text(typed)) => typed.to_owned(),
                        _ => String::new(),
                    })
                    .collect(),
                library: (
                    running.inputs.library.kind,
                    running.inputs.library.tiles.chosen,
                ),
                opened: running.surface.owner(),
                opened_passes: running.surface.passes(),
                tip: tip.is_some(),
                bubble: running.tip_surface.placed().map(|_| tip == Some(true)),
                tip_delay: running.inputs.look.tooltip_delay,
                lists: running.inputs.list_chosen,
                speed,
                model: running.inputs.model_chosen,
                category: running.inputs.shelves.shown(),
                collections: running.inputs.collections.len(),
                picking: running.picking.is_some(),
                document: (
                    running.inputs.documents.shown(),
                    running.inputs.documents.count(),
                ),
                capture: test
                    .watched_capture()
                    .and_then(|action| running.config.as_ref()?.capture_seen(action)),
                zone_sizes: Edge::ALL
                    .map(|edge| running.session.editor.kept().layout.sizes.of(edge)),
                page: running.config.as_ref().and_then(Config::page_id),
                picker: running.picker.as_ref().map(|picker| picker.owner.seen()),
                undo_steps: running.session.editor.history.depths().0,
                pointer: running.pointer_shape,
            });
        }
        Some(false) => {}
    }
}

/// The piece of the main window a click on plays `action`, for the self-test: its button, else
/// for a panel the icon of its rail, which opens it while it is closed and closes it while it is
/// open: none when the panel already stands as `action` asks.
fn button_of(running: &Running, action: Action) -> Option<Hit> {
    let ui = &running.ui;
    let button = Hit::Act(action);
    if ui.rect_of(button).is_some() {
        return Some(button);
    }
    match action {
        Action::Panel(panel, open) if running.session.editor.open(panel) != open => {
            Some(Hit::Rail(panel)).filter(|rail| ui.rect_of(*rail).is_some())
        }
        _ => None,
    }
}

/// Fixed (math): two thirds of a length.
const TWO_THIRDS: f64 = 2.0 / 3.0;

impl App {
    /// Moves the mouse to `point`, presses and releases there, and tells the self-test that the
    /// entity seen there is `entity`.
    fn click_entity_at(&mut self, point: (f64, f64), entity: EntityHandle) {
        self.click_at(point);
        self.clicked_entity(entity);
    }

    /// Tells the self-test that the entity seen where it clicked is `entity`.
    fn clicked_entity(&mut self, entity: EntityHandle) {
        if let Some(test) = self.self_test.as_mut() {
            test.clicked_entity(swarm::number(entity));
        }
    }

    /// Whether `event` is one of a person at the machine (the mouse, the keys) while the self-test
    /// runs: it plays them itself, and a person's meanwhile would change what it checks.
    pub(super) fn ignores_a_person(&self, event: &WindowEvent) -> bool {
        self.self_test.is_some()
            && matches!(
                event,
                WindowEvent::KeyboardInput { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::CursorLeft { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
            )
    }

    /// A turn of the self-test, if one runs: its order given to the window, its end, or its
    /// failure. Gives the instant it waits for, if any.
    pub(super) fn self_test_turn(
        &mut self,
        event_loop: &ActiveEventLoop,
        now: Instant,
    ) -> Option<Instant> {
        if self.self_test_passed || self.failure.is_some() {
            return None;
        }
        let (Some(test), Some(running)) = (self.self_test.as_mut(), self.running.as_mut()) else {
            return None;
        };
        match test.next(now, running.open()) {
            // Once an order is given, the test looks again at once: the loop must not wait for an
            // event that a window covered would never get.
            Next::Apply(Order::Gesture(gesture)) => {
                if let Err(reason) = self.play_as_a_person(gesture)
                    && let Some(test) = self.self_test.as_mut()
                {
                    test.report(reason);
                }
                Some(now)
            }
            Next::Apply(Order::Window(order)) => {
                apply(running, order);
                Some(now)
            }
            Next::WaitUntil(until) => Some(until),
            Next::Passed => {
                self.conclude_self_test(event_loop);
                None
            }
            Next::Failed(reason) => {
                let (step, steps) = test.progress();
                self.fail(
                    event_loop,
                    format!("self-test failed at step {} of {steps}: {reason}", step + 1),
                );
                None
            }
        }
    }

    /// Plays an order of the self-test for the mouse or the keys through the very functions the
    /// events call, with the positions and the clicks given.
    fn play_as_a_person(&mut self, gesture: Gesture) -> Result<(), String> {
        match gesture {
            Gesture::Point(target) => self.point_at(target),
            Gesture::Press => {
                self.left_button(ElementState::Pressed);
                Ok(())
            }
            Gesture::Release => {
                self.left_button(ElementState::Released);
                Ok(())
            }
            Gesture::Drag(gesture, across, down) => {
                self.point_at(Target::Away)?;
                let (button, held) = gesture.press();
                if let Some(running) = self.running.as_mut() {
                    running.modifiers = held;
                }
                self.view_button(button, ElementState::Pressed);
                let start = self.running.as_ref().and_then(|running| running.cursor);
                if let Some((x, y)) = start {
                    self.cursor_moved(Some((x + across, y + down)));
                }
                self.view_button(button, ElementState::Released);
                if let Some(running) = self.running.as_mut() {
                    running.modifiers = ModifiersState::empty();
                }
                Ok(())
            }
            Gesture::HandToView => {
                self.point_at(Target::Away)?;
                self.view_button(ViewButton::Middle, ElementState::Pressed);
                self.view_button(ViewButton::Middle, ElementState::Released);
                Ok(())
            }
            Gesture::Fly(code, true) => {
                self.point_at(Target::Away)?;
                self.view_button(ViewButton::Right, ElementState::Pressed);
                self.key(
                    &Key::Unidentified(NativeKey::Unidentified),
                    PhysicalKey::Code(code),
                    None,
                    KeysTo::Main,
                );
                Ok(())
            }
            Gesture::Fly(code, false) => {
                self.key_up(PhysicalKey::Code(code));
                self.view_button(ViewButton::Right, ElementState::Released);
                if let Some(running) = self.running.as_mut() {
                    running.modifiers = ModifiersState::empty();
                }
                Ok(())
            }
            Gesture::PressInFlight => {
                let running = self.running.as_mut().ok_or("no window")?;
                if !running.flight.flies() {
                    return Err("no flight under way".to_owned());
                }
                running.modifiers = ModifiersState::ALT;
                self.view_button(ViewButton::Left, ElementState::Pressed);
                self.view_button(ViewButton::Left, ElementState::Released);
                Ok(())
            }
            Gesture::Wheel(lines) => {
                self.point_at(Target::View)?;
                self.wheel(MouseScrollDelta::LineDelta(0.0, lines));
                Ok(())
            }
            Gesture::Click(action) => {
                self.point_at(Target::Button(action))?;
                self.left_button(ElementState::Pressed);
                let (held, button) = self.running.as_ref().map_or((None, None), |running| {
                    (running.ui.pressed, button_of(running, action))
                });
                if held.is_none() || held != button {
                    return Err(format!("{action:?} not held once pressed ({held:?} held)"));
                }
                self.left_button(ElementState::Released);
                Ok(())
            }
            Gesture::ChooseRow(rank) => {
                let row = self
                    .running
                    .as_ref()
                    .and_then(|running| running.tree_row(rank));
                let (point, entity) = row.ok_or_else(|| format!("no row {rank} in the tree"))?;
                self.click_entity_at(point, entity);
                Ok(())
            }
            Gesture::DragAxis => self.drag_axis(),
            Gesture::Stage(name, words) => {
                let running = self.running.as_mut().ok_or("no window")?;
                let config = running.config.as_mut().ok_or("no window of settings")?;
                if !config.stage(name, words) {
                    return Err(format!("no line {name} in the window of settings"));
                }
                Ok(())
            }
            Gesture::DialogButton(index) => {
                let running = self.running.as_mut().ok_or("no window")?;
                if running.question.is_none() {
                    return Err("no question open".to_owned());
                }
                running.answer_question(index == 0);
                Ok(())
            }
            Gesture::InWindow(kind, part) => {
                let running = self.running.as_mut().ok_or("no window")?;
                let index = running
                    .windows
                    .iter()
                    .position(|window| window.kind == kind)
                    .ok_or("the window is not open")?;
                running.windows[index].reveal((&running.text, &running.inputs.look), part);
                let point = running.windows[index]
                    .middle_of((&running.text, &running.inputs.look), part)
                    .ok_or("the window has no such part")?;
                let mods = widgets::Mods::default();
                running.give_window(index, widgets::Event::Move(point, mods));
                running.give_window(index, widgets::Event::Down(point, mods));
                running.give_window(index, widgets::Event::Up(point, mods));
                Ok(())
            }
            Gesture::NewCollection => {
                let running = self.running.as_mut().ok_or("no window")?;
                running.press_new_collection()
            }
            Gesture::BarMenu(place) => self.play_open(OpenGesture::BarMenu(place)),
            Gesture::BarSearch(place, words) => {
                let point = self
                    .running
                    .as_ref()
                    .and_then(|running| running.bar_part(place, widgets::BarPart::Search))
                    .map(|rect| rect.centre())
                    .ok_or_else(|| format!("no search of the bar {place} drawn"))?;
                self.type_at((Hit::Bar(place), point), (words, true), ENTER)
            }
            Gesture::Categories => self.play_open(OpenGesture::Categories),
            Gesture::Place(words) => {
                let running = self.running.as_ref().ok_or("no window")?;
                let rect = running
                    .ui
                    .rect_of(Hit::Shelves)
                    .ok_or("no panel of things to place drawn")?;
                // Its search, at the start of its bar.
                let look = &running.inputs.look;
                let point = (
                    (rect.x + crate::numbers::TWICE * look.gap + look.control) as f64,
                    (rect.y + look.gap + look.control / crate::numbers::HALVES) as f64,
                );
                self.cursor_moved(Some(point));
                self.left_button(ElementState::Pressed);
                self.left_button(ElementState::Released);
                let running = self.running.as_mut().ok_or("no window")?;
                if running.focus != Some(Hit::Shelves) {
                    return Err("the panel of things to place did not take the focus".to_owned());
                }
                let mut sign = [0_u8; crate::command::UTF8_MOST];
                for letter in words.chars() {
                    running.give_focused(widgets::Event::Text(letter.encode_utf8(&mut sign)));
                }
                let mods = widgets::Mods::default();
                running.give_focused(widgets::Event::Key(widgets::Key::Down, mods));
                self.key(
                    &Key::Named(winit::keyboard::NamedKey::Enter),
                    PhysicalKey::Code(winit::keyboard::KeyCode::Enter),
                    None,
                    KeysTo::Main,
                );
                Ok(())
            }
            Gesture::CloseWindowBySystem(kind) => {
                let running = self.running.as_mut().ok_or("no window")?;
                let index = running
                    .windows
                    .iter()
                    .position(|window| window.kind == kind)
                    .ok_or("the window is not open")?;
                running.close_window_by_system(index);
                Ok(())
            }
            Gesture::CloseSettingsBySystem => {
                let running = self.running.as_mut().ok_or("no window")?;
                if running.settings_pane.is_none() {
                    return Err("no window of settings to close".into());
                }
                running.close_settings_by_system();
                Ok(())
            }
            Gesture::Setting(name, value) => {
                let running = self.running.as_mut().ok_or("no window")?;
                running.call_setting(name.to_owned(), value.map(str::to_owned));
                Ok(())
            }
            Gesture::SystemMenu(row) => {
                // The event the system gives for a click on that row of its menus.
                let event = sysmenu::event_of(row).ok_or("no such row in the menus")?;
                let running = self.running.as_mut().ok_or("no window")?;
                running.menu_event(&event);
                Ok(())
            }
            Gesture::Field(axis, words) => self.type_into_axis(usize::from(axis), words),
            Gesture::EntityName(words) => {
                let point = self
                    .running
                    .as_ref()
                    .and_then(|running| running.ui.rect_of(Hit::EntityName))
                    .map(|rect| rect.centre())
                    .ok_or("no name of the entity drawn")?;
                self.type_at((Hit::EntityName, point), (words, true), ENTER)
            }
            Gesture::PositionLine(part) => {
                self.point_at(Target::PositionLine(part))?;
                self.left_button(ElementState::Pressed);
                self.left_button(ElementState::Released);
                Ok(())
            }
            Gesture::Colour(words) => self.type_into(Hit::Colour(0), words, true),
            Gesture::Form(place, words) => self.type_into_form(place, words),
            Gesture::LibraryTile(kind) => self.choose_in_library(kind),
            Gesture::OpenList(name) => {
                let running = self.running.as_mut().ok_or("no window")?;
                let config = running.config.as_mut().ok_or("no window of settings")?;
                let setup = (&running.text, &running.inputs.look);
                if !config.press(name, setup, &running.session) {
                    return Err(format!("no line {name} shown whole"));
                }
                if let Some(pane) = running.settings_pane.as_mut() {
                    pane.stale = true;
                }
                Ok(())
            }
            Gesture::Shortcut(action, slot, combination) => {
                let running = self.running.as_mut().ok_or("no window")?;
                let config = running.config.as_mut().ok_or("no window of settings")?;
                let setup = (&running.text, &running.inputs.look);
                if !config.press_shortcut((action, slot), setup, &running.session) {
                    return Err(format!("no shortcut of {action:?} shown whole"));
                }
                if let Some((key, mods)) = combination {
                    running.give_settings(widgets::Event::Key(key, mods));
                }
                if let Some(pane) = running.settings_pane.as_mut() {
                    pane.stale = true;
                }
                Ok(())
            }
            Gesture::DragEdge(edge, across, down) => {
                let (x, y) = self
                    .running
                    .as_ref()
                    .and_then(|running| running.ui.rect_of(Hit::Edge(edge)))
                    .map(|rect| rect.centre())
                    .ok_or_else(|| format!("no handle of the edge {edge:?} drawn"))?;
                self.cursor_moved(Some((x, y)));
                self.left_button(ElementState::Pressed);
                self.cursor_moved(Some((x + across, y + down)));
                self.left_button(ElementState::Released);
                Ok(())
            }
            Gesture::DragPicker => {
                let running = self.running.as_mut().ok_or("no window")?;
                let look = running.inputs.look;
                let picker = running.picker.as_ref().ok_or("no picker open")?;
                let (width, height) = picker.content_size(&look);
                // In the pixels of its window: its content lies under its head.
                let head = widgets::WindowHead::DIALOG.height(&look) as f32;
                let at =
                    |share: (f32, f32)| (width as f32 * share.0, head + height as f32 * share.1);
                let mods = widgets::Mods::default();
                for event in [
                    widgets::Event::Move(at(PICKER_DRAG.0), mods),
                    widgets::Event::Down(at(PICKER_DRAG.0), mods),
                    widgets::Event::Move(at(PICKER_DRAG.1), mods),
                    widgets::Event::Up(at(PICKER_DRAG.1), mods),
                ] {
                    running.give_picker(event);
                }
                Ok(())
            }
            Gesture::PickerKey(key) => {
                let running = self.running.as_mut().ok_or("no window")?;
                if running.picker.is_none() {
                    return Err("no picker open".to_owned());
                }
                running.give_picker(widgets::Event::Key(key, widgets::Mods::default()));
                Ok(())
            }
            Gesture::ClosePickerBySystem => {
                let running = self.running.as_mut().ok_or("no window")?;
                if running.picker.is_none() {
                    return Err("no picker open".to_owned());
                }
                running.close_picker();
                Ok(())
            }
            Gesture::ReplaceShortcut => {
                let running = self.running.as_mut().ok_or("no window")?;
                let config = running.config.as_mut().ok_or("no window of settings")?;
                let setup = (&running.text, &running.inputs.look);
                if !config.press_replace(setup, &running.session) {
                    return Err("no warning of a shortcut held shown".to_owned());
                }
                if let Some(pane) = running.settings_pane.as_mut() {
                    pane.stale = true;
                }
                Ok(())
            }
            Gesture::ResetShortcut(action) => {
                let running = self.running.as_mut().ok_or("no window")?;
                let config = running.config.as_mut().ok_or("no window of settings")?;
                let setup = (&running.text, &running.inputs.look);
                if !config.press_shortcut_reset(action, setup, &running.session) {
                    return Err(format!("no line of the shortcut of {action:?} shown whole"));
                }
                if let Some(pane) = running.settings_pane.as_mut() {
                    pane.stale = true;
                }
                Ok(())
            }
            Gesture::ClickTool(bar, index) => self.play_open(OpenGesture::ClickTool(bar, index)),
            Gesture::Leave => {
                let running = self.running.as_mut().ok_or("no window")?;
                running.leave();
                Ok(())
            }
            Gesture::CloseTab => self.play_open(OpenGesture::CloseTab),
            Gesture::OpenRecent(document) => self.play_open(OpenGesture::OpenRecent(document)),
            Gesture::PressAway => {
                let running = self.running.as_mut().ok_or("no window")?;
                let bounds = running.settings_bounds();
                let point = bounds.middle();
                let mods = widgets::Mods::default();
                running.give_settings(widgets::Event::Down(point, mods));
                running.give_settings(widgets::Event::Up(point, mods));
                Ok(())
            }
            Gesture::ChooseInSurface(rank)
            | Gesture::PressInSurface(rank)
            | Gesture::ReleaseInSurface(rank) => {
                let running = self.running.as_mut().ok_or("no window")?;
                let owner = running.surface.owner().ok_or("no surface open")?;
                let look = running.inputs.look;
                let size = running.surface.size();
                // The menu of the project holds rules, thinner than a line, and the list of the
                // models its search over its lines: their line is found where they lay it. A
                // plain list lays a line a pitch apart.
                let point = match owner {
                    Owner::Project => {
                        let lines = shell::project_lines(running.language, &running.project.name);
                        let row = running
                            .inputs
                            .project_menu
                            .line_rect(&look, &widgets::Entries(&lines), (size, rank))
                            .ok_or_else(|| format!("no line {rank} in the menu of the project"))?;
                        row.middle()
                    }
                    Owner::Model => {
                        let row = running
                            .inputs
                            .model
                            .line_rect(&look, &panels::SampleModels, (size, rank))
                            .ok_or_else(|| format!("no line {rank} in the list of the models"))?;
                        row.middle()
                    }
                    _ => {
                        let rank = i64::try_from(rank).unwrap_or_default();
                        (
                            (size.0 / crate::numbers::HALVES) as f32,
                            (look.menu_padding
                                + rank * (look.control + look.menu_gap)
                                + look.control / crate::numbers::HALVES)
                                as f32,
                        )
                    }
                };
                let mods = widgets::Mods::default();
                // A click: the press (a move, then down), then its release.
                let click = [
                    widgets::Event::Move(point, mods),
                    widgets::Event::Down(point, mods),
                    widgets::Event::Up(point, mods),
                ];
                let events = match gesture {
                    Gesture::PressInSurface(_) => &click[..PRESS_EVENTS],
                    Gesture::ReleaseInSurface(_) => &click[PRESS_EVENTS..],
                    _ => &click[..],
                };
                for event in events {
                    running.give_surface(widgets::Level::List, *event);
                }
                Ok(())
            }
            Gesture::HistoryBack => {
                let running = self.running.as_ref().ok_or("no window")?;
                let (done, _) = running.session.editor.history.depths();
                let row = done
                    .checked_sub(1)
                    .and_then(|row| u32::try_from(row).ok())
                    .ok_or("no step of the history to go back to")?;
                self.play_open(OpenGesture::ClickPiece(Hit::Act(Action::HistoryGo(row))))
            }
            Gesture::ClickPiece(hit) => self.play_open(OpenGesture::ClickPiece(hit)),
            Gesture::Swatch => self.play_open(OpenGesture::Swatch),
            Gesture::ChooseNearest => {
                let entity = self.choose_nearest()?;
                self.clicked_entity(entity);
                Ok(())
            }
            Gesture::Key(code, command_held) => {
                if let Some(running) = self.running.as_mut() {
                    running.modifiers = if command_held {
                        ModifiersState::SUPER
                    } else {
                        ModifiersState::empty()
                    };
                }
                // Escape, the arrows up and down and the letters are read by their meaning, as a
                // control reads them (the letter of a key of letter, in its small case, as a
                // keyboard of the Latin alphabet types it); the others by their place.
                let named = format!("{code:?}");
                let letter = named
                    .strip_prefix("Key")
                    .filter(|letter| letter.len() == 1)
                    .map(str::to_lowercase);
                let logical = match (code, letter) {
                    (_, Some(letter)) => Key::Character(letter.into()),
                    (winit::keyboard::KeyCode::Escape, None) => {
                        Key::Named(winit::keyboard::NamedKey::Escape)
                    }
                    (winit::keyboard::KeyCode::ArrowDown, None) => {
                        Key::Named(winit::keyboard::NamedKey::ArrowDown)
                    }
                    (winit::keyboard::KeyCode::ArrowUp, None) => {
                        Key::Named(winit::keyboard::NamedKey::ArrowUp)
                    }
                    (winit::keyboard::KeyCode::Tab, None) => {
                        Key::Named(winit::keyboard::NamedKey::Tab)
                    }
                    _ => Key::Unidentified(NativeKey::Unidentified),
                };
                // The question open is the system's alert, which takes the keys alone: Enter plays
                // its first button, the one that keeps (as the system does); any other key does
                // nothing to it here (the system gives Escape to a button named « Cancel » only).
                let to_question = self
                    .running
                    .as_ref()
                    .is_some_and(|running| running.question.is_some());
                if to_question {
                    let running = self.running.as_mut().ok_or("no window")?;
                    if code == winit::keyboard::KeyCode::Enter {
                        running.answer_question(false);
                    }
                    running.modifiers = ModifiersState::empty();
                    return Ok(());
                }
                // The window of settings, open, is the one the system gave the keys when it
                // opened: a key of the test goes to it then.
                let to = match self.running.as_ref() {
                    Some(running) if running.settings_pane.is_some() => KeysTo::Settings,
                    _ => KeysTo::Main,
                };
                self.key(&logical, PhysicalKey::Code(code), None, to);
                if let Some(running) = self.running.as_mut() {
                    running.modifiers = ModifiersState::empty();
                }
                Ok(())
            }
        }
    }

    /// Moves the mouse to `target`, as the event of a move would; checks the piece under it.
    fn point_at(&mut self, target: Target) -> Result<(), String> {
        let Some(running) = self.running.as_ref() else {
            return Ok(());
        };
        let point = match target {
            Target::Button(action) => button_of(running, action)
                .and_then(|hit| running.ui.rect_of(hit))
                .map(|rect| rect.centre())
                .ok_or_else(|| format!("no button plays {action:?}"))?,
            Target::View => running.zones.view.centre(),
            Target::Over(hit) => running
                .ui
                .rect_of(hit)
                .map(|rect| rect.centre())
                .ok_or_else(|| format!("no {hit:?} drawn"))?,
            Target::Inert => running
                .ui
                .first_inert()
                .map(|rect| rect.centre())
                .ok_or("no control the engine has not yet drawn")?,
            Target::PositionLine(part) => running
                .position_part(part)
                .ok_or("no line of the position drawn")?,
            // Off the middle, where the box of the scene and its axes are: on the floor.
            Target::Away => {
                let view = running.zones.view;
                (
                    view.x as f64 + view.w as f64 * AWAY_SHARE.0,
                    view.y as f64 + view.h as f64 * AWAY_SHARE.1,
                )
            }
        };
        self.cursor_moved(Some(point));
        let (hovered, button) = self.running.as_ref().map_or((None, None), |running| {
            let button = match target {
                Target::Button(action) => button_of(running, action),
                _ => None,
            };
            (running.ui.hovered, button)
        });
        match target {
            Target::Button(action) if hovered.is_none() || hovered != button => {
                Err(format!("{action:?} not under the mouse ({hovered:?} is)"))
            }
            _ => Ok(()),
        }
    }

    /// Clicks the control `hit`, chooses all its words when `replace`, types `words` (sign by
    /// sign, as the keyboard gives them), then presses Enter: as a person would.
    fn type_into(&mut self, hit: Hit, words: &str, replace: bool) -> Result<(), String> {
        let point = self
            .running
            .as_ref()
            .and_then(|running| running.ui.rect_of(hit))
            .map(|rect| rect.centre())
            .ok_or_else(|| format!("no control {hit:?} drawn"))?;
        self.type_at((hit, point), (words, replace), ENTER)
    }

    /// Clicks the value of the axis `axis` of the position of the entity chosen, chooses all its
    /// words, types `words`, then presses Enter: as a person would.
    fn type_into_axis(&mut self, axis: usize, words: &str) -> Result<(), String> {
        let hit = Hit::Vector(panels::VECTOR_POSITION);
        let point = self
            .running
            .as_ref()
            .and_then(|running| {
                let look = &running.inputs.look;
                let line = panels::vector_line(look, running.ui.rect_of(hit)?);
                let field = running
                    .inputs
                    .vectors
                    .get(usize::from(panels::VECTOR_POSITION))?;
                Some(field.axis_in_line(look, &line, axis).centre())
            })
            .ok_or("no position drawn")?;
        self.type_at((hit, point), (words, true), ENTER)
    }

    /// Clicks the control of the first field of the form of place `place` where the form lays
    /// it, types `words`, then leaves it by Tab (Enter would break a line in a prompt): as a
    /// person would.
    fn type_into_form(&mut self, place: u8, words: &str) -> Result<(), String> {
        let hit = Hit::Form(place);
        let point = self
            .running
            .as_ref()
            .and_then(|running| {
                let rect = running.ui.rect_of(hit)?;
                let place = (place, running.language);
                let control =
                    panels::form_control(&running.inputs, &running.text, place, (rect, 0))?;
                Some(control.centre())
            })
            .ok_or_else(|| format!("no form {place} drawn"))?;
        self.type_at((hit, point), (words, false), TAB)
    }

    /// Clicks the first kind of the library, walks down to the kind of place `kind` with the
    /// arrow, then clicks the first template shown: as a person would.
    fn choose_in_library(&mut self, kind: usize) -> Result<(), String> {
        let first_kind = self.running.as_ref().and_then(|running| {
            let rect = running
                .ui
                .rect_of(Hit::LibraryKinds(crate::ui::LibraryPlace::Band))?;
            let look = &running.inputs.look;
            Some((
                rect.centre().0,
                (rect.y + look.nav.1 + look.control / crate::numbers::HALVES) as f64,
            ))
        });
        let first_kind = first_kind.ok_or("no list of the kinds of the library drawn")?;
        self.cursor_moved(Some(first_kind));
        self.left_button(ElementState::Pressed);
        self.left_button(ElementState::Released);
        let Some(running) = self.running.as_mut() else {
            return Ok(());
        };
        for _ in 0..kind {
            running.give_focused(widgets::Event::Key(
                widgets::Key::Down,
                widgets::Mods::default(),
            ));
        }
        running.paint_layer()?;
        let tile = running
            .ui
            .rect_of(Hit::LibraryTiles(crate::ui::LibraryPlace::Band))
            .map(|rect| {
                let side = crate::theme::px(crate::theme::chart().library_tile, running.scale());
                widgets::Tiles::place(
                    &running.text,
                    &running.inputs.look,
                    (rect, 0),
                    widgets::TileLay::Grid(side),
                    0,
                )
                .centre()
            })
            .ok_or("no templates of the library drawn")?;
        self.cursor_moved(Some(tile));
        self.left_button(ElementState::Pressed);
        self.left_button(ElementState::Released);
        Ok(())
    }

    /// Clicks the control `hit` at `point`, chooses all its words when `replace`, types `words`,
    /// then presses `leave` ([`ENTER`], or [`TAB`] out of a box where Enter breaks a line).
    fn type_at(
        &mut self,
        (hit, point): (Hit, (f64, f64)),
        (words, replace): (&str, bool),
        leave: (winit::keyboard::NamedKey, winit::keyboard::KeyCode),
    ) -> Result<(), String> {
        self.cursor_moved(Some(point));
        self.left_button(ElementState::Pressed);
        self.left_button(ElementState::Released);
        let Some(running) = self.running.as_mut() else {
            return Ok(());
        };
        if running.focus != Some(hit) {
            return Err(format!("{hit:?} did not take the focus"));
        }
        let command = widgets::Mods::NONE.with_command(true);
        if replace {
            running.give_focused(widgets::Event::Key(widgets::Key::Letter('a'), command));
            running.give_focused(widgets::Event::Key(
                widgets::Key::Backspace,
                widgets::Mods::default(),
            ));
        }
        let mut sign = [0_u8; crate::command::UTF8_MOST];
        for letter in words.chars() {
            running.give_focused(widgets::Event::Text(letter.encode_utf8(&mut sign)));
        }
        self.key(
            &Key::Named(leave.0),
            PhysicalKey::Code(leave.1),
            None,
            KeysTo::Main,
        );
        Ok(())
    }

    /// Presses on the axis x of the entity chosen, two thirds along it, drags along it by half
    /// its length on the screen, releases.
    fn drag_axis(&mut self) -> Result<(), String> {
        let handles = self.running.as_mut().and_then(|running| {
            let values = running
                .session
                .swarm
                .read(running.session.editor.kept().chosen?)?;
            space::Scene::new(&running.session.editor.camera, running.zones.view, None)
                .axis_handles((values.position.at, values.extent.half))
        });
        let Some((centre, [Some([end, ..]), ..])) = handles else {
            return Err("no axis x of an entity chosen in the view".to_owned());
        };
        let along = (end.0 - centre.0, end.1 - centre.1);
        let start = (
            centre.0 + along.0 * TWO_THIRDS,
            centre.1 + along.1 * TWO_THIRDS,
        );
        self.cursor_moved(Some(start));
        self.left_button(ElementState::Pressed);
        if !self
            .running
            .as_ref()
            .is_some_and(|running| matches!(running.drag, Some(Drag::Axis { .. })))
        {
            return Err("the axis x was not taken".to_owned());
        }
        self.cursor_moved(Some((
            start.0 + along.0 * crate::numbers::HALF_WIDE,
            start.1 + along.1 * crate::numbers::HALF_WIDE,
        )));
        self.left_button(ElementState::Released);
        Ok(())
    }

    pub(super) fn conclude_self_test(&mut self, event_loop: &ActiveEventLoop) {
        if self.self_test_passed || self.failure.is_some() {
            return;
        }
        let (Some(test), Some(running)) = (self.self_test.as_ref(), self.running.as_ref()) else {
            return;
        };
        let size = PhysicalSize::new(running.frame.width(), running.frame.height());
        match test.check_end(size) {
            Ok(()) => {
                let (_, steps) = test.progress();
                let busy = test.busy();
                println!(
                    "t3dd-editor: self-test passed: {steps} steps, {} sizes shown and checked \
                     image by image, minimized and restored, hidden and shown, the swarm made and \
                     undone, the panels opened and closed by their rails, a button held and \
                     released off it doing nothing, a box made, undone (a second undo refused), made and removed, an \
                     entity chosen by the tree and by the view, the camera turned, brought closer \
                     and put back, the box moved along an axis, coloured, and moved by typing in \
                     the field of its position, each undone, the tree searched, the window of settings opened by Cmd+, and by the gear and closed, every window \
                     hidden and shown again at once as the screen put to sleep and woken, every command \
                     through the registry; back to {}x{} pixels, closed by Cmd+Q; the queue busy: {} \
                     submissions sent again, {} images put off, at most {} sent again for one image, \
                     {} images of the screen let go",
                    test.sizes_reached(),
                    test.start_size().width,
                    test.start_size().height,
                    busy.retries,
                    busy.put_off,
                    busy.longest_run,
                    busy.let_go,
                );
                self.self_test_passed = true;
                event_loop.exit();
            }
            Err(reason) => self.fail(event_loop, format!("self-test: {reason}")),
        }
    }
}

impl Running {
    /// The windows of the system that present while they show, the floating ones left out: the
    /// main one and [`Self::presenting_panes`].
    fn presenting_windows(&self) -> impl Iterator<Item = &Window> {
        std::iter::once(&self.window).chain(self.presenting_panes().map(|pane| &pane.window))
    }

    /// Presses the « + » at the end of the line of the collections, where the line lays it: a
    /// collection is made (the self-test).
    fn press_new_collection(&mut self) -> Result<(), String> {
        let rect = self
            .ui
            .rect_of(Hit::Folders)
            .ok_or("no tree of the folders")?;
        let branches = self.folder_branches();
        let index = panels::FOLDER_COLLECTIONS;
        let line = self.inputs.folders.row_rect(
            &self.inputs.look,
            rect,
            (widgets::Branches::count(&branches), index),
        );
        let plus = widgets::TreeRow::parts(
            &self.inputs.look,
            line,
            (
                &widgets::Branches::row(&branches, index),
                widgets::Branches::action(&branches, index),
            ),
        )
        .action
        .ok_or("the line of the collections has no « + »")?;
        let point = plus.middle();
        let mods = widgets::Mods::default();
        self.focus = Some(Hit::Folders);
        for event in [
            widgets::Event::Move(point, mods),
            widgets::Event::Down(point, mods),
            widgets::Event::Up(point, mods),
        ] {
            self.give_focused(event);
        }
        Ok(())
    }

    /// What the self-test answers itself, while it runs: the question asked (it cannot press the
    /// system's alert), the box of files asked; and the box of the folder of a project asked,
    /// never shown. In the order the loop shows them ([`App::about_to_wait`]).
    pub(super) fn asks_to_the_test(&mut self) {
        if let Some((_, asker)) = self.asked.take() {
            self.question = Some(Open::Test);
            self.asker = asker;
        }
        if std::mem::take(&mut self.file_asked) {
            self.picking = Some(Picking::Test);
        }
        if self.project_box_due() {
            self.project_asked = false;
        }
    }

    /// What the essay of the calls log reads at this image of the self-test ([`KeptSeen`]): what
    /// is kept and the edits of the world compared to the image before, the calls applied and the
    /// gestures put back since; counted afresh from here.
    fn kept_seen(&mut self) -> KeptSeen {
        let now = (
            self.session.editor.kept().clone(),
            self.session.swarm.changes(),
        );
        let moved = self
            .kept_before
            .as_ref()
            .is_some_and(|before| *before != now);
        let seen = KeptSeen {
            moved,
            calls: std::mem::take(&mut self.calls_since),
            given_back: std::mem::take(&mut self.given_back),
            world_made: std::mem::take(&mut self.world_made),
        };
        self.kept_before = Some(now);
        seen
    }

    /// The middle of the part `part` of the line of the position, where it is drawn. For the
    /// self-test.
    fn position_part(&self, part: LinePart) -> Option<(f64, f64)> {
        let look = &self.inputs.look;
        let block = self.ui.rect_of(Hit::Vector(panels::VECTOR_POSITION))?;
        let line = panels::vector_line(look, block);
        let last = look.line_actions - 1;
        let rect = match part {
            LinePart::Name => line.label,
            LinePart::Reset => line.action(look, last),
            LinePart::Hold(axis) => line
                .below(look, i64::try_from(axis).ok()? + 1)
                .action(look, last - 1),
        };
        Some(rect.centre())
    }

    /// The layer just painted by parts, against the same layer painted whole: an error naming the
    /// first pixel that differs. The layer painted whole is kept. For the self-test only: it paints
    /// the layer twice, and allocates a layer more.
    pub(super) fn parts_paint_as_whole(&mut self) -> Result<(), String> {
        let by_parts = std::mem::take(&mut self.layer);
        // What the parts painted is what the image takes: the second painting does not change it.
        let painted = self.painted;
        self.layer_stale = true;
        self.paint_layer()?;
        self.painted = painted;
        let width = by_parts.width().max(1) as usize;
        match by_parts
            .pixels()
            .iter()
            .zip(self.layer.pixels())
            .position(|(part, whole)| part != whole)
        {
            None if by_parts.pixels().len() == self.layer.pixels().len() => Ok(()),
            at => Err(format!(
                "self-test: the layer painted by parts differs from the layer painted whole, at \
                 pixel {:?}",
                at.map(|at| (at % width, at / width))
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_controls::widgets::test_kit::canvas as test_canvas;

    /// The frame of the editor at its opening (its rails and its status bar) painted at 2 pixels
    /// a point with `hovered` and `pressed` under the pointer, as the self-test reads it: the look
    /// the probe of the self-test reads of `hit`.
    fn probed(hit: Hit, (hovered, pressed): (bool, bool)) -> Option<Look> {
        let scale = 2.0;
        let editor = crate::session::Editor::new(crate::history::DEPTH);
        let size = ((1440.0 * scale) as u32, (900.0 * scale) as u32);
        let zones = editor::arrange(size, scale, &editor, crate::editor::Sizes::opening());
        let text = crate::test_kit::text(scale);
        let mut canvas = test_canvas(size.0, size.1);
        let mut ui = Ui::new();
        ui.hovered = hovered.then_some(hit);
        ui.pressed = pressed.then_some(hit);
        let mut inputs = Inputs::new();
        inputs.look = crate::test_kit::look(scale);
        let state = FrameState {
            editor: &editor,
            project: "sample-project",
            scene: "Main",
            counts: "",
        };
        let mut paint = Paint {
            canvas: &mut canvas,
            text: &text,
            scale,
            language: Language::French,
            ui: &mut ui,
            inputs: &mut inputs,
        };
        shell::rails(
            &mut paint,
            (zones.left_rail, zones.right_rail),
            &editor,
            None,
        );
        shell::status(&mut paint, zones.status, &state);
        look_in(&ui, &canvas, hit)
    }

    /// The probe of the self-test reads the look a button of a rail is drawn in: at rest,
    /// pointed at, held.
    #[test]
    fn the_probe_of_the_self_test_reads_the_look_a_button_of_a_rail_is_drawn_in() {
        let log = Hit::Rail(PanelId::Log);
        assert_eq!(probed(log, (false, false)), Some(Look::Resting));
        assert_eq!(probed(log, (true, false)), Some(Look::Hovered));
        assert_eq!(probed(log, (true, true)), Some(Look::Pressed));
        // The button of the log of the status bar shows its state by its ink alone, as the web
        // editor's: no ground the probe could read.
        let status = Hit::Act(Action::Panel(PanelId::Log, true));
        assert_eq!(probed(status, (true, false)), Some(Look::Resting));
    }
}

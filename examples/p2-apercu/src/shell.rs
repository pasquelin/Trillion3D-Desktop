//! The frame of the editor around its panels (`docs/references/trillion3d-interface.md` §1.3,
//! §7.1): the header (the mark, then at its end the readout of the engine, the project, the
//! scene and the settings), the two rails of icons, the status bar, and the table of the menus.
//! The menus are never drawn in the window: the table feeds the menus of the system
//! (`sysmenu.rs`), and each of their rows plays a command of the registry.

use crate::canvas::Pixel;
use crate::command::{self, Action};
use crate::icons::Icon;
use crate::labels::{Label, Language};
use crate::session::{Editor, PanelId, WindowKind};
use crate::text::Style;
use crate::theme;
use crate::ui::{Hit, Paint, Rect, Tool};
use crate::widgets::WindowHead;
use crate::widgets::{MenuEntry, MenuItem, ToolHost};

/// A row of a menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Row {
    /// Plays an action.
    Act(Action),
    /// Opens or closes a panel; ticked while open.
    Panel(PanelId),
    /// The window fills the screen, or not; ticked while it does.
    Fullscreen,
    /// The tool that chooses, or the one that moves; ticked while armed.
    Tool(bool),
    /// The world paused or playing; ticked while paused.
    Pause,
    /// The window of settings opened on the page of the shortcuts.
    Shortcuts,
    /// The system's box to choose files to import.
    Import,
    /// The system's box to choose where to save the scene.
    SaveAs,
    /// Not in the engine yet: dim, it does nothing.
    Inert(Label),
    /// The heading of a group of rows: dim, never played.
    Heading(Label),
    /// A rule between two groups.
    Separator,
}

/// The menus, in the order of the bar (§7.1): their titles and their rows.
pub(crate) const MENUS: [(Label, &[Row]); 7] = [
    (
        Label::MenuFile,
        &[
            Row::Act(Action::Window(WindowKind::NewDocument, true)),
            Row::Inert(Label::OpenProject),
            Row::Separator,
            Row::Inert(Label::Save),
            Row::SaveAs,
            Row::Import,
            Row::Inert(Label::ExportGame),
            Row::Separator,
            Row::Act(Action::Settings(true)),
            Row::Separator,
            Row::Act(Action::Quit),
        ],
    ),
    (
        Label::MenuEdit,
        &[
            Row::Act(Action::Undo),
            Row::Act(Action::Redo),
            Row::Separator,
            Row::Act(Action::Remove),
            Row::Act(Action::ChooseNone),
            Row::Separator,
            Row::Act(Action::Window(WindowKind::Modules, true)),
        ],
    ),
    // As the editor of the style: a heading per family, then what it places; what the engine
    // does not place yet is greyed.
    (
        Label::MenuActor,
        &[
            Row::Heading(Label::GroupShapes),
            Row::Act(Action::CreateBox),
            Row::Inert(Label::PlaceSphere),
            Row::Inert(Label::PlaceCylinder),
            Row::Inert(Label::PlaceCone),
            Row::Inert(Label::PlaceTorus),
            Row::Inert(Label::PlacePlane),
            Row::Inert(Label::PlaceShapeCapsule),
            Row::Heading(Label::GroupLights),
            Row::Inert(Label::PlaceSun),
            Row::Inert(Label::PlacePoint),
            Row::Inert(Label::PlaceSpot),
            Row::Inert(Label::LightRect),
            Row::Inert(Label::LightAmbient),
            Row::Inert(Label::LightSky),
            Row::Heading(Label::GroupGameplay),
            Row::Inert(Label::PlaceStart),
            Row::Inert(Label::PlaceTrigger),
            Row::Inert(Label::PlaceCamera),
            Row::Inert(Label::PlaceGroup),
            Row::Heading(Label::GroupVisualEffects),
            Row::Inert(Label::PlaceParticles),
            Row::Heading(Label::GroupAudio),
            Row::Inert(Label::PlaceAmbientSound),
            Row::Inert(Label::PlaceAudioVolume),
            Row::Heading(Label::GroupCinematic),
            Row::Inert(Label::PlaceSequencePlayer),
            Row::Inert(Label::PlaceCameraRail),
            Row::Inert(Label::PlaceCameraCrane),
        ],
    ),
    (
        Label::MenuWindow,
        &[
            Row::Panel(PanelId::Palette),
            Row::Panel(PanelId::SceneTree),
            Row::Panel(PanelId::Properties),
            Row::Panel(PanelId::Files),
            Row::Panel(PanelId::Log),
            Row::Separator,
            Row::Panel(PanelId::Generation),
            Row::Panel(PanelId::Library),
            Row::Panel(PanelId::Quality),
            Row::Panel(PanelId::GameMode),
            Row::Panel(PanelId::Problems),
            Row::Panel(PanelId::History),
            Row::Separator,
            Row::Fullscreen,
        ],
    ),
    (
        Label::MenuTools,
        &[
            Row::Tool(false),
            Row::Tool(true),
            Row::Inert(Label::ToolRotate),
            Row::Inert(Label::ToolScale),
            Row::Separator,
            Row::Act(Action::CameraBack),
            Row::Pause,
        ],
    ),
    (
        Label::MenuBuild,
        &[
            Row::Inert(Label::CheckScripts),
            Row::Inert(Label::ExportGame),
        ],
    ),
    (
        Label::MenuHelp,
        &[
            Row::Shortcuts,
            Row::Act(Action::Window(WindowKind::Licences, true)),
        ],
    ),
];

impl Row {
    /// The action it plays now, the editor as it stands, if any.
    pub(crate) fn action(self, editor: &Editor) -> Option<Action> {
        match self {
            Self::Act(action) => Some(action),
            Self::Panel(panel) => Some(Action::Panel(panel, !editor.open(panel))),
            Self::Fullscreen => Some(Action::Fullscreen(!editor.fullscreen)),
            Self::Tool(false) => Some(Action::ToolSelect),
            Self::Tool(true) => Some(Action::ToolMove),
            Self::Pause => Some(Action::TogglePause),
            // The window of settings, whose page the menu chooses first.
            Self::Shortcuts => Some(Action::Settings(true)),
            // A box of the system, which the menu asks.
            Self::Import | Self::SaveAs | Self::Inert(_) | Self::Heading(_) | Self::Separator => {
                None
            }
        }
    }

    /// Its words.
    pub(crate) fn label(self) -> Label {
        match self {
            Self::Act(action) => action.label(),
            Self::Panel(panel) => command::panel_title(panel),
            Self::Fullscreen => Label::Fullscreen,
            Self::Tool(false) => Label::ToolSelect,
            Self::Tool(true) => Label::ToolMove,
            Self::Pause => Label::PauseWorld,
            Self::Shortcuts => Label::Shortcuts,
            Self::Import => Label::ImportFiles,
            Self::SaveAs => Label::SaveSceneAs,
            Self::Inert(label) | Self::Heading(label) => label,
            Self::Separator => Label::Brand,
        }
    }

    /// Whether it is ticked, if it can be.
    pub(crate) fn ticked(self, editor: &Editor, paused: bool) -> Option<bool> {
        match self {
            Self::Panel(panel) => Some(editor.open(panel)),
            Self::Fullscreen => Some(editor.fullscreen),
            Self::Tool(moving) => Some(editor.moving == moving),
            Self::Pause => Some(paused),
            _ => None,
        }
    }
}

/// What the frame shows of the state of the editor and of the engine.
pub(crate) struct FrameState<'a> {
    pub(crate) editor: &'a Editor,
    /// The readout of the engine: images a second, time of an image.
    pub(crate) readout: &'a str,
    /// The name of the project, of the scene.
    pub(crate) project: &'a str,
    pub(crate) scene: &'a str,
    /// The counts of the status bar, written.
    pub(crate) counts: &'a str,
}

/// The most folders the chooser of the project keeps among its recent projects, besides the one
/// open.
pub(crate) const RECENT_MOST: usize = 5;

/// The most lines of the menu of the chooser of the project.
const PROJECT_LINES: usize = RECENT_MOST + 8;

/// The lines of the menu of the chooser of the project, and their count: the recent projects
/// (`project`, the one open, ticked; then the folders chosen by the system's box, `recent`), then
/// what to do with a project; what the engine does not do yet is greyed.
pub(crate) fn project_lines<'a>(
    language: Language,
    (project, recent): (&'a str, &'a [String]),
) -> ([MenuEntry<'a>; PROJECT_LINES], usize) {
    let item = |label: Label, disabled: bool| {
        MenuEntry::Item(MenuItem {
            disabled,
            ..MenuItem::new(label.text(language))
        })
    };
    let folder = |name: &'a str, open: bool| {
        MenuEntry::Item(MenuItem {
            tick: Some(open),
            icon: Some((Icon::Folder, None)),
            // The engine opens no other project yet.
            disabled: !open,
            ..MenuItem::new(name)
        })
    };
    let mut lines = [MenuEntry::Separator; PROJECT_LINES];
    let mut count = 0;
    let recents = recent
        .iter()
        .take(RECENT_MOST)
        .map(|name| folder(name, false));
    let head = [
        MenuEntry::Heading(Label::ProjectRecent.text(language)),
        folder(project, true),
    ];
    let tail = [
        MenuEntry::Separator,
        item(Label::ProjectNew, false),
        item(Label::OpenProject, false),
        item(Label::ProjectOpenFolder, false),
        MenuEntry::Separator,
        item(Label::ProjectClose, true),
    ];
    for (slot, line) in lines
        .iter_mut()
        .zip(head.into_iter().chain(recents).chain(tail))
    {
        *slot = line;
        count += 1;
    }
    (lines, count)
}

/// What a line of the menu of the chooser of the project asks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ProjectAsk {
    /// The command of this action.
    Play(Action),
    /// The system's box to choose a folder: a project, or a folder of the disk.
    Folder,
}

/// What the line `line` of the menu of the chooser of the project asks, `recent` folders listed
/// in it, if anything.
pub(crate) fn project_ask(line: usize, recent: usize) -> Option<ProjectAsk> {
    // The heading, the project open, the recent folders, the rule: then what to do.
    let first = 3 + recent.min(RECENT_MOST);
    match line.checked_sub(first)? {
        // A new project: the window of a new document.
        0 => Some(ProjectAsk::Play(Action::Window(
            WindowKind::NewDocument,
            true,
        ))),
        1 | 2 => Some(ProjectAsk::Folder),
        _ => None,
    }
}

/// Paints the header at `rect` (§1.3): the mark, and at its end the readout, the project, the
/// scene and the settings. What the window of the system offers (full screen, minimize, close,
/// quit, the menus) is not drawn again.
pub(crate) fn header(paint: &mut Paint<'_>, rect: Rect, rail: i64, state: &FrameState<'_>) {
    paint.fill(rect, theme::CHASSIS);
    let look = paint.inputs.look;
    let row = Rect::new(rect.x, rect.y, rect.width, WindowHead::height(&look));
    // The head of the window, the same as every window of the editor, without a title: in the
    // editor of the style its start holds the menus alone, which are the system's here (its bar
    // of menus); the buttons of the window are the system's, at its start.
    WindowHead::WINDOW.draw(paint.canvas, (paint.text, &look), row.width, "");
    // At the end, in a cell as wide as the rail, the button of the full screen, a button of the
    // rail in size and place, over the right rail; before it, a gutter in: the settings (8 after
    // the scene), the scene (12 after the project), the project, the readout (12 before it), as
    // the editor of the style lays them.
    let button = paint.p(theme::CONTROL);
    let rail_button = paint.p(theme::RAIL_BUTTON);
    let full = Rect::new(
        rect.right() - rail + (rail - rail_button) / 2,
        row.y + (row.height - rail_button) / 2,
        rail_button,
        rail_button,
    );
    // The button of a bar, the size of a control, while the components have no button of the
    // size of a rail: the place is the rail's.
    let fullscreen = state.editor.fullscreen;
    paint.tool(
        full,
        Hit::Act(Action::Fullscreen(!fullscreen)),
        Icon::Fullscreen,
        ToolHost::Bar,
        Tool::default(),
    );
    let settings = Rect::new(
        rect.right() - rail - paint.p(theme::GUTTER) - button,
        row.y + (row.height - button) / 2,
        button,
        button,
    );
    paint.tool(
        settings,
        Hit::Act(Action::Settings(true)),
        Icon::Settings,
        ToolHost::Bar,
        Tool::default(),
    );
    let mut right = settings.x - paint.p(theme::GAP);
    // The scene not saved since its last edit: the mark of a document not saved after its name.
    if state.editor.history.depths().0 > 0 {
        let look = paint.inputs.look;
        let mark = look.modified_mark;
        let center = ((right - mark / 2) as f32, (row.y + row.height / 2) as f32);
        crate::widgets::draw_unsaved_mark(paint.canvas, &look, center);
        right -= mark + paint.p(4.0);
    }
    // The scene wears the glyph and the colour of its kind; its name muted, as the project's.
    right = labelled(
        paint,
        (right, row),
        state.scene,
        (Icon::Scene, theme::TINT_SCENE),
    );
    right -= paint.p(12.0);
    // The chooser of the project, a flat button of the title bar with the glyph of a folder,
    // whose menu opens in a window of the system.
    let look = paint.inputs.look;
    let width = crate::widgets::MenuButton::flat_width(paint.text, &look, (true, state.project));
    let chooser = Rect::new(
        right - width,
        row.y + (row.height - button) / 2,
        width,
        button,
    );
    paint.note(chooser, Hit::Project);
    paint.inputs.project_menu.draw_flat_with(
        paint.canvas,
        (paint.text, &look),
        chooser.control(),
        (Some(Icon::Folder), state.project),
    );
    right = chooser.x - paint.p(12.0);
    paint.write_right(
        (right, row.y, row.height),
        Style::Figures,
        theme::TEXT,
        state.readout,
    );
}

/// Writes `words` muted with `icon` in `tint` before it (12 points, 4 apart), ending at `right`
/// in the middle of `row`; where it starts.
fn labelled(
    paint: &mut Paint<'_>,
    (right, row): (i64, Rect),
    words: &str,
    (icon, tint): (Icon, Pixel),
) -> i64 {
    let small = paint.p(theme::ICON_TINY);
    let gap = paint.p(4.0);
    let start = paint.write_right(
        (right, row.y, row.height),
        Style::Label,
        theme::MUTED,
        words,
    );
    let icon_x = start - gap - small;
    paint.icon(
        icon,
        (icon_x, row.y + (row.height - small) / 2),
        theme::ICON_TINY,
        tint,
    );
    icon_x
}

/// A button of a rail: its icon, what it plays, and its state.
struct RailButton {
    icon: Icon,
    hit: Hit,
    tool: Tool,
}

/// Paints the two rails (P3b): on each, the panels of its column at the top and those of the
/// low zone at the bottom; a button is raised while its panel is open. The « + » that opens the
/// window of a new document first, in the colour of creation.
pub(crate) fn rails(paint: &mut Paint<'_>, (left, right): (Rect, Rect), editor: &Editor) {
    paint.fill(left, theme::CHASSIS);
    paint.fill(right, theme::CHASSIS);
    let panel = |panel: PanelId, icon: Icon| RailButton {
        icon,
        hit: Hit::Act(Action::Panel(panel, !editor.open(panel))),
        tool: Tool {
            active: editor.open(panel),
            ..Tool::default()
        },
    };
    let button = paint.p(theme::RAIL_BUTTON);
    // It opens what File › New… opens, the one window that makes a project or a document: the
    // same gesture as that row of the menu.
    let create = Rect::new(left.x + (left.width - button) / 2, left.y, button, button);
    let new = Hit::Act(Action::Window(WindowKind::NewDocument, true));
    paint.note(create, new);
    let ground = if paint.ui.look(new) == crate::ui::Look::Resting {
        theme::CREATE
    } else {
        theme::SUCCESS
    };
    paint.round(create, theme::RADIUS_MIDDLE, ground);
    paint.icon_in(Icon::Plus, create, theme::RAIL_ICON, theme::CREATE_CONTENT);
    let gap = paint.p(theme::GAP);
    column(
        paint,
        left,
        create.bottom() + gap * 2,
        &[
            panel(PanelId::Palette, Icon::Create),
            panel(PanelId::Generation, Icon::Sparkle),
        ],
        false,
    );
    column(
        paint,
        left,
        left.bottom(),
        &[
            panel(PanelId::Files, Icon::Files),
            panel(PanelId::Library, Icon::Library),
        ],
        true,
    );
    column(
        paint,
        right,
        right.y,
        &[
            panel(PanelId::SceneTree, Icon::Tree),
            panel(PanelId::Properties, Icon::Properties),
            panel(PanelId::Quality, Icon::Gauge),
            panel(PanelId::GameMode, Icon::Gamepad),
        ],
        false,
    );
    column(
        paint,
        right,
        right.bottom(),
        &[
            panel(PanelId::Log, Icon::Log),
            panel(PanelId::Problems, Icon::Alert),
            panel(PanelId::History, Icon::History),
        ],
        true,
    );
}

/// Paints `buttons` down the rail `rail` from `y` (up from it when `from_bottom`).
fn column(paint: &mut Paint<'_>, rail: Rect, y: i64, buttons: &[RailButton], from_bottom: bool) {
    let button = paint.p(theme::RAIL_BUTTON);
    let step = button + paint.p(theme::MENU_PADDING);
    let count = i64::try_from(buttons.len()).unwrap_or_default();
    let first = if from_bottom { y - count * step } else { y };
    for (rank, entry) in (0..).zip(buttons) {
        let rect = Rect::new(
            rail.x + (rail.width - button) / 2,
            first + rank * step,
            button,
            button,
        );
        paint.rail_tool(rect, entry.hit, entry.icon, entry.tool);
    }
}

/// Paints the status bar at `rect` (§1.3): on its left, the buttons of the low zone and where
/// the browser is; on its right, the counts, the bridge of the agents, the history.
pub(crate) fn status(paint: &mut Paint<'_>, rect: Rect, state: &FrameState<'_>) {
    paint.fill(rect, theme::CHASSIS);
    let pad = paint.p(theme::INSET);
    let small = paint.p(theme::ICON_SMALL);
    let mut x = rect.x + pad;
    for panel in [PanelId::Files, PanelId::Log] {
        let open = state.editor.open(panel);
        let words = paint.word(command::panel_title(panel));
        let width = small + paint.p(4.0) + paint.width(Style::Label, words) + 2 * pad;
        let cell = Rect::new(x, rect.y, width, rect.height);
        let hit = Hit::Act(Action::Panel(panel, !open));
        paint.note(cell, hit);
        let ink = if open || paint.ui.hovered == Some(hit) {
            theme::TEXT
        } else {
            theme::MUTED
        };
        let icon = if panel == PanelId::Files {
            Icon::Files
        } else {
            Icon::Log
        };
        paint.icon(
            icon,
            (x + pad, rect.y + (rect.height - small) / 2),
            theme::ICON_SMALL,
            ink,
        );
        paint.write(
            (x + pad + small + paint.p(4.0), rect.y, rect.height),
            Style::Label,
            ink,
            words,
            width,
        );
        x += width;
    }
    let browser = paint.word(Label::Browser);
    let after = paint.write(
        (x + pad, rect.y, rect.height),
        Style::Label,
        theme::MUTED,
        browser,
        rect.width / 4,
    );
    paint.write(
        (after, rect.y, rect.height),
        Style::Label,
        theme::MUTED,
        " · ",
        rect.width / 4,
    );
    let after = after + paint.width(Style::Label, " · ");
    paint.write(
        (after, rect.y, rect.height),
        Style::Label,
        theme::MUTED,
        state.project,
        rect.width / 4,
    );
    // From the end, as the editor of the style lays them: the activity, the tasks, the
    // generations, the bridge, the counts. The activity and the generations open their flyout
    // over the bar; the list of the tasks waits for the engine's.
    let icon_y = rect.y + (rect.height - small) / 2;
    let mut right = rect.right() - pad;
    // The activity: the journal, never silent.
    let history = Rect::new(right - small, icon_y, small, small);
    paint.note(history, Hit::Status(crate::ui::STATUS_ACTIVITY));
    paint.icon(
        Icon::History,
        (history.x, history.y),
        theme::ICON_SMALL,
        theme::MUTED,
    );
    right = history.x - pad * 2;
    // The tasks under way, shown only while one runs (a world being made).
    if state.editor.making.is_some() {
        let words = paint.word(Label::TaskOne);
        let after = paint.write_right(
            (right, rect.y, rect.height),
            Style::Label,
            theme::TEXT,
            words,
        );
        let icon = Rect::new(after - paint.p(4.0) - small, icon_y, small, small);
        paint.note_inert(Rect::new(icon.x, rect.y, right - icon.x, rect.height));
        paint.icon(
            Icon::Gauge,
            (icon.x, icon.y),
            theme::ICON_SMALL,
            theme::TEXT,
        );
        right = icon.x - pad * 2;
    }
    // The generations under way, shown only while one runs: the one of example of the panel of
    // generation, while a key is in use; its words, its bar and its share, then the chevron.
    if crate::sample_data::ACCOUNTS
        .iter()
        .any(|account| account.active)
    {
        let words = paint.word(Label::JobsOne);
        let look = paint.inputs.look;
        let chevron = Rect::new(right - small, icon_y, small, small);
        paint.icon(
            Icon::ChevronUp,
            (chevron.x, chevron.y),
            theme::ICON_SMALL,
            theme::MUTED,
        );
        // Its face at the measure of the status bar (§4.13): its words in its small text, muted,
        // its bar, its share.
        let width = crate::widgets::status_task_width(paint.text, &look, words);
        let face =
            crate::widgets::Rect::new(chevron.x - paint.p(4.0) - width, rect.y, width, rect.height);
        crate::widgets::draw_status_task(
            paint.canvas,
            (paint.text, &look),
            face,
            (words, crate::sample_data::GENERATION_DONE),
        );
        paint.note(
            Rect::new(face.x, rect.y, right - face.x, rect.height),
            Hit::Status(crate::ui::STATUS_JOBS),
        );
        right = face.x - pad * 2;
    }
    let bridge = paint.word(Label::BridgeOff);
    let start = paint.write_right(
        (right, rect.y, rect.height),
        Style::Label,
        theme::MUTED,
        bridge,
    );
    paint.icon(
        Icon::Sparkle,
        (
            start - paint.p(4.0) - small,
            rect.y + (rect.height - small) / 2,
        ),
        theme::ICON_SMALL,
        theme::MUTED,
    );
    right = start - small - pad * 3;
    paint.write_right(
        (right, rect.y, rect.height),
        Style::Figures,
        theme::MUTED,
        state.counts,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Host;
    use crate::swarm::Swarm;

    #[test]
    fn every_row_of_the_menus_plays_its_command_of_the_registry() {
        let swarm = match Swarm::new(0, Some(120)) {
            Ok(swarm) => swarm,
            Err(error) => panic!("a world: {error}"),
        };
        let (mut host, mut session) = match Host::open(swarm, 120, 64) {
            Ok(opened) => opened,
            Err(error) => panic!("the registry: {error}"),
        };
        let mut played = 0;
        for (menu, (_, rows)) in MENUS.iter().enumerate() {
            for (place, row) in rows.iter().enumerate() {
                let Some(action) = row.action(&session.editor) else {
                    // A box of the system is asked, not a command played.
                    assert!(
                        matches!(
                            row,
                            Row::Inert(_)
                                | Row::Heading(_)
                                | Row::Separator
                                | Row::Import
                                | Row::SaveAs
                        ),
                        "the row {place} of the menu {menu} plays nothing"
                    );
                    continue;
                };
                // Closing the editor and filling the screen ask the window: named, not played.
                if matches!(action, Action::Quit | Action::Fullscreen(_)) {
                    continue;
                }
                let was_open = matches!(row, Row::Panel(panel) if session.editor.open(*panel));
                let (name, args) = action.request(session.swarm.paused());
                if let Some(refused) = host.call(name, args) {
                    panic!("{name}, refused at once: {:?}", refused.status);
                }
                assert_eq!(host.boundary(&mut session), 1, "{name} is applied");
                let answer = host.answer().unwrap_or_else(|| panic!("{name} answers"));
                assert_eq!(host.name_of(&answer), name);
                if let Row::Panel(panel) = row {
                    assert_ne!(
                        session.editor.open(*panel),
                        was_open,
                        "{name} turns its panel"
                    );
                }
                played += 1;
            }
        }
        assert!(played >= 10, "{played} rows played");
    }
}

//! The frame of the editor around its panels (`docs/references/trillion3d-interface.md` §1.3,
//! §4.10, §7.1): the header (the mark, the bar of menus when the menus are in the window, then
//! at its end the readout of the engine, the project, the scene, the settings and the full
//! screen), the two rails of icons, the status bar, and the menus: one table, which feeds the
//! menus drawn in the window and the bar of menus of the system alike.

use crate::canvas::Pixel;
use crate::command::{self, Action};
use crate::icons::Icon;
use crate::labels::Label;
use crate::session::{Editor, PanelId};
use crate::text::Style;
use crate::theme;
use crate::ui::{Hit, Paint, Rect, Tool};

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
    /// Not in the engine yet: dim, it does nothing.
    Inert(Label),
    /// A rule between two groups.
    Separator,
}

/// The menus, in the order of the bar (§7.1): their titles and their rows.
pub(crate) const MENUS: [(Label, &[Row]); 7] = [
    (
        Label::MenuFile,
        &[
            Row::Inert(Label::NewScene),
            Row::Inert(Label::OpenProject),
            Row::Separator,
            Row::Inert(Label::Save),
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
            Row::Act(Action::NextColour),
        ],
    ),
    (
        Label::MenuActor,
        &[
            Row::Act(Action::CreateBox),
            Row::Separator,
            Row::Act(Action::MoreBoxes),
            Row::Act(Action::FewerBoxes),
            Row::Separator,
            Row::Inert(Label::Lights),
            Row::Inert(Label::PlaceCamera),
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
            Row::Inert(Label::Shortcuts),
            Row::Inert(Label::Licences),
            Row::Inert(Label::About),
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
            Self::Inert(_) | Self::Separator => None,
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
            Self::Inert(label) => label,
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

    /// The shortcut written at its end, if any.
    pub(crate) fn shortcut(self) -> Option<&'static str> {
        match self {
            Self::Act(action) => command::shortcut(action),
            Self::Tool(moving) => command::shortcut(if moving {
                Action::ToolMove
            } else {
                Action::ToolSelect
            }),
            Self::Pause => command::shortcut(Action::TogglePause),
            _ => None,
        }
    }
}

/// What the frame shows of the state of the editor and of the engine.
pub(crate) struct FrameState<'a> {
    pub(crate) editor: &'a Editor,
    pub(crate) paused: bool,
    /// The readout of the engine: images a second, time of an image.
    pub(crate) readout: &'a str,
    /// The name of the project, of the scene.
    pub(crate) project: &'a str,
    pub(crate) scene: &'a str,
    /// The counts of the status bar, written.
    pub(crate) counts: &'a str,
    /// Whether the menus are drawn in the header (else they are in the bar of the system).
    pub(crate) menus_in_window: bool,
    /// Whether the header is the bar of the title of the window, its buttons at its start.
    pub(crate) title_bar: bool,
    /// The menu open, if any.
    pub(crate) open_menu: Option<usize>,
}

/// Paints the header at `rect` (§1.3): the mark, the titles of the menus when they are in the
/// window, and at its end the readout, the project, the scene and the settings. What the window
/// of the system offers (full screen, minimize, close, quit, the bar of menus on macOS) is not
/// drawn again.
pub(crate) fn header(paint: &mut Paint<'_>, rect: Rect, rail: i64, state: &FrameState<'_>) {
    paint.fill(rect, theme::CHASSIS);
    let row = Rect::new(rect.x, rect.y, rect.width, paint.p(theme::TITLE_BAR));
    let start = if state.title_bar {
        paint.p(theme::WINDOW_BUTTONS)
    } else {
        paint.p(theme::INSET)
    };
    let brand = paint.word(Label::Brand);
    let mut x = paint.write(
        (row.x + start, row.y, row.height),
        Style::Title,
        theme::TEXT,
        brand,
        row.width / 4,
    );
    x += paint.p(theme::BUTTON_PADDING);
    if state.menus_in_window {
        for (index, (title, _)) in MENUS.iter().enumerate() {
            let words = paint.word(*title);
            let pad = paint.p(theme::INSET);
            let width = paint.width(Style::Body, words) + 2 * pad;
            let cell = Rect::new(x, row.y + paint.p(6.0), width, row.height - paint.p(12.0));
            let hit = Hit::Menu(index);
            paint.note(cell, hit);
            if state.open_menu == Some(index) || paint.ui.hovered == Some(hit) {
                paint.round(cell, theme::RADIUS_MIDDLE, theme::ELEVATED);
            }
            paint.write(
                (x + pad, row.y, row.height),
                Style::Body,
                theme::TEXT,
                words,
                width,
            );
            x += width;
        }
    }
    // From the end, in a cell as wide as the rail: the settings; then the scene, the project,
    // the readout. The full screen is the window's own (its green button on macOS, its frame
    // elsewhere): not drawn again here, it stays a command of the menu Fenêtre.
    let button = paint.p(theme::CONTROL);
    let gap = paint.p(theme::GAP);
    let settings = Rect::new(
        rect.right() - rail + (rail - button) / 2,
        row.y + (row.height - button) / 2,
        button,
        button,
    );
    paint.tool(
        settings,
        Hit::Act(Action::Settings(true)),
        Icon::Settings,
        theme::ICON_BAR,
        Tool::default(),
    );
    let mut right = settings.x - gap;
    right = labelled(
        paint,
        (right, row),
        Icon::Scene,
        state.scene,
        theme::TEXT,
        false,
    );
    right -= gap * 2;
    let ink = theme::MUTED;
    right = labelled(paint, (right, row), Icon::Folder, state.project, ink, true);
    right -= gap * 2;
    paint.write_right(
        (right, row.y, row.height),
        Style::Figures,
        theme::TEXT,
        state.readout,
    );
}

/// Writes `words` with `icon` before it (and a chevron after it when `chooser`), ending at
/// `right` in the middle of `row`; where it starts.
fn labelled(
    paint: &mut Paint<'_>,
    (right, row): (i64, Rect),
    icon: Icon,
    words: &str,
    ink: Pixel,
    chooser: bool,
) -> i64 {
    let small = paint.p(theme::ICON_SMALL);
    let tiny = paint.p(theme::ICON_TINY);
    let gap = paint.p(4.0);
    let mut end = right;
    if chooser {
        end -= tiny;
        paint.icon(
            Icon::ChevronDown,
            (end, row.y + (row.height - tiny) / 2),
            theme::ICON_TINY,
            ink,
        );
        end -= gap;
    }
    let start = paint.write_right((end, row.y, row.height), Style::Label, ink, words);
    let icon_x = start - gap - small;
    paint.icon(
        icon,
        (icon_x, row.y + (row.height - small) / 2),
        theme::ICON_SMALL,
        ink,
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
/// low zone at the bottom; a button is raised while its panel is open. The « + » that creates
/// first, in the colour of creation.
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
    let inert = |icon: Icon| RailButton {
        icon,
        hit: Hit::Menu(usize::MAX),
        tool: Tool {
            inert: true,
            ..Tool::default()
        },
    };
    let button = paint.p(theme::RAIL_BUTTON);
    let create = Rect::new(left.x + (left.width - button) / 2, left.y, button, button);
    paint.note(create, Hit::Act(Action::CreateBox));
    let ground = if paint.ui.look(Hit::Act(Action::CreateBox)) == crate::ui::Look::Resting {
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
        &[panel(PanelId::Palette, Icon::Create), inert(Icon::Sparkle)],
        false,
    );
    column(
        paint,
        left,
        left.bottom(),
        &[panel(PanelId::Files, Icon::Files), inert(Icon::Library)],
        true,
    );
    column(
        paint,
        right,
        right.y,
        &[
            panel(PanelId::SceneTree, Icon::Tree),
            panel(PanelId::Properties, Icon::Properties),
            inert(Icon::Gauge),
            inert(Icon::Gamepad),
        ],
        false,
    );
    column(
        paint,
        right,
        right.bottom(),
        &[
            panel(PanelId::Log, Icon::Log),
            inert(Icon::Alert),
            inert(Icon::History),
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
        paint.tool(rect, entry.hit, entry.icon, theme::RAIL_ICON, entry.tool);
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
    let mut right = rect.right() - pad;
    let history = Rect::new(
        right - small,
        rect.y + (rect.height - small) / 2,
        small,
        small,
    );
    paint.note_inert(history);
    paint.icon(
        Icon::History,
        (history.x, history.y),
        theme::ICON_SMALL,
        theme::MUTED,
    );
    right = history.x - pad * 2;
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

/// Paints the menu `index` open under its title (§4.10): `surface`, an edge, rounded; its rows
/// of 28 points with a column for the tick, the label, the shortcut at the end; the row under
/// the mouse in the accent; a row not in the engine yet dim, saying so.
pub(crate) fn menu(paint: &mut Paint<'_>, index: usize, state: &FrameState<'_>) {
    let Some(title) = paint.ui.rect_of(Hit::Menu(index)) else {
        return;
    };
    let Some((_, rows)) = MENUS.get(index) else {
        return;
    };
    let at = (title.x, title.bottom() + paint.p(4.0));
    rows_at(paint, at, (rows, Hit::Menu(index)), state);
}

/// Paints the rows `rows` of a menu from `at` (its top left), noted as `surface` (§4.10): the
/// menu of the bar, or a menu of a click of the right button.
pub(crate) fn rows_at(
    paint: &mut Paint<'_>,
    at: (i64, i64),
    (rows, surface_hit): (&[Row], Hit),
    state: &FrameState<'_>,
) {
    let row_height = paint.p(theme::CONTROL);
    let pad = paint.p(theme::MENU_PADDING);
    let inset = paint.p(theme::INSET);
    let tick = paint.p(theme::ICON_SMALL);
    let not_yet = paint.word(Label::NotYet);
    let mut width = paint.p(theme::MENU_LEAST);
    for row in rows.iter() {
        let words = paint.word(row.label());
        let end = match row {
            Row::Inert(_) => paint.width(Style::Label, not_yet),
            _ => row
                .shortcut()
                .map_or(0, |keys| paint.width(Style::Label, keys)),
        };
        width = width.max(tick + 3 * inset + paint.width(Style::Label, words) + end + 2 * pad);
    }
    let separator = paint.p(9.0);
    let height: i64 = rows
        .iter()
        .map(|row| {
            if *row == Row::Separator {
                separator
            } else {
                row_height
            }
        })
        .sum::<i64>()
        + 2 * pad;
    let surface = Rect::new(at.0, at.1, width, height);
    paint.note(surface, surface_hit);
    paint.edged(surface, theme::RADIUS_LARGE, theme::SURFACE, theme::BORDER);
    let mut y = surface.y + pad;
    for (rank, row) in rows.iter().enumerate() {
        if *row == Row::Separator {
            paint.rule(surface.x + width / 10, y + separator / 2, width * 4 / 5);
            y += separator;
            continue;
        }
        let rect = Rect::new(surface.x + pad, y, width - 2 * pad, row_height);
        y += row_height;
        let inert = matches!(row, Row::Inert(_));
        let hit = Hit::MenuRow(rank);
        let lit = !inert && paint.ui.hovered == Some(hit);
        if !inert {
            paint.note(rect, hit);
        }
        if lit {
            paint.round(rect, theme::RADIUS_MIDDLE, theme::ACCENT);
        }
        let ink = if lit {
            theme::ACCENT_CONTENT
        } else if inert {
            paint.dim(theme::TEXT, rect)
        } else {
            theme::TEXT
        };
        let muted = if lit {
            theme::ACCENT_CONTENT
        } else if inert {
            paint.dim(theme::MUTED, rect)
        } else {
            theme::MUTED
        };
        if row.ticked(state.editor, state.paused) == Some(true) {
            let dot = paint.p(theme::TICK_DOT);
            paint.round(
                Rect::new(
                    rect.x + inset + (tick - dot) / 2,
                    rect.y + (rect.height - dot) / 2,
                    dot,
                    dot,
                ),
                theme::TICK_DOT / 2.0,
                ink,
            );
        }
        let words = paint.word(row.label());
        paint.write(
            (rect.x + inset * 2 + tick, rect.y, rect.height),
            Style::Label,
            ink,
            words,
            rect.width,
        );
        let end = if inert { Some(not_yet) } else { row.shortcut() };
        if let Some(end) = end {
            paint.write_right(
                (rect.right() - inset, rect.y, rect.height),
                Style::Label,
                muted,
                end,
            );
        }
    }
}

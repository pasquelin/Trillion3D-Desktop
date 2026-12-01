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

/// What a row of a menu does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Row {
    /// Plays an action.
    Act(Action),
    /// Opens or closes a panel; ticked while open.
    Panel(PanelId),
    /// The window of settings opened on the page of the shortcuts.
    Shortcuts,
    /// The system's box to choose files to import.
    Import,
    /// The system's box to choose where to save the scene.
    SaveAs,
    /// The system's box that tells what the editor is.
    About,
    /// Not in the engine yet: greyed, as the editor of the style greys a row it cannot play.
    Inert,
    /// A switch not in the engine yet: greyed, ticked as the editor of the style ticks it at the
    /// opening.
    Switch(bool),
    /// The heading of a group of rows: greyed, never played.
    Heading,
    /// A rule between two groups.
    Separator,
    /// A row whose rows hang to its right.
    Sub(&'static [Line]),
}

/// A row of a menu: what it does, its words and its keys, as the editor of the style has them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Line {
    pub(crate) row: Row,
    pub(crate) words: Label,
    /// The digit its words hold (`{}`), for a row of a bookmark.
    pub(crate) digit: Option<u8>,
    /// Its keys, written as the editor of the style writes them (`Shift+Meta+KeyS`); empty when
    /// it has none.
    pub(crate) keys: &'static str,
}

/// A row that does `row`.
const fn does(row: Row, words: Label, keys: &'static str) -> Line {
    Line {
        row,
        words,
        digit: None,
        keys,
    }
}

/// A row that plays `action`.
const fn act(action: Action, words: Label, keys: &'static str) -> Line {
    does(Row::Act(action), words, keys)
}

/// A row the engine cannot play yet.
const fn inert(words: Label, keys: &'static str) -> Line {
    does(Row::Inert, words, keys)
}

/// A switch the engine cannot play yet, ticked when `on`.
const fn switch(words: Label, on: bool, keys: &'static str) -> Line {
    does(Row::Switch(on), words, keys)
}

/// The heading of a group of rows.
const fn heading(words: Label) -> Line {
    does(Row::Heading, words, "")
}

/// The row that opens or closes `panel`, by its title.
const fn panel(panel: PanelId) -> Line {
    does(Row::Panel(panel), command::panel_title(panel), "")
}

/// A row whose `lines` hang to its right.
const fn sub(words: Label, lines: &'static [Line]) -> Line {
    does(Row::Sub(lines), words, "")
}

/// A row of a bookmark: its words hold `digit`.
const fn mark(words: Label, digit: u8, keys: &'static str) -> Line {
    Line {
        row: Row::Inert,
        words,
        digit: Some(digit),
        keys,
    }
}

/// A rule between two groups.
const RULE: Line = does(Row::Separator, Label::Brand, "");

/// File › New file: the kinds of document, in the order of the editor of the style.
const NEW_FILE: &[Line] = &[
    inert(Label::SceneRoot, ""),
    inert(Label::DocumentInterface, ""),
    inert(Label::KindInputMap, ""),
    inert(Label::KindAnimationGraph, ""),
    inert(Label::DocumentSequence, ""),
    inert(Label::KindFoliageType, ""),
    inert(Label::FieldSky, ""),
    inert(Label::DocumentImage, ""),
    inert(Label::DocumentMaterial, ""),
    inert(Label::KindParticleSystem, ""),
    inert(Label::KindDataTable, ""),
    inert(Label::KindDistantLayer, ""),
    inert(Label::GmAvatar, ""),
    inert(Label::DocumentScript, ""),
];

/// Window › Show: the game view, the immersive view, then what the view draws.
const SHOW: &[Line] = &[
    switch(Label::MenuGameView, false, "Shift+KeyG"),
    switch(Label::MenuImmersive, false, "Ctrl+F11"),
    switch(Label::MenuMaximize, false, "Shift+Space"),
    switch(Label::MenuGrid, true, ""),
    switch(Label::RowStats, false, ""),
    switch(Label::ViewIcons, true, ""),
    switch(Label::GroupVolumes, true, ""),
    switch(Label::MenuFlagBounds, false, ""),
    switch(Label::MenuFlagFog, true, ""),
    switch(Label::QualityImageEffects, true, ""),
    switch(Label::MenuFlagAxes, true, ""),
];

/// Window › Set bookmark: Control and a digit.
const MARK_SET: &[Line] = &[
    mark(Label::MenuBookmarkSetDigit, 1, "Ctrl+Digit1"),
    mark(Label::MenuBookmarkSetDigit, 2, "Ctrl+Digit2"),
    mark(Label::MenuBookmarkSetDigit, 3, "Ctrl+Digit3"),
    mark(Label::MenuBookmarkSetDigit, 4, "Ctrl+Digit4"),
    mark(Label::MenuBookmarkSetDigit, 5, "Ctrl+Digit5"),
    mark(Label::MenuBookmarkSetDigit, 6, "Ctrl+Digit6"),
    mark(Label::MenuBookmarkSetDigit, 7, "Ctrl+Digit7"),
    mark(Label::MenuBookmarkSetDigit, 8, "Ctrl+Digit8"),
    mark(Label::MenuBookmarkSetDigit, 9, "Ctrl+Digit9"),
    mark(Label::MenuBookmarkSetDigit, 0, "Ctrl+Digit0"),
];

/// Window › Jump to bookmark: the digit alone, then the row that clears them all.
const MARK_JUMP: &[Line] = &[
    mark(Label::MenuBookmarkJumpDigit, 1, "Digit1"),
    mark(Label::MenuBookmarkJumpDigit, 2, "Digit2"),
    mark(Label::MenuBookmarkJumpDigit, 3, "Digit3"),
    mark(Label::MenuBookmarkJumpDigit, 4, "Digit4"),
    mark(Label::MenuBookmarkJumpDigit, 5, "Digit5"),
    mark(Label::MenuBookmarkJumpDigit, 6, "Digit6"),
    mark(Label::MenuBookmarkJumpDigit, 7, "Digit7"),
    mark(Label::MenuBookmarkJumpDigit, 8, "Digit8"),
    mark(Label::MenuBookmarkJumpDigit, 9, "Digit9"),
    mark(Label::MenuBookmarkJumpDigit, 0, "Digit0"),
    inert(Label::MenuBookmarkClear, ""),
];

/// The count of the menus of the bar, the menu of the application first.
pub(crate) const MENU_COUNT: usize = 8;

/// The menus, in the order of the bar, as the editor of the style has them with the scene in
/// front: their titles and their rows. The first is the menu of the application, to which the
/// system adds the row that quits, where it keeps it.
pub(crate) const MENUS: [(Label, &[Line]); MENU_COUNT] = [
    (
        Label::Brand,
        &[
            does(Row::About, Label::MenuAbout, ""),
            RULE,
            does(Row::Shortcuts, Label::MenuShortcuts, ""),
            RULE,
            act(Action::Quit, Label::Quit, "Meta+KeyQ"),
        ],
    ),
    (
        Label::MenuFile,
        &[
            act(
                Action::Window(WindowKind::NewDocument, true),
                Label::MenuNewDocument,
                "",
            ),
            inert(Label::ProjectNew, "Alt+Meta+KeyN"),
            sub(Label::MenuNewFile, NEW_FILE),
            RULE,
            inert(Label::OpenProject, "Meta+KeyO"),
            inert(Label::ProjectOpenFolder, ""),
            inert(Label::MenuImportProject, ""),
            RULE,
            inert(Label::Save, "Meta+KeyS"),
            does(Row::SaveAs, Label::SaveSceneAs, "Shift+Meta+KeyS"),
            RULE,
            does(Row::Import, Label::ImportFiles, "Meta+KeyI"),
            RULE,
            act(Action::Settings(true), Label::SetTitle, "Meta+Comma"),
            inert(Label::ProjectClose, ""),
        ],
    ),
    (
        Label::MenuEdit,
        &[
            act(Action::Undo, Label::Undo, "Meta+KeyZ"),
            act(Action::Redo, Label::Redo, "Shift+Meta+KeyZ"),
            RULE,
            inert(Label::MenuCut, "Meta+KeyX"),
            inert(Label::McpCopy, "Meta+KeyC"),
            inert(Label::MenuPaste, "Meta+KeyV"),
            inert(Label::MenuDuplicate, "Meta+KeyD"),
            inert(Label::MenuGroup, "Meta+KeyG"),
            inert(Label::MenuUngroup, "Shift+Meta+KeyG"),
            inert(Label::MenuSeparate, ""),
            inert(Label::MenuAttach, "Alt+KeyB"),
            inert(Label::MenuSnapToFloor, "End"),
            inert(Label::MenuSnapToView, ""),
            inert(Label::MenuLockMovement, ""),
            act(Action::Remove, Label::Delete, "Delete"),
            RULE,
            inert(Label::MenuSelectAll, "Meta+KeyA"),
            inert(Label::MenuSelectChildren, "Ctrl+Alt+KeyD"),
            inert(Label::MenuSelectDescendants, "Shift+Meta+KeyD"),
            inert(Label::MenuSelectSameKind, "Shift+Meta+KeyA"),
            act(Action::ChooseNone, Label::MenuDeselect, "Escape"),
            inert(Label::MenuFindInFiles, "Meta+KeyB"),
            RULE,
            act(
                Action::Window(WindowKind::Modules, true),
                Label::MenuModules,
                "",
            ),
        ],
    ),
    // A heading per family, then what it places.
    (
        Label::MenuActor,
        &[
            heading(Label::GroupShapes),
            act(Action::CreateBox, Label::NewCube, ""),
            inert(Label::PlaceSphere, ""),
            inert(Label::PlaceCylinder, ""),
            inert(Label::PlaceCone, ""),
            inert(Label::PlaceTorus, ""),
            inert(Label::PlacePlane, ""),
            inert(Label::PlaceShapeCapsule, ""),
            heading(Label::GroupLights),
            inert(Label::PlaceSun, ""),
            inert(Label::PlacePoint, ""),
            inert(Label::PlaceSpot, ""),
            inert(Label::LightRect, ""),
            inert(Label::LightAmbient, ""),
            inert(Label::LightSky, ""),
            heading(Label::GroupGameplay),
            inert(Label::PlaceStart, ""),
            inert(Label::PlaceTrigger, ""),
            inert(Label::PlaceCamera, ""),
            inert(Label::PlaceGroup, ""),
            heading(Label::GroupVisualEffects),
            inert(Label::PlaceParticles, ""),
            heading(Label::GroupAudio),
            inert(Label::PlaceAmbientSound, ""),
            inert(Label::PlaceAudioVolume, ""),
            heading(Label::GroupCinematic),
            inert(Label::PlaceSequencePlayer, ""),
            inert(Label::PlaceCameraRail, ""),
            inert(Label::PlaceCameraCrane, ""),
        ],
    ),
    // The panels the scene uses, then the view and its tools.
    (
        Label::MenuWindow,
        &[
            panel(PanelId::Palette),
            panel(PanelId::Properties),
            panel(PanelId::Generation),
            panel(PanelId::SceneTree),
            panel(PanelId::Quality),
            panel(PanelId::GameMode),
            panel(PanelId::Files),
            panel(PanelId::Library),
            panel(PanelId::Log),
            panel(PanelId::Problems),
            panel(PanelId::History),
            RULE,
            inert(Label::MenuFrame, "KeyF"),
            switch(Label::MenuFollow, false, "Shift+KeyF"),
            inert(Label::MenuPilot, "Shift+Meta+KeyP"),
            switch(Label::MenuProjection, false, "KeyO"),
            inert(Label::MenuIsolate, "Slash"),
            inert(Label::MenuHide, "KeyH"),
            inert(Label::MenuShowAll, "Alt+KeyH"),
            act(Action::ToolSelect, Label::ToolSelect, "KeyV"),
            act(Action::ToolMove, Label::ToolMove, "KeyG"),
            inert(Label::ToolRotate, "KeyR"),
            inert(Label::FieldScale, "KeyS"),
            switch(Label::MenuLocalSpace, false, "KeyL"),
            switch(Label::MenuSnapping, false, "KeyM"),
            switch(Label::MenuRealtimeAudio, false, ""),
            switch(Label::MenuRealtime, false, ""),
            sub(Label::MenuShow, SHOW),
            sub(Label::MenuBookmarkSet, MARK_SET),
            sub(Label::MenuBookmarkJump, MARK_JUMP),
            RULE,
            inert(Label::MenuResetLayout, ""),
        ],
    ),
    (
        Label::MenuTools,
        &[
            inert(Label::MenuPlay, "Meta+Enter"),
            inert(Label::MenuStop, ""),
            inert(Label::CheckScripts, ""),
            RULE,
            inert(Label::MenuMcp, ""),
            inert(Label::MenuListActions, ""),
        ],
    ),
    (
        Label::MenuBuild,
        &[
            inert(Label::MenuExportGame, "Shift+Meta+KeyE"),
            inert(Label::MenuExportGameFolder, ""),
            inert(Label::MenuExportProject, ""),
        ],
    ),
    (
        Label::MenuHelp,
        &[
            inert(Label::MenuLearn, ""),
            inert(Label::MenuApi, ""),
            inert(Label::MenuExamples, ""),
            inert(Label::MenuSandbox, ""),
            RULE,
            does(Row::Shortcuts, Label::MenuShortcuts, ""),
            RULE,
            act(
                Action::Window(WindowKind::Licences, true),
                Label::Licences,
                "",
            ),
        ],
    ),
];

impl Row {
    /// The action it plays now, the editor as it stands, if any.
    pub(crate) fn action(self, editor: &Editor) -> Option<Action> {
        match self {
            Self::Act(action) => Some(action),
            Self::Panel(panel) => Some(Action::Panel(panel, !editor.open(panel))),
            // The window of settings, whose page the menu chooses first.
            Self::Shortcuts => Some(Action::Settings(true)),
            // A box of the system, which the menu asks.
            Self::Import
            | Self::SaveAs
            | Self::About
            | Self::Inert
            | Self::Switch(_)
            | Self::Heading
            | Self::Separator
            | Self::Sub(_) => None,
        }
    }

    /// Whether it is ticked, if it can be.
    pub(crate) fn ticked(self, editor: &Editor) -> Option<bool> {
        match self {
            Self::Panel(panel) => Some(editor.open(panel)),
            _ => None,
        }
    }
}

impl Line {
    /// Its words in `language`, its digit in them.
    pub(crate) fn text(&self, language: Language) -> String {
        let words = self.words.text(language);
        let mut out = String::with_capacity(words.len());
        match self.digit {
            Some(digit) => crate::labels::fill(&mut out, words, &[&digit.to_string()]),
            None => out.push_str(words),
        }
        out
    }
}

/// What the frame shows of the state of the editor and of the engine.
pub(crate) struct FrameState<'a> {
    pub(crate) editor: &'a Editor,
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
const PROJECT_LINES: usize = RECENT_MOST + 7;

/// The lines of the menu of the chooser of the project, and their count, as the web editor's:
/// the projects known (`project`, the one open, ticked; then the folders chosen by the system's
/// box, `recent`); closing the one open, between two rules; making one, opening one, the list of
/// them all. What the engine does not do yet is greyed.
pub(crate) fn project_lines<'a>(
    language: Language,
    (project, recent): (&'a str, &'a [String]),
) -> ([MenuEntry<'a>; PROJECT_LINES], usize) {
    let item = |label: Label, icon: Icon, disabled: bool| {
        MenuEntry::Item(MenuItem {
            icon: Some((icon, None)),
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
    let head = [folder(project, true)];
    let tail = [
        MenuEntry::Separator,
        // The engine closes no project yet.
        item(Label::ProjectCloseOpen, Icon::FolderRemove, true),
        MenuEntry::Separator,
        item(Label::ProjectCreate, Icon::FolderPlus, false),
        item(Label::ProjectOpen, Icon::FolderOpen, false),
        // No window lists the projects yet.
        item(Label::ProjectManage, Icon::FolderStack, true),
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
    // The project open, the recent folders, a rule, closing, a rule: then what to do.
    let first = 4 + recent.min(RECENT_MOST);
    match line.checked_sub(first)? {
        // A new project: the window of a new document.
        0 => Some(ProjectAsk::Play(Action::Window(
            WindowKind::NewDocument,
            true,
        ))),
        1 => Some(ProjectAsk::Folder),
        _ => None,
    }
}

/// Paints the header at `rect` (§1.3): the mark, and at its end the project, the scene and the
/// settings; gives where the readout goes, before the project. What the window of the system
/// offers (full screen, minimize, close, quit, the menus) is not drawn again.
pub(crate) fn header(paint: &mut Paint<'_>, rect: Rect, state: &FrameState<'_>) -> ReadoutPlace {
    paint.ground(rect);
    let look = paint.inputs.look;
    let row = Rect::new(rect.x, rect.y, rect.width, WindowHead::height(&look));
    // The head of the window, the same as every window of the editor, without a title: in the
    // editor of the style its start holds the menus alone, which are the system's here (its bar
    // of menus); the buttons of the window are the system's, at its start.
    WindowHead::WINDOW.draw(paint.canvas, (paint.text, &look), row.width, "");
    // At the end, a gutter in, as the header begins: the settings (8 after the scene), the scene
    // (12 after the project), the project, the readout (12 before it), as the editor of the style
    // lays them. No button of the full screen: the system's window has it.
    // The line of the content, as much air under it to the end of the band as over it.
    let (air, button) = theme::header_line(paint.scale);
    let line_y = rect.y + air;
    let settings = Rect::new(
        rect.right() - paint.p(theme::GUTTER) - button,
        line_y,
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
    let scene_end = right;
    let (between, glyph_gap) = (
        paint.p(theme::HEADER_SPACES.0),
        paint.p(theme::HEADER_SPACES.1),
    );
    // The scene not saved since its last edit: the mark of a document not saved after its name.
    if state.editor.history.depths().0 > 0 {
        let look = paint.inputs.look;
        let mark = look.modified_mark;
        let center = ((right - mark / 2) as f32, (row.y + row.height / 2) as f32);
        crate::widgets::draw_unsaved_mark(paint.canvas, &look, center);
        right -= mark + glyph_gap;
    }
    // The scene wears the glyph and the colour of its kind; its name muted, as the project's.
    right = labelled(
        paint,
        (right, row),
        state.scene,
        (Icon::Scene, theme::TINT_SCENE),
    );
    // Its glyph, its name and its mark: its bubble says its file.
    paint.note(
        Rect::new(right, row.y, scene_end - right, row.height),
        Hit::Scene,
    );
    right -= between;
    // The chooser of the project, a flat button of the title bar with the glyph of a folder,
    // whose menu opens in a window of the system.
    let look = paint.inputs.look;
    let width = crate::widgets::MenuButton::flat_width(paint.text, &look, (true, state.project));
    let chooser = Rect::new(right - width, line_y, width, button);
    paint.note(chooser, Hit::Project);
    paint.inputs.project_menu.draw_flat_with(
        paint.canvas,
        (paint.text, &look),
        chooser.control(),
        (Some(Icon::Folder), state.project),
    );
    ReadoutPlace {
        right: chooser.x - between,
        y: row.y,
        height: row.height,
    }
}

/// Where the readout of the engine ends in the header, at the right of its row: it is written
/// over each image as it changes ([`draw_readout`]), never painted with the rest of the header.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadoutPlace {
    pub(crate) right: i64,
    pub(crate) y: i64,
    pub(crate) height: i64,
}

/// Writes the readout `words` at its place `at` of `canvas`, over the header painted without it.
/// Cost: one line of text, its glyphs already drawn once; no allocation.
pub(crate) fn draw_readout(
    canvas: &mut crate::canvas::Canvas,
    text: &crate::text::Text,
    at: ReadoutPlace,
    words: &str,
) {
    crate::widgets::Words::write_right(
        canvas,
        text,
        (at.right, at.y, at.height),
        (READOUT_STYLE, theme::TEXT),
        words,
    );
}

/// The readout of the engine in the header: 13 points, its digits at one width, as the web
/// editor's.
const READOUT_STYLE: Style = Style::Gauge;

/// Writes `words` muted with `icon` in `tint` before it (12 points, 4 apart), ending at `right`
/// in the middle of `row`; where it starts.
fn labelled(
    paint: &mut Paint<'_>,
    (right, row): (i64, Rect),
    words: &str,
    (icon, tint): (Icon, Pixel),
) -> i64 {
    let tagged = crate::widgets::Tagged {
        glyph: (icon, tint),
        words: (words, Style::Label, theme::MUTED),
        sizes: (paint.p(theme::ICON_TINY), paint.p(theme::HEADER_SPACES.1)),
    };
    paint.tagged_right(&tagged, (right, row.y, row.height))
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
    paint.ground(left);
    paint.ground(right);
    let panel = |panel: PanelId, icon: Icon| RailButton {
        icon,
        hit: Hit::Act(Action::Panel(panel, !editor.open(panel))),
        // Open, on the raised ground; open where the focus is, in the accent.
        tool: Tool {
            active: editor.open(panel),
            accented: editor.focused_open(panel),
            ..Tool::default()
        },
    };
    let lay = RailLay::new(paint.scale);
    // It opens what File › New… opens, the one window that makes a project or a document: the
    // same gesture as that row of the menu.
    let create = lay.top(left, 0);
    let new = Hit::Act(Action::Window(WindowKind::NewDocument, true));
    paint.note(create, new);
    let hovered = paint.ui.look(new) != crate::ui::Look::Resting;
    let look = paint.inputs.look;
    crate::widgets::ToolButton::draw_create(
        paint.canvas,
        (paint.text, &look),
        create.control(),
        hovered,
    );
    let left_top = [
        panel(PanelId::Palette, Icon::Create),
        panel(PanelId::Generation, Icon::Sparkle),
    ];
    for (rank, entry) in (1..).zip(&left_top) {
        paint.tool(
            lay.top(left, rank),
            entry.hit,
            entry.icon,
            ToolHost::Rail,
            entry.tool,
        );
    }
    let right_top = [
        panel(PanelId::SceneTree, Icon::Tree),
        panel(PanelId::Properties, Icon::Properties),
        panel(PanelId::Quality, Icon::Gauge),
        panel(PanelId::GameMode, Icon::Gamepad),
    ];
    for (rank, entry) in (0..).zip(&right_top) {
        paint.tool(
            lay.top(right, rank),
            entry.hit,
            entry.icon,
            ToolHost::Rail,
            entry.tool,
        );
    }
    for rail in [left, right] {
        let (x, y, width) = lay.rule(rail);
        paint.rule(x, y, width);
    }
    let left_bottom = [
        panel(PanelId::Files, Icon::Files),
        panel(PanelId::Library, Icon::Library),
    ];
    let right_bottom = [
        panel(PanelId::Log, Icon::Log),
        panel(PanelId::Problems, Icon::Alert),
        panel(PanelId::History, Icon::History),
    ];
    for (rail, buttons) in [(left, &left_bottom[..]), (right, &right_bottom[..])] {
        let count = i64::try_from(buttons.len()).unwrap_or_default();
        for (rank, entry) in (0..).zip(buttons) {
            let rect = lay.bottom(rail, (rank, count));
            paint.tool(rect, entry.hit, entry.icon, ToolHost::Rail, entry.tool);
        }
    }
}

/// Where the buttons of a rail lie, in pixels: their side, the room at the top and at the bottom
/// of the rail, the space between two, the room at each side of the rule after the first button
/// of the top group besides that space, the width of that rule and its height.
#[derive(Debug, Clone, Copy)]
struct RailLay {
    button: i64,
    end: i64,
    gap: i64,
    rule_room: i64,
    rule: i64,
    edge: i64,
}

impl RailLay {
    /// The rail at `scale` pixels to the point.
    fn new(scale: f64) -> Self {
        let (end, gap, rule_room, share) = theme::RAIL_SPACES;
        Self {
            button: theme::px(theme::RAIL_BUTTON, scale),
            end: theme::px(end, scale),
            gap: theme::px(gap, scale),
            rule_room: theme::px(rule_room, scale),
            rule: theme::px(theme::RAIL_BUTTON * share, scale),
            edge: theme::px(theme::EDGE, scale),
        }
    }

    /// The button `rank` of the top group of `rail`, the rule after its first.
    fn top(self, rail: Rect, rank: i64) -> Rect {
        let ruled = if rank > 0 {
            2 * self.rule_room + self.edge + self.gap
        } else {
            0
        };
        let y = rail.y + self.end + rank * (self.button + self.gap) + ruled;
        Rect::new(
            rail.x + (rail.width - self.button) / 2,
            y,
            self.button,
            self.button,
        )
    }

    /// The button `rank` of the `count` of the bottom group of `rail`, the last at its bottom.
    fn bottom(self, rail: Rect, (rank, count): (i64, i64)) -> Rect {
        let y = rail.bottom() - self.end - (count - rank) * (self.button + self.gap) + self.gap;
        Rect::new(
            rail.x + (rail.width - self.button) / 2,
            y,
            self.button,
            self.button,
        )
    }

    /// The rule after the first button of the top group of `rail`: its start, its top, its width.
    fn rule(self, rail: Rect) -> (i64, i64, i64) {
        let first = self.top(rail, 0);
        (
            rail.x + (rail.width - self.rule) / 2,
            first.bottom() + self.gap + self.rule_room,
            self.rule,
        )
    }
}

/// The glyph of the bridge of the agents in the status bar: the head of a robot, as the web
/// editor's.
const BRIDGE_GLYPH: Icon = Icon::Bot;

/// Paints the status bar at `rect` (§1.3): on its left, the buttons of the low zone and where
/// the browser is; on its right, the counts, the bridge of the agents, the history.
pub(crate) fn status(paint: &mut Paint<'_>, rect: Rect, state: &FrameState<'_>) {
    paint.ground(rect);
    let (sides, under, between, glyph_gap) = theme::STATUS_SPACES;
    let (sides, between, glyph_gap) = (paint.p(sides), paint.p(between), paint.p(glyph_gap));
    let line = status_line(rect, paint.p(under));
    let control = paint.p(theme::CONTROL);
    let small = paint.p(theme::ICON_TINY);
    let icon_y = line.y + (line.height - small) / 2;
    let mut x = rect.x + sides;
    for panel in [PanelId::Files, PanelId::Log] {
        let open = state.editor.open(panel);
        let words = paint.word(command::panel_title(panel));
        let width = small + glyph_gap + paint.width(Style::Label, words);
        let cell = status_button(line, (x, width), control);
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
        let tagged = crate::widgets::Tagged {
            glyph: (icon, ink),
            words: (words, Style::Label, ink),
            sizes: (small, glyph_gap),
        };
        paint.tagged(&tagged, (x, line.y, line.height), width);
        x += width + between;
    }
    for words in status_place(paint.language) {
        paint.write(
            (x, line.y, line.height),
            Style::Label,
            theme::MUTED,
            words,
            rect.width / 4,
        );
        x += paint.width(Style::Label, words);
    }
    // From the end, as the editor of the style lays them: the activity, the tasks, the
    // generations, the bridge, the counts. The activity and the generations open their flyout
    // over the bar; the list of the tasks waits for the engine's.
    let mut right = rect.right() - sides;
    // The activity: the journal, never silent; a button a control wide, its glyph in the middle.
    let history = status_button(line, (right - control, control), control);
    paint.note(history, Hit::Status(crate::ui::STATUS_ACTIVITY));
    paint.icon(
        Icon::History,
        (history.x + (control - small) / 2, icon_y),
        theme::ICON_TINY,
        theme::MUTED,
    );
    right = history.x - between;
    // The tasks under way, shown only while one runs (a world being made).
    if state.editor.making.is_some() {
        let tagged = crate::widgets::Tagged {
            glyph: (Icon::Gauge, theme::TEXT),
            words: (paint.word(Label::TaskOne), Style::Label, theme::TEXT),
            sizes: (small, glyph_gap),
        };
        let icon_x = paint.tagged_right(&tagged, (right, line.y, line.height));
        paint.note_inert(status_button(line, (icon_x, right - icon_x), control));
        right = icon_x - between;
    }
    // The generations under way, shown only while one runs: the one of example of the panel of
    // generation, while a key is in use; its words, its bar and its share, then the chevron.
    if crate::sample_data::ACCOUNTS
        .iter()
        .any(|account| account.active)
    {
        let words = paint.word(Label::JobsOne);
        let look = paint.inputs.look;
        let chevron_x = right - small;
        paint.icon(
            Icon::ChevronUp,
            (chevron_x, icon_y),
            theme::ICON_TINY,
            theme::MUTED,
        );
        // Its face at the measure of the status bar (§4.13): its words in its small text, muted,
        // its bar, its share.
        let width = crate::widgets::status_task_width(paint.text, &look, words);
        let face =
            crate::widgets::Rect::new(chevron_x - glyph_gap - width, line.y, width, line.height);
        crate::widgets::draw_status_task(
            paint.canvas,
            (paint.text, &look),
            face,
            (words, crate::sample_data::GENERATION_DONE),
        );
        paint.note(
            status_button(line, (face.x, right - face.x), control),
            Hit::Status(crate::ui::STATUS_JOBS),
        );
        right = face.x - between;
    }
    let bridge = crate::widgets::Tagged {
        glyph: (BRIDGE_GLYPH, theme::MUTED),
        words: (paint.word(Label::BridgeOff), Style::Label, theme::MUTED),
        sizes: (small, glyph_gap),
    };
    let icon_x = paint.tagged_right(&bridge, (right, line.y, line.height));
    right = icon_x - between;
    paint.write_right(
        (right, line.y, line.height),
        Style::Figures,
        theme::MUTED,
        state.counts,
    );
}

/// What the status bar says after its buttons, in `language`, as the web editor's: where the
/// project lies, then the file of the scene in front.
fn status_place(language: Language) -> [&'static str; 3] {
    [
        Label::Browser.text(language),
        " · ",
        crate::panels::SCENE_FILE,
    ]
}

/// The line of text of the status bar at `rect`: the bar less the gutter `under` under it (no
/// height of its own, no gutter over it).
fn status_line(rect: Rect, under: i64) -> Rect {
    Rect::new(rect.x, rect.y, rect.width, (rect.height - under).max(0))
}

/// A button of the status bar on `line`, from `x`, `width` wide: a control high, centred on the
/// line, over the gutters above and under it, so that the bar does not grow for it.
fn status_button(line: Rect, (x, width): (i64, i64), control: i64) -> Rect {
    Rect::new(x, line.y + (line.height - control) / 2, width, control)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Host;
    use crate::swarm::Swarm;

    /// The full screen is the system's (the button of the window, its menu): the header never
    /// draws a button for it, nor a place, a glyph or words for one; the settings end the header,
    /// a gutter in.
    #[test]
    fn the_header_carries_no_button_of_the_full_screen() {
        let ours = include_str!("shell.rs");
        let begun = ours.find("pub(crate) fn header(").unwrap_or(0);
        let body = &ours[begun..];
        let body = &body[..body.find("\n}\n").unwrap_or(body.len())];
        let lower = body.to_lowercase();
        for named in ["fullscreen", "full_screen", "full screen"] {
            assert!(
                !lower
                    .lines()
                    .filter(|line| !line.trim_start().starts_with("//"))
                    .any(|line| line.contains(named)),
                "the header names {named}"
            );
        }
        assert!(
            body.contains("rect.right() - paint.p(theme::GUTTER) - button"),
            "the settings end the header, a gutter in"
        );
        let icons = include_str!("icons.rs");
        assert!(!icons.contains("Fullscreen"), "no glyph of the full screen");
        let labels = include_str!("labels.rs");
        assert!(!labels.contains("Fullscreen"), "no words of its button");
    }

    /// The header as drawn at 1 and 2 pixels a point: the line of its content (the chooser of the
    /// project, the settings) has as much air under it, down to the end of the band, as over it,
    /// from the top of the window; the rails start right at the end of the band.
    /// The header painted at `scale` pixels a point over a window of 1440 by 900 points, the
    /// editor at its opening: its zones, the place of its readout, and where its settings and its
    /// chooser of the project are.
    fn painted_header(scale: f64) -> (crate::editor::Zones, ReadoutPlace, Rect, Rect) {
        let editor = Editor::new(crate::history::DEPTH);
        let size = ((1440.0 * scale) as u32, (900.0 * scale) as u32);
        let zones = crate::editor::arrange(size, scale, &editor, crate::editor::Sizes::OPENING);
        let text = crate::widgets::test_kit::text(scale);
        let mut canvas = crate::canvas::Canvas::with_capacity((size.0 * size.1) as usize);
        canvas.resize(size.0, size.1);
        let mut ui = crate::ui::Ui::new();
        let mut inputs = crate::ui::Inputs::new();
        inputs.look = crate::widgets::Look::chart(scale);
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
        let readout = header(&mut paint, zones.header, &state);
        let settings = ui.rect_of(Hit::Act(Action::Settings(true)));
        let (Some(settings), Some(project)) = (settings, ui.rect_of(Hit::Project)) else {
            panic!("the settings and the chooser of the project in the header");
        };
        (zones, readout, settings, project)
    }

    #[test]
    fn the_header_keeps_as_much_air_under_its_line_as_over_it_and_the_rails_start_at_its_end() {
        for scale in [1.0, 2.0] {
            let (zones, readout, settings, project) = painted_header(scale);
            assert_eq!(
                (project.y, project.bottom()),
                (settings.y, settings.bottom()),
                "one line"
            );
            let (over, under) = (settings.y, zones.header.bottom() - settings.bottom());
            assert_eq!(
                over, under,
                "the air over the line and under it, at {scale}"
            );
            // The readout shares the middle of the line.
            assert_eq!(
                2 * readout.y + readout.height,
                settings.y + settings.bottom()
            );
            for rail in [zones.left_rail, zones.right_rail] {
                assert_eq!(rail.y, zones.header.bottom(), "the rail at {scale}");
            }
        }
    }

    /// The row the three buttons of the system are centred in has the middle of the line the
    /// header draws its content on, at 1 and 2 pixels a point; the first button starts where the
    /// buttons of the rails start.
    #[test]
    fn the_buttons_of_the_system_are_centred_on_the_line_of_the_content_of_the_header() {
        for scale in [1.0, 2.0] {
            let (zones, readout, settings, _) = painted_header(scale);
            let row = crate::system_buttons::row(scale);
            let middle = (row.top_pt + row.height_pt / 2.0) * scale;
            let content = (settings.y + settings.bottom()) as f64 / 2.0;
            assert_eq!(middle, content, "the middle of the row at {scale}");
            assert_eq!(
                middle,
                (2 * readout.y + readout.height) as f64 / 2.0,
                "the middle of the readout at {scale}"
            );
            assert!(row.top_pt * scale >= zones.header.y as f64);
            assert!((row.top_pt + row.height_pt) * scale <= zones.header.bottom() as f64);
            let rail = zones.left_rail;
            let rail_button = theme::px(theme::RAIL_BUTTON, scale);
            assert_eq!(
                row.left_pt * scale,
                (rail.x + (rail.width - rail_button) / 2) as f64,
                "the first button where the buttons of the rail start, at {scale}"
            );
        }
    }

    #[test]
    fn the_status_bar_is_its_line_of_small_text_over_a_gutter_and_its_buttons_overhang_it() {
        // As the web editor measures it: 22.5 high, its line of 16.5 over a gutter of 6, its
        // sides 14 in, 12 between two parts, 6 between a glyph and its words.
        assert_eq!(theme::STATUS_BAR, 16.5 + theme::STATUS_SPACES.1);
        assert_eq!(theme::STATUS_SPACES, (14.0, 6.0, 12.0, 6.0));
        let scale = 2.0;
        let height = theme::px(theme::STATUS_BAR, scale);
        let under = theme::px(theme::STATUS_SPACES.1, scale);
        assert_eq!((height, under), (45, 12));
        let rect = Rect::new(0, 855, 2880, height);
        let line = status_line(rect, under);
        assert_eq!((line.y, line.height), (855, 33), "the bar less its gutter");
        // A button: a control high, centred on the line, over the gutters above and under it.
        let control = theme::px(theme::CONTROL, scale);
        let button = status_button(line, (28, 100), control);
        assert_eq!((button.x, button.width, button.height), (28, 100, control));
        let middle = |top: i64, height: i64| 2 * top + height;
        assert!((middle(button.y, button.height) - middle(line.y, line.height)).abs() <= 1);
        assert!(button.y < rect.y && button.y + button.height > line.y + line.height);
    }

    #[test]
    fn a_rail_lays_its_buttons_6_in_8_apart_and_a_rule_after_the_first_as_the_web_editor_s() {
        // As the web editor measures it at 1440 by 900: the rail from 46, its first button at 52,
        // the rule 28.8 wide at 100 and 9.6 in, the next button at 113, then one each 44; the last
        // of its bottom group 6 over its end.
        let lay = RailLay::new(1.0);
        let rail = Rect::new(0, 46, 48, 832);
        let tops: Vec<(i64, i64)> = (0..4)
            .map(|rank| lay.top(rail, rank))
            .map(|button| (button.x, button.y))
            .collect();
        assert_eq!(tops, [(6, 52), (6, 113), (6, 157), (6, 201)]);
        assert_eq!(lay.top(rail, 0).width, 36);
        assert_eq!(lay.rule(rail), (9, 100, 29));
        let bottoms: Vec<i64> = (0..3).map(|rank| lay.bottom(rail, (rank, 3)).y).collect();
        assert_eq!(
            bottoms,
            [
                rail.bottom() - 6 - 124,
                rail.bottom() - 86,
                rail.bottom() - 42
            ]
        );
        // The « + » under the pointer or held: the darker green of creation.
        assert_eq!(theme::CREATE_HOVER, crate::canvas::rgb(14, 146, 0));
        // The rule is one point high: two pixels at two pixels to the point, the next button
        // lower by as much.
        let sharp = RailLay::new(2.0);
        assert_eq!(sharp.edge, 2);
        assert_eq!(sharp.top(Rect::new(0, 92, 96, 1664), 1).y, 92 + 2 * 67);
    }

    #[test]
    fn the_menu_of_the_project_lists_the_projects_then_closing_then_making_opening_and_managing() {
        // As the web editor's: the projects (the one open ticked), a rule, close the project, a
        // rule, make one, open one, manage them; each line with its glyph, no heading.
        let recent = ["Other".to_owned()];
        let (lines, count) = project_lines(Language::French, ("sample-project", &recent));
        // A line: its words, its glyph, its tick, whether it is greyed; none for a rule.
        type Seen<'a> = Option<(&'a str, Option<Icon>, Option<bool>, bool)>;
        let seen: Vec<Seen<'_>> = lines[..count]
            .iter()
            .map(|line| match line {
                MenuEntry::Item(item) => Some((
                    item.label,
                    item.icon.map(|(icon, _)| icon),
                    item.tick,
                    item.disabled,
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            seen,
            [
                Some(("sample-project", Some(Icon::Folder), Some(true), false)),
                Some(("Other", Some(Icon::Folder), Some(false), true)),
                None,
                Some(("Fermer le projet", Some(Icon::FolderRemove), None, true)),
                None,
                Some(("Créer un projet", Some(Icon::FolderPlus), None, false)),
                Some(("Ouvrir un projet", Some(Icon::FolderOpen), None, false)),
                Some(("Gérer les projets…", Some(Icon::FolderStack), None, true)),
            ]
        );
        let new = Some(ProjectAsk::Play(Action::Window(
            WindowKind::NewDocument,
            true,
        )));
        assert_eq!(project_ask(5, 1), new);
        assert_eq!(project_ask(6, 1), Some(ProjectAsk::Folder));
        assert_eq!(project_ask(7, 1), None);
        assert_eq!(project_ask(3, 1), None);
    }

    #[test]
    fn each_line_of_the_menu_of_the_project_lies_where_the_menu_finds_it() {
        // Its rules are thinner than a line: a line after them is not a pitch of lines lower.
        let look = crate::widgets::Look::chart(2.0);
        let recent = ["Other".to_owned()];
        let (lines, count) = project_lines(Language::French, ("sample-project", &recent));
        let lines = &lines[..count];
        let mut menu = crate::widgets::Menu::default();
        menu.open_under(crate::widgets::Rect::new(0, 0, 200, 40), None);
        let size = (400, 600);
        for (index, line) in lines.iter().enumerate() {
            let row = menu.line_rect(&look, lines, (size, index));
            let middle = row.map(|row| ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32));
            let found = middle.and_then(|point| menu.line_at(&look, lines, (size, point)));
            match line {
                MenuEntry::Separator => assert_eq!(found, None, "the rule {index}"),
                _ => assert_eq!(found.map(|(at, _)| at), Some(index), "the line {index}"),
            }
        }
        // A pitch of lines from the top does not find « Ouvrir un projet » past two rules.
        let pitched = (look.menu_padding + 6 * look.control + look.control / 2) as f32;
        let found = menu.line_at(&look, lines, (size, (100.0, pitched)));
        assert_ne!(found.map(|(at, _)| at), Some(6));
    }

    #[test]
    fn the_readout_of_the_header_is_written_in_13_points_as_the_web_editor_s() {
        assert_eq!(READOUT_STYLE, Style::Gauge);
    }

    #[test]
    fn the_right_of_the_header_keeps_12_between_its_parts_4_after_a_glyph_and_its_wheel_says_what_it_opens()
     {
        // `01-en-tete.md`: the readout 12 before the project, the scene 12 after it, its glyph 4
        // before « Main »; the bubble of the wheel, word for word.
        assert_eq!(theme::HEADER_SPACES, (12.0, 4.0));
        assert_eq!(
            Label::SetHelp.text(Language::French),
            "Ouvre les réglages : l’image, le projet, l’éditeur, les raccourcis du clavier et la \
             souris."
        );
    }

    #[test]
    fn the_status_bar_says_where_the_project_lies_then_the_file_of_the_scene() {
        // `07-panneaux.md`: « Navigateur · Scenes/Main.scene.json », never the project's name.
        assert_eq!(
            status_place(Language::French).concat(),
            "Navigateur · Scenes/Main.scene.json"
        );
    }

    #[test]
    fn the_bridge_of_the_agents_wears_the_head_of_a_robot() {
        assert_eq!(BRIDGE_GLYPH, Icon::Bot);
    }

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
        let rows = MENUS.iter().enumerate().flat_map(|(menu, (_, lines))| {
            lines
                .iter()
                .enumerate()
                .flat_map(move |(place, line)| match line.row {
                    Row::Sub(hung) => hung.iter().map(|one| (menu, place, one.row)).collect(),
                    row => vec![(menu, place, row)],
                })
        });
        for (menu, place, row) in rows {
            let row = &row;
            let Some(action) = row.action(&session.editor) else {
                // A box of the system is asked, not a command played.
                assert!(
                    matches!(
                        row,
                        Row::Inert
                            | Row::Switch(_)
                            | Row::Heading
                            | Row::Separator
                            | Row::Import
                            | Row::SaveAs
                            | Row::About
                            | Row::Sub(_)
                    ),
                    "the row {place} of the menu {menu} plays nothing"
                );
                continue;
            };
            // Closing the editor asks the window: named, not played.
            if matches!(action, Action::Quit) {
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
        assert!(played >= 10, "{played} rows played");
    }
}

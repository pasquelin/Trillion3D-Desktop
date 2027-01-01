//! The frame of the editor around its panels: the header (the mark, then at its end the readout
//! of the engine, the project, the scene and the settings), the two rails of icons, the status
//! bar, and the table of the menus. The menus are never drawn in the window: the table feeds
//! the menus of the system (`sysmenu.rs`), and each of their rows plays a command of the
//! registry.

use crate::command::{self, Action};
use crate::labels::{Label, Language};
use crate::layout::Layout;
use crate::session::{Editor, PanelId, PanelZone, WindowKind};
use crate::space::ViewSide;
use crate::theme;
use crate::ui::{Hit, Paint, Rect, Tool};
use t3dd_controls::canvas::Pixel;
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Style;
use t3dd_controls::widgets::{
    MenuEntry, MenuItem, StatusItem, ToolHost, WindowButton, WindowButtonLook, WindowHead,
};
use t3dd_system_ui::DrawnButtons;

/// What a row of a menu does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Row {
    /// Plays an action.
    Act(Action),
    /// Shows a panel (back on its rail, open); ticked while its icon is on its rail.
    Panel(PanelId),
    /// The window of settings opened on the page of the shortcuts.
    Shortcuts,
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
    /// File › Recent documents: a row whose rows hang to its right, the documents of the project
    /// opened last, the most recent first, which no table lists (`crate::sysmenu`); a click on
    /// one opens it again.
    Recent,
    /// Asks the system's box for the folder of a project, opened by `editor.project.open`.
    OpenProject,
    /// The page of the window of a new document that makes a project.
    NewProject,
    /// Asks the system's box for the file of a scene, opened by `editor.scene.open`; one out of the
    /// project asks how first.
    OpenFile,
    /// Saves the scene into its file by `editor.scene.save`; one without a file asks the system's
    /// box for one first, as « Save as » does.
    Save,
    /// Asks the system's box for the file the scene is saved to, by `editor.scene.save_as`.
    SaveAs,
    /// File › Recent projects: a row whose rows hang to its right, the projects opened, the most
    /// recent first (`editor.recent_projects_most` of them, kept from one opening to the next); a
    /// click on one opens it again by `editor.project.open`.
    RecentProjects,
    /// Window › Show › Engine statistics: shows or hides the panel of measures over the view, by its
    /// setting (`debug_panel.visible`); ticked while it is shown.
    Measures,
    /// Tools › Debug: a row whose rows hang to its right, the calibrator and every test scene of
    /// the catalogue (`crate::calibrator::MENU`, `011-affichage-a-l-ecran-et-latence`, A1.2 A).
    Debug,
}

/// A row of a menu: what it does, its words and its keys, as the editor of the style has them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Line {
    pub(crate) row: Row,
    pub(crate) words: Label,
    /// The digit its words hold (`{}`), for a row of a bookmark.
    pub(crate) digit: Option<u8>,
    /// The keys of a row that plays no action of the shortcuts of the session, written as the
    /// editor of the style writes them (`Shift+Meta+KeyS`): those of a box of the system, and those
    /// a row the engine cannot play yet keeps for itself (no other action ever plays them); empty
    /// when it has none. A row that plays an action has none here: its keys are the shortcuts' of
    /// the session, written once in `command.rs`.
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

/// A row that plays `action`, its keys those of the shortcuts of the session.
const fn act(action: Action, words: Label) -> Line {
    does(Row::Act(action), words, "")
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
    inert(Label::SetupAvatar, ""),
    inert(Label::DocumentScript, ""),
];

/// Window › Show: the game view, the immersive view, then what the view draws.
const SHOW: &[Line] = &[
    switch(Label::MenuGameView, false, "Shift+KeyG"),
    switch(Label::MenuImmersive, false, "Ctrl+F11"),
    act(Action::ToggleMaximize, Label::MenuMaximize),
    switch(Label::MenuGrid, true, ""),
    does(Row::Measures, Label::RowStats, ""),
    switch(Label::ViewIcons, true, ""),
    switch(Label::GroupVolumes, true, ""),
    switch(Label::MenuFlagBounds, false, ""),
    switch(Label::MenuFlagFog, true, ""),
    switch(Label::QualityImageEffects, true, ""),
    switch(Label::MenuFlagAxes, true, ""),
];

/// Fixed (structure): the sides the camera looks from.
const VIEWS: &[Line] = &[
    act(Action::View(ViewSide::Front), Label::ViewFront),
    act(Action::View(ViewSide::Back), Label::ViewBack),
    act(Action::View(ViewSide::Right), Label::ViewRight),
    act(Action::View(ViewSide::Left), Label::ViewLeft),
    act(Action::View(ViewSide::Top), Label::ViewTop),
    act(Action::View(ViewSide::Bottom), Label::ViewBottom),
];

/// Fixed (structure): window › Set bookmark: Control and a digit.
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

/// Fixed (structure): window › Jump to bookmark: the digit alone, then the row that clears them all.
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

/// Fixed (structure): the count of the menus of the bar, the menu of the application first.
pub(crate) const MENU_COUNT: usize = 8;

/// The menus, in the order of the bar, as the editor of the style has them with the scene in
/// front: their titles and their rows. The first is the menu of the application, to which the
/// system adds the row that quits, where it keeps it.
pub(crate) const MENUS: [(Label, &[Line]); MENU_COUNT] = [
    (
        Label::Brand,
        &[
            act(Action::Window(WindowKind::About, true), Label::MenuAbout),
            RULE,
            does(Row::Shortcuts, Label::MenuShortcuts, ""),
            RULE,
            act(Action::Quit, Label::Quit),
        ],
    ),
    (
        Label::MenuFile,
        &[
            act(
                Action::Window(WindowKind::NewDocument, true),
                Label::MenuNewDocument,
            ),
            does(Row::NewProject, Label::ProjectNew, "Alt+Meta+KeyN"),
            sub(Label::MenuNewFile, NEW_FILE),
            RULE,
            does(Row::OpenProject, Label::OpenProject, "Meta+KeyO"),
            does(Row::OpenFile, Label::MenuOpenFile, "Shift+Meta+KeyO"),
            does(Row::RecentProjects, Label::RecentProjects, ""),
            inert(Label::ProjectOpenFolder, ""),
            // After the rows that open, as the web editor sets it.
            does(Row::Recent, Label::HomeRecent, ""),
            inert(Label::MenuImportProject, ""),
            RULE,
            does(Row::Save, Label::Save, "Meta+KeyS"),
            does(Row::SaveAs, Label::SaveSceneAs, "Shift+Meta+KeyS"),
            RULE,
            inert(Label::ImportFiles, "Meta+KeyI"),
            RULE,
            act(Action::Settings(true), Label::SetTitle),
            act(Action::ProjectClose, Label::ProjectClose),
        ],
    ),
    (
        Label::MenuEdit,
        &[
            act(Action::Undo, Label::Undo),
            act(Action::Redo, Label::Redo),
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
            act(Action::Remove, Label::Delete),
            RULE,
            act(Action::ChooseAll, Label::MenuSelectAll),
            inert(Label::MenuSelectChildren, "Ctrl+Alt+KeyD"),
            inert(Label::MenuSelectDescendants, "Shift+Meta+KeyD"),
            inert(Label::MenuSelectSameKind, "Shift+Meta+KeyA"),
            act(Action::ChooseNone, Label::MenuDeselect),
            inert(Label::MenuFindInFiles, "Meta+KeyB"),
            RULE,
            act(
                Action::Window(WindowKind::Modules, true),
                Label::MenuModules,
            ),
        ],
    ),
    // A heading per family, then what it places.
    (
        Label::MenuEntity,
        &[
            heading(Label::GroupShapes),
            act(Action::CreateBox, Label::NewCube),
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
            panel(PanelId::GameSetup),
            panel(PanelId::Debug),
            panel(PanelId::Files),
            panel(PanelId::Library),
            panel(PanelId::Log),
            panel(PanelId::Problems),
            panel(PanelId::History),
            RULE,
            act(Action::FrameChosen, Label::MenuFrame),
            sub(Label::MenuViews, VIEWS),
            act(Action::ToggleWalk, Label::MenuWalk),
            switch(Label::MenuFollow, false, "Shift+KeyF"),
            inert(Label::MenuViewThrough, "Shift+Meta+KeyP"),
            switch(Label::MenuProjection, false, "KeyO"),
            inert(Label::MenuIsolate, "Slash"),
            act(Action::HideChosen, Label::MenuHide),
            inert(Label::MenuShowAll, "Alt+KeyH"),
            act(Action::ToolSelect, Label::ToolSelect),
            act(Action::ToolMove, Label::ToolMove),
            act(Action::ToolRotate, Label::ToolRotate),
            act(Action::ToolScale, Label::FieldScale),
            switch(Label::MenuLocalSpace, false, "KeyL"),
            act(Action::ToggleSnapping, Label::MenuSnapping),
            switch(Label::MenuRealtimeAudio, false, ""),
            switch(Label::MenuRealtime, false, ""),
            sub(Label::MenuShow, SHOW),
            sub(Label::MenuBookmarkSet, MARK_SET),
            sub(Label::MenuBookmarkJump, MARK_JUMP),
            RULE,
            act(Action::ResetLayout, Label::MenuResetLayout),
        ],
    ),
    (
        Label::MenuTools,
        &[
            inert(Label::MenuPlay, "Meta+Enter"),
            inert(Label::MenuStop, ""),
            inert(Label::CheckScripts, ""),
            RULE,
            act(Action::ConnectAi, Label::MenuMcp),
            inert(Label::MenuListActions, ""),
            RULE,
            does(Row::Debug, Label::MenuDebug, ""),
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
            act(Action::Window(WindowKind::Licences, true), Label::Licences),
        ],
    ),
];

impl Row {
    /// The action it plays, if any.
    pub(crate) fn action(self) -> Option<Action> {
        match self {
            Self::Act(action) => Some(action),
            // A panel is never lost: its row puts its icon back on its rail and opens it.
            Self::Panel(panel) => Some(Action::PanelShow(panel)),
            // The window of settings, on the page of the shortcuts.
            Self::Shortcuts => Some(Action::SettingsPage(crate::sample_data::PageId::Shortcuts)),
            Self::Inert
            | Self::Switch(_)
            | Self::Heading
            | Self::Separator
            | Self::Sub(_)
            | Self::Recent
            | Self::OpenProject
            | Self::NewProject
            | Self::OpenFile
            | Self::Save
            | Self::SaveAs
            | Self::RecentProjects
            | Self::Measures
            | Self::Debug => None,
        }
    }

    /// Whether it is ticked, if it can be.
    pub(crate) fn ticked(self, editor: &Editor) -> Option<bool> {
        match self {
            Self::Panel(panel) => Some(editor.kept().layout.railed(panel)),
            Self::Act(Action::ToggleMaximize) => Some(editor.maximized()),
            Self::Act(Action::ToggleWalk) => Some(editor.walking),
            Self::Act(Action::ToggleSnapping) => Some(editor.kept().snapping),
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

    /// Its words in `language` as `editor` stands: the row of a panel in a window of its own
    /// says so, the menu of the system having no other mark than its tick.
    pub(crate) fn text_now(&self, language: Language, editor: &Editor) -> String {
        match self.row {
            Row::Panel(panel) if editor.kept().layout.window(panel).is_some() => {
                let mut out = String::new();
                let title = self.words.text(language);
                crate::labels::fill(&mut out, Label::PanelInWindow.text(language), &[title]);
                out
            }
            _ => self.text(language),
        }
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
    /// Whether the entry point of the host serves: what the status bar says of the bridge.
    pub(crate) link_open: bool,
    /// Whether an AI has the accord of the person for the session.
    pub(crate) accord: bool,
    /// The buttons of the window the header draws, where the system draws none in it.
    pub(crate) buttons: Option<DrawnButtons>,
    /// The readout of the engine, written over the header once it is painted: the tabs of the
    /// projects end before it.
    pub(crate) readout: &'a crate::readout::Words,
}

/// Draws the `buttons` of the window in its header, each where the module `system_ui` put it, by the one
/// drawing of the controls: where the header ends before those of its right end.
fn window_buttons(paint: &mut Paint<'_>, buttons: &DrawnButtons, end: i64) -> i64 {
    let look = paint.inputs.look;
    let scale = paint.scale;
    let rect_px = |rect: t3dd_math::Rect| {
        let px = |points: f64| (points * scale).round() as i64;
        let (x, y) = (px(rect.left), px(rect.top));
        Rect::new(x, y, px(rect.right()) - x, px(rect.top + rect.height) - y)
    };
    for one in buttons.buttons.iter().flatten() {
        let button = match one.button {
            t3dd_platform::WindowButton::Close => WindowButton::Close,
            t3dd_platform::WindowButton::Minimize => WindowButton::Minimize,
            t3dd_platform::WindowButton::Maximize => WindowButton::Zoom,
        };
        let how = WindowButtonLook {
            hovered: buttons.hovered == Some(one.button),
            pressed: buttons.pressed == Some(one.button),
            unfocused: !buttons.focused,
            restores: buttons.restores,
        };
        button.draw(paint.canvas, (paint.text, &look), rect_px(one.rect_pt), how);
    }
    let right = buttons.group(t3dd_platform::HeaderSide::Right);
    right.map_or(end, |group| rect_px(group).x.min(end))
}

/// Fixed (structure): the lines of the menu of the chooser of the project.
const PROJECT_LINES: usize = 7;

/// Fixed (structure): the line of the menu of the chooser of the project that closes the one open.
const PROJECT_CLOSE_LINE: usize = 2;

/// Fixed (structure): the line of the menu of the chooser of the project that opens the window of
/// them all.
const PROJECT_MANAGE_LINE: usize = 6;

/// Fixed (structure): the line of the menu of the chooser of the project that makes one.
pub(crate) const PROJECT_CREATE_LINE: usize = 4;

/// Fixed (structure): the line of the menu of the chooser of the project that opens one, by the
/// system's box of folders.
pub(crate) const PROJECT_OPEN_LINE: usize = 5;

/// The projects of `recent` the menu of the chooser offers beside the one `open`, by the line each
/// comes at.
fn other_projects<'a>(
    recent: &'a [String],
    open: &'a std::path::Path,
) -> impl Iterator<Item = (usize, &'a String)> {
    let others = recent.iter().filter(move |folder| {
        !crate::command::commands::same_folder(std::path::Path::new(folder.as_str()), open)
    });
    // Past the lines of the menu, after a rule.
    (PROJECT_LINES + 1..).zip(others)
}

/// The folder of the project the line `line` of the menu of the chooser changes to: one opened
/// before (`recent`), `open` left out; none for another line.
pub(crate) fn project_chosen<'a>(
    line: usize,
    (recent, open): (&'a [String], &'a std::path::Path),
) -> Option<&'a String> {
    other_projects(recent, open)
        .find(|(at, _)| *at == line)
        .map(|(_, folder)| folder)
}

/// The lines of the menu of the chooser of the project: the project open (`project`, ticked);
/// closing it, between two rules; making one, opening one (the system's box of folders, then
/// `editor.project.open`), the window of them all; then, under a rule, the projects opened before
/// (`recent`, the one in `open` left out), a click changing to one.
pub(crate) fn project_lines<'a>(
    language: Language,
    project: &'a str,
    (recent, open): (&'a [String], &'a std::path::Path),
) -> Vec<MenuEntry<'a>> {
    let item = |label: Label, icon: Icon, disabled: bool| {
        MenuEntry::Item(MenuItem {
            icon: Some((icon, None)),
            disabled,
            ..MenuItem::new(label.text(language))
        })
    };
    let own: [_; PROJECT_LINES] = [
        MenuEntry::Item(MenuItem {
            tick: Some(true),
            icon: Some((Icon::Folder, None)),
            ..MenuItem::new(project)
        }),
        MenuEntry::Separator,
        item(Label::ProjectCloseOpen, Icon::FolderRemove, false),
        MenuEntry::Separator,
        item(Label::ProjectCreate, Icon::FolderPlus, false),
        item(Label::ProjectOpen, Icon::FolderOpen, false),
        item(Label::ProjectManage, Icon::FolderStack, false),
    ];
    let others = other_projects(recent, open).map(|(_, folder)| {
        let name = std::path::Path::new(folder).file_name();
        MenuEntry::Item(MenuItem {
            icon: Some((Icon::Folder, None)),
            ..MenuItem::new(name.and_then(|name| name.to_str()).unwrap_or(folder))
        })
    });
    let mut lines = Vec::from(own);
    lines.push(MenuEntry::Separator);
    lines.extend(others);
    // No rule under which nothing comes.
    if lines.len() == PROJECT_LINES + 1 {
        lines.pop();
    }
    lines
}

/// The command the line `line` of the menu of the chooser of the project plays, if any: closing the
/// project open, the window of a new document to make one, the window of them all.
pub(crate) fn project_action(line: usize) -> Option<Action> {
    match line {
        PROJECT_CLOSE_LINE => Some(Action::ProjectClose),
        PROJECT_MANAGE_LINE => Some(Action::Window(WindowKind::Projects, true)),
        _ => None,
    }
}

/// Paints the header at `rect` (§1.3): the mark, and at its end the project, the scene and the
/// settings; gives where the readout goes, before the project. What the window of the system
/// offers (full screen, minimize, close, quit, the menus) is not drawn again; where it offers no
/// button in this header, `state.buttons` are drawn.
pub(crate) fn header(paint: &mut Paint<'_>, rect: Rect, state: &FrameState<'_>) -> ReadoutPlace {
    paint.ground(rect);
    let look = paint.inputs.look;
    // The head of the main window, without a title, the whole band (`theme::header_band` is its
    // height): in the editor of the style its start holds the menus alone, which are the system's
    // here (its bar of menus); the buttons of the window are the system's, at its start, or those
    // the module `system_ui` places.
    WindowHead::MAIN.draw(paint.canvas, (paint.text, &look), rect.w, "");
    // At the end, a gutter in, as the header begins: the settings (8 after the scene), the scene
    // (12 after the project), the project, the readout (12 before it), as the editor of the style
    // lays them. No button of the full screen: the system's window has it.
    // The line of the content, centred in the band.
    let (air, button) = theme::header_line(paint.scale);
    let line_y = rect.y + air;
    // Where the system draws no button in the header, those of the window come first at its end.
    let rect = match &state.buttons {
        Some(buttons) => {
            let end = window_buttons(paint, buttons, rect.right());
            Rect::new(rect.x, rect.y, end - rect.x, rect.h)
        }
        None => rect,
    };
    let settings = Rect::new(
        rect.right() - paint.p(theme::chart().gutter) - button,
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
    let mut right = settings.x - paint.p(theme::chart().gap);
    let scene_end = right;
    let (between, glyph_gap) = (
        paint.p(theme::chart().header_spaces.0),
        paint.p(theme::chart().header_spaces.1),
    );
    // The scene not saved since its last edit: the mark of a document not saved after its name.
    if state.editor.history.unsaved() {
        let look = paint.inputs.look;
        let mark = look.modified_mark;
        t3dd_controls::widgets::draw_unsaved_mark(
            paint.canvas,
            &look,
            (right - mark, rect.middle().1),
        );
        right -= mark + glyph_gap;
    }
    // The scene wears the glyph and the colour of its kind; its name muted, as the project's.
    right = labelled(
        paint,
        (right, rect),
        state.scene,
        (Icon::Scene, theme::chart().tint_scene),
    );
    // Its glyph, its name and its mark: its bubble says its file.
    paint.note(
        Rect::new(right, rect.y, scene_end - right, rect.h),
        Hit::Scene,
    );
    right -= between;
    // The chooser of the project, a flat button of the title bar with the glyph of a folder,
    // whose menu opens in a window of the system.
    let look = paint.inputs.look;
    let width =
        t3dd_controls::widgets::MenuButton::flat_width(paint.text, &look, (true, state.project));
    let chooser = Rect::new(right - width, line_y, width, button);
    paint.note(chooser, Hit::Project);
    paint.inputs.project_menu.draw_flat_with(
        paint.canvas,
        (paint.text, &look),
        chooser,
        (Some(Icon::Folder), state.project),
    );
    // The readout, a button of the header as the chooser: on its line, as high.
    let place = ReadoutPlace {
        right: chooser.x - between,
        y: line_y,
        height: button,
    };
    let readout = readout_figures((paint.text, &look), state.readout).1;
    project_tabs(paint, rect, (place, readout), state);
    place
}

/// The tabs of the projects open, once there are two: from the buttons of the window to the middle of
/// the header `rect`, or to the readout, `width` wide at `place`, which is on the same line.
fn project_tabs(
    paint: &mut Paint<'_>,
    rect: Rect,
    (place, width): (ReadoutPlace, i64),
    state: &FrameState<'_>,
) {
    if !paint.inputs.project_tabs.shown() {
        return;
    }
    let look = paint.inputs.look;
    let drawn = state
        .buttons
        .as_ref()
        .and_then(|buttons| buttons.group(t3dd_platform::HeaderSide::Left))
        .map_or(0, |group| {
            (group.right() * paint.scale).ceil() as i64 + look.gap
        });
    let start = rect.x + look.window_title_room.max(drawn);
    let end = (rect.middle().0 as i64).min(place.right - width) - look.gap;
    let band = Rect::new(start, place.y, end - start, place.height);
    if band.w <= 0 {
        return;
    }
    paint.note(band, Hit::ProjectTabs);
    let tabs = &paint.inputs.project_tabs;
    tabs.draw(paint.canvas, (paint.text, &look), band);
}

/// Where the readout of the engine ends in the header, at the right of its row, on the line of
/// its buttons: it is written over each image as it changes ([`draw_readout`]), never painted with
/// the rest of the header.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadoutPlace {
    pub(crate) right: i64,
    pub(crate) y: i64,
    pub(crate) height: i64,
}

/// Fixed (structure): the parts of a figure of the readout: the words before its number, its
/// number, the words after it.
const FIGURE_PARTS: usize = 3;

/// A figure of the readout of the header as laid: its words in three parts, before its number,
/// its number and after it, each with its width, measured once (empty: its room kept, nothing
/// written); where its room starts from the start of the figures and the room it takes; and
/// whether the rule of a bar is drawn before it, parting it from the figure before (the room of
/// the rule is kept before every figure but the first).
#[derive(Debug, Clone, Copy, Default)]
struct ReadoutFigure<'w> {
    parts: [(&'w str, i64); FIGURE_PARTS],
    at: i64,
    room: i64,
    ruled: bool,
}

/// The width words in `parts` take, the sum of their widths.
fn written_width(parts: &[(&str, i64)]) -> i64 {
    parts.iter().map(|(_, width)| width).sum()
}

/// The figures of the readout of the header `words` writes, in their order (one not shown takes
/// no room), and the width they take: each in the room of the wider of its usual reading and of
/// its parts as written, its words set at its end, so that its unit and the rules never move while
/// it reads no wider, image after image; the rule of a bar between two figures shown. While the
/// images a second show without a time of an image yet, the room of the time is kept, empty, no
/// rule drawn before it. Each part is measured here once, never again to write it.
fn readout_figures<'w>(
    (text, look): (&t3dd_controls::text::Text, &t3dd_controls::widgets::Look),
    words: &'w crate::readout::Words,
) -> ([ReadoutFigure<'w>; crate::readout::FIGURES], i64) {
    let mut laid = [ReadoutFigure::default(); crate::readout::FIGURES];
    let mut width = 0;
    let rate_shown = !words.rate.is_empty();
    for (index, (line, usual)) in words.figures().into_iter().enumerate() {
        if line.0.is_empty() && !(index == 1 && rate_shown) {
            continue;
        }
        let parted = width > 0;
        if parted {
            width += t3dd_controls::widgets::Rule::parting_length(look);
        }
        let parts = readout_parts(text, line);
        let room = written_width(&readout_parts(text, usual)).max(written_width(&parts));
        laid[index] = ReadoutFigure {
            parts,
            at: width,
            room,
            ruled: parted && !line.0.is_empty(),
        };
        width += room;
    }
    (laid, width)
}

/// The three parts of the words of a figure of the readout whose number lies at `start`..`end`
/// (before it, it, after it), each with its width: the figure and its usual reading measured
/// alike, part by part as they are written.
fn readout_parts<'w>(
    text: &t3dd_controls::text::Text,
    (line, (start, end)): crate::readout::Numbered<'w>,
) -> [(&'w str, i64); FIGURE_PARTS] {
    [
        line.get(..start).unwrap_or_default(),
        line.get(start..end).unwrap_or_default(),
        line.get(end..).unwrap_or_default(),
    ]
    .map(|part| (part, text.width(READOUT_STYLE, part)))
}

/// Writes the readout of the engine at its places of `canvas`, over the header and the status bar
/// painted without it: in the header, the button of a header (the component) that writes its
/// figures ([`readout_figures`]), `words.rate`, `words.work` (the time of an image) and
/// `words.memory`, parted by the rule of a bar, no glyph before them; the number of the first two
/// in `ink`, one for both, that of the memory in the colour of text, their words muted; ending at
/// `header`, raised as `shown` says (under the pointer, held); `words.status` (muted) ending at
/// `status`. Where the button lies. Cost: a few lines of text, drawn once already; no allocation.
pub(crate) fn draw_readout(
    canvas: &mut t3dd_controls::canvas::Canvas,
    (text, look): (&t3dd_controls::text::Text, &t3dd_controls::widgets::Look),
    (header, status): (ReadoutPlace, ReadoutPlace),
    (words, ink): (&crate::readout::Words, Pixel),
    shown: crate::ui::Look,
) -> Rect {
    t3dd_controls::widgets::Words::write_right(
        canvas,
        text,
        (status.right, status.y, status.height),
        (Style::Figures, theme::chart().muted),
        &words.status,
    );
    let (figures, wide) = readout_figures((text, look), words);
    let room = look.labelled_tool.0;
    let width =
        t3dd_controls::widgets::ToolButton::labelled_width(text, look, (READOUT_STYLE, ""), false)
            + wide;
    let rect = Rect::new(header.right - width, header.y, width, header.height);
    t3dd_controls::widgets::ToolButton::draw_labelled(
        canvas,
        (text, look),
        (None, rect),
        (READOUT_STYLE, ""),
        &shown.button(),
        (shown == crate::ui::Look::Pressed, Some(ink)),
    );
    // Each figure at the end of its room, inside the button's margins, the rule before it.
    let numbers = [ink, ink, look.text];
    let rule = t3dd_controls::widgets::Rule::parting_length(look);
    for (figure, number_ink) in figures.into_iter().zip(numbers) {
        if figure.room == 0 {
            continue;
        }
        let at = rect.x + room + figure.at;
        if figure.ruled {
            let place = Rect::new(at - rule, header.y, rule, header.height);
            t3dd_controls::widgets::Rule::parting(
                canvas,
                look,
                place,
                t3dd_controls::widgets::Lay::Row,
            );
        }
        // Its parts as measured once, within its room by its making: nothing to cut.
        let mut x = at + figure.room - written_width(&figure.parts);
        for ((part, width), part_ink) in figure
            .parts
            .into_iter()
            .zip([look.muted, number_ink, look.muted])
        {
            t3dd_controls::widgets::Words::write_whole(
                canvas,
                text,
                (x, header.y, header.height),
                (READOUT_STYLE, part_ink),
                part,
            );
            x += width;
        }
    }
    rect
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
    let tagged = t3dd_controls::widgets::Tagged {
        glyph: (icon, tint),
        words: (words, Style::Label, theme::chart().muted),
        sizes: (
            paint.p(theme::chart().icon_tiny),
            paint.p(theme::chart().header_spaces.1),
        ),
    };
    paint.tagged_right(&tagged, (right, row.y, row.h))
}

/// The glyph of the icon of `panel` on its rail.
pub(crate) const fn panel_icon(panel: PanelId) -> Icon {
    match panel {
        PanelId::Palette => Icon::Create,
        PanelId::Generation => Icon::Sparkle,
        PanelId::SceneTree => Icon::Tree,
        PanelId::Properties => Icon::Properties,
        PanelId::Quality => Icon::Gauge,
        PanelId::GameSetup => Icon::Gamepad,
        PanelId::Files => Icon::Files,
        PanelId::Library => Icon::Library,
        PanelId::Log => Icon::Log,
        PanelId::Problems => Icon::Alert,
        PanelId::History => Icon::History,
        PanelId::Debug => Icon::Bug,
    }
}

/// What stands at a place of a rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RailItem {
    /// The « + » that opens the window of a new document.
    Create,
    /// The icon of a panel.
    Panel(PanelId),
    /// The ghost of the icon of a panel carried, holding the place it was carried from.
    Ghost(PanelId),
    /// Where the icon carried lands.
    Slot,
    /// An empty place the rail offers while an icon is carried.
    Empty,
    /// The rule after the « + », or between the two halves of a column.
    Rule,
}

/// Fixed (structure): the most a group of a rail holds: every panel, the slot, an empty place, the « + » and two
/// rules.
const RAIL_ITEMS: usize = crate::session::PANEL_COUNT + 5;

/// Whether `zone` is a place the icon of `panel` may land in: every zone but the second half of
/// a column, or of an end of the low band, holding nothing else, which would be no place of its
/// own.
fn offered(layout: &Layout, zone: PanelZone, panel: PanelId) -> bool {
    let holds = |zone| layout.railed_in(zone, Some(panel)).next().is_some();
    !zone.second() || holds(zone) || holds(zone.other_half())
}

/// A group of a rail, from its top: the column's at the top of the rail, the low band's at its
/// foot.
#[derive(Debug, Clone, Copy)]
struct RailGroup {
    items: [RailItem; RAIL_ITEMS],
    count: usize,
}

impl RailGroup {
    const EMPTY: Self = Self {
        items: [RailItem::Rule; RAIL_ITEMS],
        count: 0,
    };

    fn push(&mut self, item: RailItem) {
        if let Some(place) = self.items.get_mut(self.count) {
            *place = item;
            self.count += 1;
        }
    }

    fn items(&self) -> &[RailItem] {
        &self.items[..self.count]
    }

    /// Adds the icons of `zone` (the icon carried as its ghost, the slot at the rank aimed at
    /// among the others), a rule before them when icons of the other half stand above. While an
    /// icon is carried, a zone it may land in that holds none shows an empty place, unless it
    /// would push icons of the group (`followed`): no icon moves unless a place is aimed at.
    fn zone(&mut self, layout: &Layout, zone: PanelZone, carried: Option<Carried>, followed: bool) {
        let aimed = carried
            .and_then(|carried| carried.aim)
            .filter(|aim| aim.0 == zone)
            .map(|aim| aim.1);
        let holds = layout.railed_in(zone, None).next().is_some();
        let empty = !holds
            && !followed
            && aimed.is_none()
            && carried.is_some_and(|carried| offered(layout, zone, carried.panel));
        if !holds && aimed.is_none() && !empty {
            return;
        }
        if self.items().iter().any(|item| {
            matches!(
                item,
                RailItem::Panel(_) | RailItem::Ghost(_) | RailItem::Slot | RailItem::Empty
            )
        }) {
            self.push(RailItem::Rule);
        }
        if empty {
            self.push(RailItem::Empty);
            return;
        }
        let mut rank = 0;
        for panel in layout.railed_in(zone, None) {
            if carried.is_some_and(|carried| carried.panel == panel) {
                self.push(RailItem::Ghost(panel));
                continue;
            }
            if aimed == Some(rank) {
                self.push(RailItem::Slot);
            }
            self.push(RailItem::Panel(panel));
            rank += 1;
        }
        if aimed.is_some_and(|aimed| aimed >= rank) {
            self.push(RailItem::Slot);
        }
    }
}

/// The icon of a rail carried by the pointer: its panel, and where it would land (a zone, a
/// rank among its icons), if anywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Carried {
    pub(crate) panel: PanelId,
    pub(crate) aim: Option<(PanelZone, usize)>,
}

/// The groups of the rail on the right (`right`) or on the left: at its top, its column's two
/// halves (on the left after the « + » and its rule); at its foot, the low band's zone of its
/// side.
fn rail_groups(layout: &Layout, right: bool, carried: Option<Carried>) -> (RailGroup, RailGroup) {
    let (mut top, mut foot) = (RailGroup::EMPTY, RailGroup::EMPTY);
    if !right {
        top.push(RailItem::Create);
        top.push(RailItem::Rule);
    }
    let mine = |zone: &PanelZone| zone.on_right() == right;
    for (rank, zone) in PanelZone::ALL.into_iter().enumerate() {
        if mine(&zone) {
            // The icons an empty place of `zone` would push: those after it in a group laid from
            // the top, those before it in a group laid from the foot.
            let (before, after) = PanelZone::ALL.split_at(rank);
            let pushed = if zone.at_foot() { before } else { &after[1..] };
            let followed = pushed
                .iter()
                .filter(|other| mine(other) && other.at_foot() == zone.at_foot())
                .any(|other| layout.railed_in(*other, None).next().is_some());
            let group = if zone.at_foot() { &mut foot } else { &mut top };
            group.zone(layout, zone, carried, followed);
        }
    }
    (top, foot)
}

/// Every item of the rail at `rail` (on the right if `right`) and where it lies, in pixels: a
/// rule's rectangle is its line.
fn rail_places(
    lay: RailLay,
    (rail, right): (Rect, bool),
    layout: &Layout,
    carried: Option<Carried>,
) -> impl Iterator<Item = (RailItem, Rect)> {
    let (top, foot) = rail_groups(layout, right, carried);
    let from_top = lay.places(rail, top, false);
    let from_foot = lay.places(rail, foot, true);
    from_top.chain(from_foot)
}

/// Where the icon of `panel`, carried to the pointer at `at`, would land on the rails at `rails`
/// (left, right): on the rail under the pointer, the place nearest it among those its halves
/// offer (the two halves of a column holding icons, the first alone of an empty one, the low
/// band's zone), if it lies within `editor.chart.rail_aim_reach` of the pointer; none off the
/// rails or farther, and none when the place nearest is the one the icon was carried from, which its
/// ghost holds: let go there, nothing moves.
pub(crate) fn rail_aim(
    layout: &Layout,
    (rails, scale): ((Rect, Rect), f64),
    panel: PanelId,
    at: (f64, f64),
) -> Option<(PanelZone, usize)> {
    let right = if rails.0.contains_exact(at) {
        false
    } else if rails.1.contains_exact(at) {
        true
    } else {
        return None;
    };
    let rail = if right { rails.1 } else { rails.0 };
    let lay = RailLay::new(scale);
    let origin = rail_origin(layout, panel);
    let mut best: Option<((PanelZone, usize), f64)> = None;
    for zone in PanelZone::ALL {
        if zone.on_right() != right || !offered(layout, zone, panel) {
            continue;
        }
        let count = layout.railed_in(zone, Some(panel)).count();
        for rank in 0..=count {
            // The place it was carried from is its ghost's; any other opens the slot.
            let (aim, wanted) = if (zone, rank) == origin {
                (None, RailItem::Ghost(panel))
            } else {
                (Some((zone, rank)), RailItem::Slot)
            };
            let carried = Carried { panel, aim };
            let slot = rail_places(lay, (rail, right), layout, Some(carried))
                .find(|(item, _)| *item == wanted);
            if let Some((_, slot)) = slot {
                let middle = slot.centre().1;
                let distance = (middle - at.1).abs();
                // Two places at one spot (an empty first half above the icons of the second, and
                // the first rank of the second): the first above the middle, the second below.
                let nearer =
                    |nearest: f64| distance < nearest || (distance <= nearest && at.1 > middle);
                if best.is_none_or(|(_, nearest)| nearer(nearest)) {
                    best = Some(((zone, rank), distance));
                }
            }
        }
    }
    let reach = theme::px(theme::chart().rail_aim_reach, scale) as f64;
    best.filter(|(aim, distance)| *distance <= reach && *aim != origin)
        .map(|(aim, _)| aim)
}

/// Where the icon of `panel` stands now: its zone and its rank there.
pub(crate) fn rail_origin(layout: &Layout, panel: PanelId) -> (PanelZone, usize) {
    let zone = layout.zone(panel);
    let rank = layout
        .railed_in(zone, None)
        .position(|one| one == panel)
        .unwrap_or_default();
    (zone, rank)
}

/// Paints the two rails (P3b): on each, the panels of its column at the top (a rule between its
/// two halves) and those of its side of the low zone at the bottom, in the order of the layout;
/// a button is raised while its panel is open. The « + » that opens the window of a new document
/// first, in the colour of creation. While an icon is carried, its ghost holds the place it was
/// carried from, and the place it would land shows where it is aimed.
pub(crate) fn rails(
    paint: &mut Paint<'_>,
    (left, right): (Rect, Rect),
    editor: &Editor,
    carried: Option<Carried>,
) {
    paint.ground(left);
    paint.ground(right);
    let lay = RailLay::new(paint.scale);
    let look = paint.inputs.look;
    for (rail, on_right) in [(left, false), (right, true)] {
        // In a window too narrow, the buttons of a rail never lie over what is beside it.
        let before = paint.canvas.clip_to((rail.x, rail.y, rail.w, rail.h));
        for (item, rect) in rail_places(lay, (rail, on_right), &editor.kept().layout, carried) {
            match item {
                // It opens what File › New… opens, the one window that makes a project or a
                // document: the same gesture as that row of the menu.
                RailItem::Create => {
                    let new = Hit::Act(Action::Window(WindowKind::NewDocument, true));
                    paint.note(rect, new);
                    let hovered = paint.ui.look(new) != crate::ui::Look::Resting;
                    t3dd_controls::widgets::ToolButton::draw_create(
                        paint.canvas,
                        (paint.text, &look),
                        rect,
                        hovered,
                    );
                }
                // Open, on the raised ground; open where the focus is, in the accent.
                RailItem::Panel(panel) => {
                    let tool = Tool {
                        active: editor.open(panel),
                        accented: editor.focused_open(panel),
                        ..Tool::default()
                    };
                    let hit = Hit::Rail(panel);
                    paint.tool(rect, hit, panel_icon(panel), ToolHost::Rail, tool);
                }
                RailItem::Ghost(panel) => {
                    t3dd_controls::widgets::RailDrag::draw_ghost(
                        paint.canvas,
                        (paint.text, &look),
                        panel_icon(panel),
                        rect,
                    );
                }
                RailItem::Slot => {
                    t3dd_controls::widgets::RailDrag::draw_slot(paint.canvas, &look, rect);
                }
                RailItem::Empty => {
                    t3dd_controls::widgets::RailDrag::draw_empty(paint.canvas, &look, rect);
                }
                RailItem::Rule => paint.rule(rect.x, rect.y, rect.w),
            }
        }
        paint.canvas.restore(before);
    }
}

/// Paints the icon of `panel` carried, its middle at the pointer `at`, over everything else.
pub(crate) fn carried_icon(paint: &mut Paint<'_>, panel: PanelId, at: (f64, f64)) {
    let look = paint.inputs.look;
    t3dd_controls::widgets::RailDrag::draw_carried(
        (&mut *paint.canvas, &mut paint.inputs.carried_shadow),
        (paint.text, &look),
        panel_icon(panel),
        (at.0 as i64, at.1 as i64),
    );
}

/// Where the buttons of a rail lie, in pixels: their side, the room at the bottom of the rail,
/// the space between two, the room at each side of a rule besides that space, the
/// width of a rule and its height.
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
        let (end, gap, rule_room, share) = theme::chart().rail_spaces;
        Self {
            button: theme::px(theme::chart().rail_button, scale),
            end: theme::px(end, scale),
            gap: theme::px(gap, scale),
            rule_room: theme::px(rule_room, scale),
            rule: theme::px(theme::chart().rail_button * share, scale),
            edge: theme::px(theme::chart().edge, scale),
        }
    }

    /// How far an item moves the next one down.
    fn step(self, item: RailItem) -> i64 {
        match item {
            RailItem::Rule => crate::numbers::TWICE * self.rule_room + self.edge + self.gap,
            _ => self.button + self.gap,
        }
    }

    /// Where each item of `group` lies on `rail`: from its top, or ending at its foot (`foot`).
    fn places(
        self,
        rail: Rect,
        group: RailGroup,
        foot: bool,
    ) -> impl Iterator<Item = (RailItem, Rect)> {
        // From the top of the rail, level with the top of the panels beside it; to its foot less
        // its room, level with the bottom of the low band.
        let start = if foot {
            let height: i64 = group.items().iter().map(|item| self.step(*item)).sum();
            rail.bottom() - self.end - height + self.gap
        } else {
            rail.y
        };
        let x = rail.centred(self.button, self.button).x;
        let rule_x = rail.centred(self.rule, self.rule).x;
        let mut y = start;
        (0..group.count).map(move |index| {
            let item = group.items[index];
            let rect = match item {
                RailItem::Rule => Rect::new(rule_x, y + self.rule_room, self.rule, self.edge),
                _ => Rect::new(x, y, self.button, self.button),
            };
            y += self.step(item);
            (item, rect)
        })
    }
}

/// The glyph of the bridge of the agents in the status bar: the head of a robot, as the web
/// editor's.
const BRIDGE_GLYPH: Icon = Icon::Bot;

/// What the status bar says of the entry point of the host, and in which ink: open while it serves
/// (a terminal, an agent or a tool reaches the editor by it), cut otherwise.
fn bridge_words(open: bool) -> (Label, Pixel) {
    if open {
        (Label::BridgeOn, theme::chart().success)
    } else {
        (Label::BridgeOff, theme::chart().muted)
    }
}

/// Paints the status bar at `rect` (§1.3): on its left, the buttons of the low zone and where
/// the browser is; on its right, the counts, the bridge of the agents, the history; gives where
/// the images shown are written, before the counts, over each image as they change
/// ([`draw_readout`]).
pub(crate) fn status(paint: &mut Paint<'_>, rect: Rect, state: &FrameState<'_>) -> ReadoutPlace {
    paint.ground(rect);
    let (sides, under, between, glyph_gap) = theme::chart().status_spaces;
    let (sides, between, glyph_gap) = (paint.p(sides), paint.p(between), paint.p(glyph_gap));
    let line = status_line(rect, paint.p(under));
    let look = paint.inputs.look;
    let small = paint.p(theme::chart().icon_tiny);
    let sizes = (small, glyph_gap);
    let mut x = rect.x + sides;
    for panel in [PanelId::Files, PanelId::Log] {
        let open = state.editor.open(panel);
        let hit = Hit::Act(Action::Panel(panel, !open));
        let lit = open || paint.ui.hovered == Some(hit);
        let item = StatusItem {
            icon: if panel == PanelId::Files {
                Icon::Files
            } else {
                Icon::Log
            },
            words: Some(paint.word(command::panel_title(panel))),
            ink: if lit {
                theme::chart().text
            } else {
                theme::chart().muted
            },
            sizes,
        };
        let button = item.draw(paint.canvas, (paint.text, &look), line, x);
        paint.note(button, hit);
        x = button.right() + between;
    }
    for words in status_place(paint.language, &state.editor.scene.file_words) {
        paint.write(
            (x, line.y, line.h),
            Style::Label,
            theme::chart().muted,
            words,
            rect.w / crate::numbers::QUARTERS,
        );
        x += paint.width(Style::Label, words);
    }
    // From the end, as the editor of the style lays them: the activity, the tasks, the
    // generations, the bridge, the counts. The activity and the generations open their flyout
    // over the bar; the list of the tasks waits for the engine's.
    let mut right = rect.right() - sides;
    // The activity: the journal, never silent; a button a control wide, its glyph in the middle.
    let activity = StatusItem {
        icon: Icon::History,
        words: None,
        ink: theme::chart().muted,
        sizes,
    };
    let button = activity.draw_ending(paint.canvas, (paint.text, &look), line, right);
    paint.note(button, Hit::Status(crate::ui::STATUS_ACTIVITY));
    right = button.x - between;
    // The tasks under way, shown only while one runs (another project opening, a world being made).
    let making = state.editor.making.map(|_| Label::TaskOne);
    if let Some(said) = state.editor.change.step().task().or(making) {
        let task = StatusItem {
            icon: Icon::Gauge,
            words: Some(paint.word(said)),
            ink: theme::chart().text,
            sizes,
        };
        let button = task.draw_ending(paint.canvas, (paint.text, &look), line, right);
        paint.note_inert(button);
        right = button.x - between;
    }
    // The generations under way, shown only while one runs: the one of example of the panel of
    // generation, while a key is in use; its words, its bar and its share, then the chevron.
    if crate::sample_data::ACCOUNTS
        .iter()
        .any(|account| account.active)
    {
        let words = paint.word(Label::JobsOne);
        let chevron_x = right - small;
        paint.icon(
            Icon::ChevronUp,
            (chevron_x, line.centred_y(small)),
            theme::chart().icon_tiny,
            theme::chart().muted,
        );
        // Its face at the measure of the status bar (§4.13): its words in its small text, muted,
        // its bar, its share.
        let width = t3dd_controls::widgets::status_task_width(paint.text, &look, words);
        let face = Rect::new(chevron_x - glyph_gap - width, line.y, width, line.h);
        t3dd_controls::widgets::draw_status_task(
            paint.canvas,
            (paint.text, &look),
            face,
            (words, crate::sample_data::GENERATION_DONE),
        );
        paint.note(
            StatusItem::button(&look, line, (face.x, right - face.x)),
            Hit::Status(crate::ui::STATUS_JOBS),
        );
        right = face.x - between;
    }
    // An accord given for the session is said in its place, as long as it holds: a click on it
    // takes it back.
    let (said, ink) = if state.accord {
        (Label::BridgeAccord, theme::chart().warning)
    } else {
        bridge_words(state.link_open)
    };
    let bridge = StatusItem {
        icon: BRIDGE_GLYPH,
        words: Some(paint.word(said)),
        ink,
        sizes,
    };
    let place = bridge.draw_ending(paint.canvas, (paint.text, &look), line, right);
    if state.accord {
        paint.note(place, Hit::Accord);
    }
    right = place.x - between;
    paint.write_right(
        (right, line.y, line.h),
        Style::Figures,
        theme::chart().muted,
        state.counts,
    );
    ReadoutPlace {
        right: right - paint.width(Style::Figures, state.counts) - between,
        y: line.y,
        height: line.h,
    }
}

/// Fixed (structure): the words of the place the status bar says: the browser, the project, the
/// scene.
const STATUS_PLACE_WORDS: usize = 3;

/// What the status bar says after its buttons, in `language`, as the web editor's: where the
/// project lies, then the file of the scene in front, `file`.
fn status_place(language: Language, file: &str) -> [&str; STATUS_PLACE_WORDS] {
    [Label::Browser.text(language), " · ", file]
}

/// The line of text of the status bar at `rect`: the bar less the gutter `under` under it (no
/// height of its own, no gutter over it).
fn status_line(rect: Rect, under: i64) -> Rect {
    rect.split_bottom(under).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_controls::widgets::test_kit::canvas as test_canvas;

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
                    .filter(|line| !t3dd_base::test_support::is_comment_line(line))
                    .any(|line| line.contains(named)),
                "the header names {named}"
            );
        }
        assert!(
            body.contains("rect.right() - paint.p(theme::chart().gutter) - button"),
            "the settings end the header, a gutter in"
        );
        let icons = include_str!("../../t3dd_controls/src/icons.rs");
        assert!(!icons.contains("Fullscreen"), "no glyph of the full screen");
        let labels = include_str!("labels.rs");
        assert!(!labels.contains("Fullscreen"), "no words of its button");
    }

    /// The header painted at `scale` pixels a point over a window of 1440 by 900 points, the
    /// editor at its opening: its zones, the place of its readout, and where its settings and its
    /// chooser of the project are.
    fn painted_header(scale: f64) -> (crate::editor::Zones, ReadoutPlace, Rect, Rect) {
        painted_with(&mut crate::test_kit::OpeningFrame::new(scale), None)
    }

    /// As [`painted_header`], in `frame`, with the `buttons` of the window it draws.
    fn painted_with(
        frame: &mut crate::test_kit::OpeningFrame,
        buttons: Option<DrawnButtons>,
    ) -> (crate::editor::Zones, ReadoutPlace, Rect, Rect) {
        let zones = frame.zones;
        let (mut paint, state) = frame.paint();
        let state = FrameState { buttons, ..state };
        let readout = header(&mut paint, zones.header, &state);
        let ui = &frame.ui;
        let settings = ui.rect_of(Hit::Act(Action::Settings(true)));
        let (Some(settings), Some(project)) = (settings, ui.rect_of(Hit::Project)) else {
            panic!("the settings and the chooser of the project in the header");
        };
        (zones, readout, settings, project)
    }

    /// Where the system draws no button in the header, those of the window are drawn at the place the
    /// module gives, the one under the pointer lit, and what ends the header comes before them. Faults
    /// posed: the group not kept free → the settings under the button that closes; the state of the
    /// buttons not read → the same image lit or not.
    #[test]
    fn the_buttons_of_the_window_are_drawn_where_the_module_puts_them() {
        const WIDTH_PT: f64 = 1440.0;
        let layout = t3dd_platform::ButtonLayout::of_text("close:minimize,maximize");
        let size = t3dd_platform::DrawnButtonSize {
            button_pt: 24.0,
            gap_pt: 6.0,
        };
        for scale in [1.0, 2.0] {
            let row = crate::own_header::row(scale, None);
            let shown = |hovered| DrawnButtons {
                buttons: t3dd_platform::placed_buttons(&layout, &row, size, WIDTH_PT),
                hovered,
                pressed: None,
                focused: true,
                restores: false,
                dark: None,
            };
            let close = Some(t3dd_platform::WindowButton::Close);
            let mut frames = [None, Some(shown(None)), Some(shown(close))].map(|buttons| {
                let mut frame = crate::test_kit::OpeningFrame::new(scale);
                let (_, _, settings, _) = painted_with(&mut frame, buttons);
                (frame, settings)
            });
            let Some(right) = shown(None).group(t3dd_platform::HeaderSide::Right) else {
                panic!("two buttons at the right end");
            };
            let [(bare, alone), (still, before), (lit, _)] = &mut frames;
            assert!(
                alone.right() as f64 > right.left * scale,
                "the end is theirs"
            );
            assert!(before.right() as f64 <= right.left * scale, "kept free");
            // How many pixels of the button at `rect_pt` differ between two frames.
            let differ = |one: &crate::test_kit::OpeningFrame,
                          two: &crate::test_kit::OpeningFrame,
                          rect: t3dd_math::Rect| {
                let px = |points: f64| (points * scale) as i64;
                let columns = px(rect.left)..px(rect.right());
                columns
                    .flat_map(|x| (px(rect.top)..px(rect.top + rect.height)).map(move |y| (x, y)))
                    .filter(|(x, y)| one.canvas.pixel(*x, *y) != two.canvas.pixel(*x, *y))
                    .count()
            };
            let placed = shown(None).buttons;
            for one in placed.iter().flatten() {
                assert!(differ(bare, still, one.rect_pt) > 0, "{one:?} drawn");
                let hovered = differ(still, lit, one.rect_pt) > 0;
                assert_eq!(hovered, Some(one.button) == close, "{one:?}");
            }
        }
    }

    /// The header as drawn at whole and fractional scales: the line of its content (the chooser
    /// of the project, the settings) has as much air under it, down to the end of the band, as
    /// over it, from the top of the window (an odd pixel goes to the line); the rails start right
    /// at the end of the band. Red at 1.25 if the odd pixel goes under the line.
    #[test]
    fn the_header_keeps_as_much_air_under_its_line_as_over_it_and_the_rails_start_at_its_end() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5] {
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
    /// header draws its content on, at 1 and 2 pixels a point.
    #[test]
    fn the_buttons_of_the_system_are_centred_on_the_line_of_the_content_of_the_header() {
        for scale in [1.0, 2.0] {
            let (zones, readout, settings, _) = painted_header(scale);
            let row = crate::own_header::row(scale, None);
            let middle = (row.top_pt + row.height_pt / 2.0) * scale;
            let content = settings.centre().1;
            assert_eq!(middle, content, "the middle of the row at {scale}");
            assert_eq!(
                middle,
                (2 * readout.y + readout.height) as f64 / 2.0,
                "the middle of the readout at {scale}"
            );
            assert!(row.top_pt * scale >= zones.header.y as f64);
            assert!((row.top_pt + row.height_pt) * scale <= zones.header.bottom() as f64);
        }
    }

    #[test]
    fn the_status_bar_is_its_line_of_small_text_over_a_gutter_and_its_buttons_overhang_it() {
        // As the web editor measures it: 22.5 high, its line of 16.5 over a gutter of 6, its
        // sides 14 in, 12 between two parts, 6 between a glyph and its words.
        assert_eq!(
            theme::chart().status_bar,
            16.5 + theme::chart().status_spaces.1
        );
        assert_eq!(theme::chart().status_spaces, (14.0, 6.0, 12.0, 6.0));
        let scale = 2.0;
        let height = theme::px(theme::chart().status_bar, scale);
        let under = theme::px(theme::chart().status_spaces.1, scale);
        assert_eq!((height, under), (45, 12));
        let rect = Rect::new(0, 855, 2880, height);
        let line = status_line(rect, under);
        assert_eq!((line.y, line.h), (855, 33), "the bar less its gutter");
        // A button: a control high, centred on the line, over the gutters above and under it.
        let control = theme::px(theme::chart().control, scale);
        let look = crate::test_kit::look(scale);
        let button = StatusItem::button(&look, line, (28, 100));
        assert_eq!((button.x, button.w, button.h), (28, 100, control));
        let middle = |top: i64, height: i64| 2 * top + height;
        assert!((middle(button.y, button.h) - middle(line.y, line.h)).abs() <= 1);
        assert!(button.y < rect.y && button.y + button.h > line.y + line.h);
    }

    #[test]
    fn the_first_item_of_each_rail_is_level_with_the_top_of_the_panels_and_the_last_with_their_foot()
     {
        for scale in [1.0, 2.0] {
            let (editor, _, zones) = crate::test_kit::opening_layout(scale);
            let (Some(palette), Some(tree), Some(files)) =
                (zones.left, zones.right_top, zones.low_start)
            else {
                panic!("the panels of the opening");
            };
            let lay = RailLay::new(scale);
            for (rail, right) in [(zones.left_rail, false), (zones.right_rail, true)] {
                let places: Vec<(RailItem, Rect)> =
                    rail_places(lay, (rail, right), &editor.kept().layout, None).collect();
                let (first, last) = (places[0].1, places[places.len() - 1].1);
                assert_eq!(first.y, palette.y.min(tree.y), "first, at {scale}");
                assert_eq!(last.bottom(), files.bottom(), "last, at {scale}");
            }
        }
    }

    #[test]
    fn a_rail_lays_its_buttons_6_in_8_apart_and_a_rule_after_the_first_as_the_web_editor_s() {
        // As the web editor measures it at 1440 by 900, its first button level with the top of
        // the panels (here the rail's own top): the rule 28.8 wide 12 under it and 9.6 in, the
        // next button 61 under the first, then one each 44; the last of its bottom group 6 over
        // its end.
        let lay = RailLay::new(1.0);
        let rail = Rect::new(0, 40, 48, 832);
        let layout = Layout::opening();
        let places: Vec<(RailItem, Rect)> = rail_places(lay, (rail, true), &layout, None).collect();
        let tops: Vec<(i64, i64)> = places[..6]
            .iter()
            .filter(|(item, _)| *item != RailItem::Rule)
            .map(|(_, button)| (button.x, button.y))
            .collect();
        assert_eq!(tops, [(6, 40), (6, 101), (6, 145), (6, 189), (6, 233)]);
        assert_eq!(
            places[0],
            (
                RailItem::Panel(PanelId::SceneTree),
                Rect::new(6, 40, 36, 36)
            )
        );
        assert_eq!(places[1], (RailItem::Rule, Rect::new(9, 88, 29, 1)));
        let bottoms: Vec<i64> = places[6..].iter().map(|(_, button)| button.y).collect();
        assert_eq!(
            bottoms,
            [
                rail.bottom() - 6 - 124,
                rail.bottom() - 86,
                rail.bottom() - 42
            ]
        );
        // On the left, the « + » first, its rule, then the column's icons.
        let left: Vec<RailItem> = rail_places(lay, (rail, false), &layout, None)
            .map(|(item, _)| item)
            .collect();
        assert_eq!(
            left[..4],
            [
                RailItem::Create,
                RailItem::Rule,
                RailItem::Panel(PanelId::Palette),
                RailItem::Panel(PanelId::Generation)
            ]
        );
        // The « + » under the pointer or held: the darker green of creation.
        assert_eq!(t3dd_controls::theme::CREATE_HOVER, 0x0e_92_00);
        // The rule is one point high: two pixels at two pixels to the point, the next button
        // lower by as much.
        let sharp = RailLay::new(2.0);
        assert_eq!(sharp.edge, 2);
        let second = rail_places(sharp, (Rect::new(0, 92, 96, 1664), true), &layout, None).nth(2);
        assert_eq!(second.map(|(_, button)| button.y), Some(92 + 2 * 61));
    }

    /// The middle of the icon of `panel` on the rail at `rail`, or of the slot when carried.
    fn middle_of(
        layout: &Layout,
        (rail, right): (Rect, bool),
        carried: Option<Carried>,
        wanted: RailItem,
    ) -> (f64, f64) {
        let (_, rect) = rail_places(RailLay::new(1.0), (rail, right), layout, carried)
            .find(|(item, _)| *item == wanted)
            .unwrap_or_else(|| panic!("{wanted:?} on the rail"));
        rect.centre()
    }

    /// Every place the icon of `panel` can be aimed at, the pointer run down the middle of both
    /// rails a pixel at a time.
    fn reachable(
        layout: &Layout,
        (rails, scale): ((Rect, Rect), f64),
        panel: PanelId,
    ) -> Vec<PanelZone> {
        let mut zones = Vec::new();
        for rail in [rails.0, rails.1] {
            let x = rail.centre().0;
            for y in rail.y..rail.bottom() {
                if let Some((zone, _)) = rail_aim(layout, (rails, scale), panel, (x, y as f64))
                    && !zones.contains(&zone)
                {
                    zones.push(zone);
                }
            }
        }
        zones
    }

    #[test]
    fn each_of_the_eight_places_empty_or_not_is_given_by_some_point_of_its_rail() {
        // At one and at two pixels to the point.
        let rails = [
            (
                (Rect::new(0, 46, 48, 832), Rect::new(1392, 46, 48, 832)),
                1.0,
            ),
            (
                (Rect::new(0, 80, 96, 2400), Rect::new(4016, 80, 96, 2400)),
                2.0,
            ),
        ];
        for (rank, layout) in some_layouts().iter().enumerate() {
            for (panel, rails) in PanelId::ALL
                .into_iter()
                .flat_map(|one| rails.map(|r| (one, r)))
            {
                let zones = reachable(layout, rails, panel);
                for zone in PanelZone::ALL {
                    // A column, or an end of the low band, holding nothing but the icon carried
                    // offers its first half alone; a zone holding nothing but it is its own
                    // place, its ghost's: no aim.
                    let others = |zone| layout.railed_in(zone, Some(panel)).count();
                    let lone_second =
                        zone.second() && others(zone.other_half()) == 0 && others(zone) == 0;
                    let its_own = layout.zone(panel) == zone && others(zone) == 0;
                    assert!(
                        lone_second || its_own || zones.contains(&zone),
                        "layout {rank}, {panel:?} carried: {zone:?} never aimed at ({zones:?})"
                    );
                }
            }
        }
    }

    /// The layout at the opening, where the left column's second half is empty; then every zone
    /// emptied in turn, the icons gathered in the right column's first half; then the first
    /// half of each column and of each end of the low band emptied into its second.
    fn some_layouts() -> Vec<Layout> {
        let mut layouts = vec![Layout::opening()];
        for kept in PanelZone::ALL {
            let mut layout = Layout::opening();
            for panel in PanelId::ALL {
                if layout.zone(panel) == kept {
                    layout.place(panel, PanelZone::RightTop, 0);
                }
            }
            layouts.push(layout);
        }
        let mut lowered = Layout::opening();
        for panel in PanelId::ALL {
            let zone = lowered.zone(panel);
            if !zone.second() {
                lowered.place(panel, zone.other_half(), usize::MAX);
            }
        }
        layouts.push(lowered);
        layouts
    }

    #[test]
    fn while_an_icon_is_carried_its_ghost_holds_its_place_and_no_other_icon_moves_unless_aimed() {
        for scale in [1.0, 2.0] {
            let lay = RailLay::new(scale);
            let rails = [
                (Rect::new(0, 46, 48, 832), false),
                (Rect::new(1392, 46, 48, 832), true),
            ];
            for (rank, layout) in some_layouts().iter().enumerate() {
                for panel in PanelId::ALL {
                    let carried = Some(Carried { panel, aim: None });
                    for rail in rails {
                        let carrying: Vec<(RailItem, Rect)> =
                            rail_places(lay, rail, layout, carried).collect();
                        for (item, rect) in rail_places(lay, rail, layout, None) {
                            let RailItem::Panel(one) = item else {
                                continue;
                            };
                            let now = if one == panel {
                                RailItem::Ghost(one)
                            } else {
                                item
                            };
                            assert!(
                                carrying.contains(&(now, rect)),
                                "layout {rank} at {scale}, {panel:?} carried: {now:?} not at {rect:?}"
                            );
                        }
                    }
                }
            }
        }
        // The properties carried (the first of the right column's second half): over its ghost it
        // aims at nothing, and let go there nothing moves. Over the game setup, two below, the
        // slot opens there: the ghost and the icon between stay, the game setup steps down.
        let (left, right) = (Rect::new(0, 46, 48, 832), Rect::new(1392, 46, 48, 832));
        let (rails, layout) = (((left, right), 1.0), Layout::opening());
        let carried = Some(Carried {
            panel: PanelId::Properties,
            aim: None,
        });
        let ghost = RailItem::Ghost(PanelId::Properties);
        let at = middle_of(&layout, (right, true), carried, ghost);
        assert_eq!(rail_aim(&layout, rails, PanelId::Properties, at), None);
        let on =
            |carried, panel| middle_of(&layout, (right, true), carried, RailItem::Panel(panel));
        let (quality, game) = (on(None, PanelId::Quality), on(None, PanelId::GameSetup));
        let aim = rail_aim(&layout, rails, PanelId::Properties, game);
        assert_eq!(aim, Some((PanelZone::RightBottom, 1)));
        let aimed = Some(Carried {
            panel: PanelId::Properties,
            aim,
        });
        assert_eq!(middle_of(&layout, (right, true), aimed, ghost), at);
        assert_eq!(on(aimed, PanelId::Quality), quality);
        assert_eq!(
            middle_of(&layout, (right, true), aimed, RailItem::Slot),
            game
        );
        assert!(
            on(aimed, PanelId::GameSetup).1 > game.1,
            "the game setup steps down"
        );
    }

    #[test]
    fn an_icon_carried_aims_at_each_zone_and_each_half_of_each_rail_and_at_nothing_off_them() {
        let (left, right) = (Rect::new(0, 46, 48, 832), Rect::new(1392, 46, 48, 832));
        let rails = ((left, right), 1.0);
        let layout = Layout::opening();
        let aim = |panel, at| rail_aim(&layout, rails, panel, at);
        let over = |rail: Rect, panel| middle_of(&layout, (rail, rail == right), None, panel);
        // Over an icon of another zone, at its rank; over the Palette's own place, back there.
        let tree = over(right, RailItem::Panel(PanelId::SceneTree));
        assert_eq!(aim(PanelId::Palette, tree), Some((PanelZone::RightTop, 0)));
        let quality = over(right, RailItem::Panel(PanelId::Quality));
        assert_eq!(
            aim(PanelId::Palette, quality),
            Some((PanelZone::RightBottom, 1))
        );
        // At the foot, the icons climb from the end of the rail: the slot under the pointer is
        // after the icon that stood there, which moves up.
        let log = over(right, RailItem::Panel(PanelId::Log));
        assert_eq!(aim(PanelId::Palette, log), Some((PanelZone::LowEnd, 1)));
        let files = over(left, RailItem::Panel(PanelId::Files));
        assert_eq!(aim(PanelId::Log, files), Some((PanelZone::LowStart, 1)));
        let carried = Carried {
            panel: PanelId::Log,
            aim: Some((PanelZone::LowStart, 1)),
        };
        let slot = middle_of(&layout, (left, false), Some(carried), RailItem::Slot);
        assert_eq!(slot, files, "the slot under the pointer");
        // Under the last icon of the left column: its second half, empty but offered since the
        // column holds the generation.
        let generation = over(left, RailItem::Panel(PanelId::Generation));
        let under = (generation.0, generation.1 + 80.0);
        assert_eq!(aim(PanelId::Log, under), Some((PanelZone::LeftBottom, 0)));
        // A column holding nothing but the icon carried offers its first half alone, and that
        // is the place its ghost holds: under it, nothing is aimed at.
        let mut alone = Layout::opening();
        alone.place(PanelId::Generation, PanelZone::LowStart, 0);
        let palette = middle_of(
            &alone,
            (left, false),
            None,
            RailItem::Panel(PanelId::Palette),
        );
        let below = (palette.0, palette.1 + 80.0);
        assert_eq!(rail_aim(&alone, rails, PanelId::Palette, below), None);
        // Off the rails: no aim.
        assert_eq!(aim(PanelId::Palette, (700.0, 400.0)), None);
        // The place aimed at shows the slot where the icon would stand.
        let carried = Carried {
            panel: PanelId::Palette,
            aim: Some((PanelZone::RightBottom, 1)),
        };
        let slot = middle_of(&layout, (right, true), Some(carried), RailItem::Slot);
        assert_eq!(
            slot, quality,
            "the slot takes the place of the icon it goes before"
        );
        assert_eq!(
            rail_origin(&layout, PanelId::Quality),
            (PanelZone::RightBottom, 1)
        );
    }

    #[test]
    fn a_place_is_aimed_at_only_near_the_pointer_and_an_empty_one_shows_while_an_icon_is_carried() {
        let (left, right) = (Rect::new(0, 46, 48, 832), Rect::new(1392, 46, 48, 832));
        let rails = ((left, right), 1.0);
        let layout = Layout::opening();
        let reach = theme::chart().rail_aim_reach;
        // The last icon of the right column's top group, and the first of its foot's.
        let properties = middle_of(
            &layout,
            (right, true),
            None,
            RailItem::Panel(PanelId::Debug),
        );
        let log = middle_of(&layout, (right, true), None, RailItem::Panel(PanelId::Log));
        assert!(
            log.1 - properties.1 > 4.0 * reach,
            "a long rail between them"
        );
        // Halfway between, on the rail, far from every place: nothing is aimed at.
        let between = (properties.0, (properties.1 + log.1) / 2.0);
        assert_eq!(rail_aim(&layout, rails, PanelId::Palette, between), None);
        // Just within the reach of the place after the last icon: aimed at.
        let near = (properties.0, properties.1 + reach);
        assert_eq!(
            rail_aim(&layout, rails, PanelId::Palette, near),
            Some((PanelZone::RightBottom, 4))
        );
        // The left column's second half holds nothing: an empty place shows while an icon is
        // carried, never at rest, and never in a column holding nothing but the icon carried,
        // whose ghost holds its place.
        let empty = |layout: &Layout, carried| {
            rail_places(RailLay::new(1.0), (left, false), layout, carried)
                .filter(|(item, _)| *item == RailItem::Empty)
                .count()
        };
        let carried = |panel| Some(Carried { panel, aim: None });
        assert_eq!(empty(&layout, None), 0);
        assert_eq!(empty(&layout, carried(PanelId::Log)), 1);
        let mut alone = Layout::opening();
        alone.place(PanelId::Generation, PanelZone::LowStart, 0);
        assert_eq!(
            empty(&alone, carried(PanelId::Palette)),
            0,
            "the ghost in the first half"
        );
        // Aimed at, the empty place becomes the slot.
        let aimed = Some(Carried {
            panel: PanelId::Log,
            aim: Some((PanelZone::LeftBottom, 0)),
        });
        assert_eq!(empty(&layout, aimed), 0);
    }

    #[test]
    fn the_menu_of_the_project_lists_the_projects_then_closing_then_making_opening_and_managing() {
        // As the web editor's: the projects (the one open ticked), a rule, close the project, a
        // rule, make one, open one (the system's box of folders), manage them; each line with its
        // glyph, no heading. Under a rule, the projects opened before, the one open left out.
        let recent = ["/games/sample-project", "/games/castle", "/games/boat"].map(str::to_owned);
        let known = (&recent[..], std::path::Path::new("/games/sample-project"));
        let lines = project_lines(Language::French, "sample-project", known);
        // A line: its words, its glyph, its tick, whether it is greyed; none for a rule.
        type Seen<'a> = Option<(&'a str, Option<Icon>, Option<bool>, bool)>;
        let seen: Vec<Seen<'_>> = lines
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
                None,
                Some(("Fermer le projet", Some(Icon::FolderRemove), None, false)),
                None,
                Some(("Créer un projet", Some(Icon::FolderPlus), None, false)),
                Some(("Ouvrir un projet", Some(Icon::FolderOpen), None, false)),
                Some(("Gérer les projets…", Some(Icon::FolderStack), None, false)),
                None,
                Some(("castle", Some(Icon::Folder), None, false)),
                Some(("boat", Some(Icon::Folder), None, false)),
            ]
        );
        // Making one asks its name first, opening one the system's box: the window plays them.
        for line in [0, PROJECT_CREATE_LINE, PROJECT_OPEN_LINE, 8] {
            assert_eq!(project_action(line), None, "the line {line}");
        }
        assert_eq!(project_action(2), Some(Action::ProjectClose));
        let manage = Some(Action::Window(WindowKind::Projects, true));
        assert_eq!(project_action(6), manage);
        // A line of a project changes to the one it names; the others to none.
        let chosen: Vec<_> = (0..11).map(|line| project_chosen(line, known)).collect();
        assert_eq!(chosen[8..], [Some(&recent[1]), Some(&recent[2]), None]);
        assert!(chosen[..8].iter().all(Option::is_none));
        // None opened before: no rule under which nothing comes.
        let alone = project_lines(Language::French, "sample-project", (&[], known.1));
        assert_eq!(alone.len(), PROJECT_LINES);
    }

    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn each_line_of_the_menu_of_the_project_lies_where_the_menu_finds_it() {
        // Its rules are thinner than a line: a line after them is not a pitch of lines lower.
        let look = crate::test_kit::look(2.0);
        let known = (&[][..], std::path::Path::new(""));
        let lines = &project_lines(Language::French, "sample-project", known);
        let mut menu = t3dd_controls::widgets::Menu::default();
        menu.open_under(Rect::new(0, 0, 200, 40), None);
        let size = (400, 600);
        for (index, line) in lines.iter().enumerate() {
            let row = menu.line_rect(
                &look,
                &t3dd_controls::widgets::Entries(lines),
                (size, index),
            );
            let middle = row.map(Rect::middle);
            let found = middle.and_then(|point| {
                menu.line_at(
                    &look,
                    &t3dd_controls::widgets::Entries(lines),
                    (size, point),
                )
            });
            match line {
                MenuEntry::Separator => assert_eq!(found, None, "the rule {index}"),
                _ => assert_eq!(found.map(|(at, _)| at), Some(index), "the line {index}"),
            }
        }
        // A pitch of lines from the top does not find « Ouvrir un projet » past two rules.
        let pitched = (look.menu_padding + 5 * look.control + look.control / 2) as f32;
        let found = menu.line_at(
            &look,
            &t3dd_controls::widgets::Entries(lines),
            (size, (100.0, pitched)),
        );
        assert_ne!(found.map(|(at, _)| at), Some(5));
    }

    #[test]
    fn the_readout_of_the_header_is_written_in_13_points_as_the_web_editor_s() {
        assert_eq!(READOUT_STYLE, Style::Gauge);
    }

    #[test]
    fn the_right_of_the_header_keeps_12_between_its_parts_4_after_a_glyph_and_its_wheel_says_what_it_opens()
     {
        // web editor's note 01 (header): the readout 12 before the project, the scene 12 after it, its glyph 4
        // before « Main »; the bubble of the wheel, word for word.
        assert_eq!(theme::chart().header_spaces, (12.0, 4.0));
        assert_eq!(
            Label::SetHelp.text(Language::French),
            "Ouvre les réglages : l’image, le projet, l’éditeur, les raccourcis du clavier et la \
             souris."
        );
    }

    #[test]
    fn the_status_bar_says_where_the_project_lies_then_the_file_of_the_scene() {
        // web editor's note 07 (panels): « Navigateur · Scenes/Main.scene.toml », never the project's name.
        assert_eq!(
            status_place(Language::French, crate::panels::SCENE_FILE).concat(),
            "Navigateur · Scenes/Main.scene.toml"
        );
    }

    #[test]
    fn the_bridge_of_the_agents_wears_the_head_of_a_robot() {
        assert_eq!(BRIDGE_GLYPH, Icon::Bot);
    }

    /// The status bar says what the entry point of the host does: open, in the ink of success,
    /// while it serves; cut, muted, otherwise. Fault caught: a fixed word whatever the link does.
    #[test]
    fn the_bridge_says_whether_the_link_of_the_host_serves() {
        assert_eq!(
            bridge_words(true),
            (Label::BridgeOn, theme::chart().success)
        );
        assert_eq!(
            bridge_words(false),
            (Label::BridgeOff, theme::chart().muted)
        );
        assert_eq!(Label::BridgeOn.text(Language::French), "IA : pont ouvert");
        assert_eq!(Label::BridgeOff.text(Language::French), "IA : pont coupé");
    }

    #[test]
    fn every_row_of_the_menus_plays_its_command_of_the_registry() {
        let (mut host, mut session) = crate::test_kit::opened(0);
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
            let Some(action) = row.action() else {
                // A box of the system is asked, not a command played.
                assert!(
                    matches!(
                        row,
                        Row::Inert
                            | Row::Switch(_)
                            | Row::Heading
                            | Row::Separator
                            | Row::Sub(_)
                            | Row::Debug
                            | Row::Recent
                            | Row::OpenProject
                            | Row::NewProject
                            | Row::OpenFile
                            | Row::Save
                            | Row::SaveAs
                            | Row::RecentProjects
                            | Row::Measures
                    ),
                    "the row {place} of the menu {menu} plays nothing"
                );
                continue;
            };
            // Closing the editor asks the window: named, not played.
            if matches!(action, Action::Quit) {
                continue;
            }
            // A row of a panel shows it: taken off its rail and closed first, it is found again.
            if let Row::Panel(panel) = row {
                session
                    .editor
                    .kept_mut(crate::command::Writ::for_tests())
                    .layout
                    .set_railed(*panel, false);
                session
                    .editor
                    .set_open(crate::command::Writ::for_tests(), *panel, false);
            }
            let (name, refused) = host.play(action, session.swarm.paused());
            if let Some(refused) = refused {
                panic!("{name}, refused at once: {:?}", refused.status);
            }
            assert_eq!(host.boundary(&mut session), 1, "{name} is applied");
            let answer = host.answer().unwrap_or_else(|| panic!("{name} answers"));
            assert_eq!(host.name_of(&answer), name);
            if let Row::Panel(panel) = row {
                assert!(
                    session.editor.open(*panel) && session.editor.kept().layout.railed(*panel),
                    "{name} shows its panel on its rail"
                );
                assert_eq!(row.ticked(&session.editor), Some(true));
            }
            played += 1;
        }
        assert!(played >= 10, "{played} rows played");
    }

    /// The words of the readout after images `gap` apart, each made in `work`, the screen at 120.
    fn readout_after(gap: std::time::Duration, work: std::time::Duration) -> crate::readout::Words {
        // Over a second and a half: windows of the time of an image ended.
        readout_of((gap, (1.5 / gap.as_secs_f64()).ceil() as u32), work)
    }

    /// The words of the readout after `count` images `gap` apart, each made in `work`.
    fn readout_of(
        (gap, count): (std::time::Duration, u32),
        work: std::time::Duration,
    ) -> crate::readout::Words {
        let period = std::time::Duration::from_millis(200);
        let mut readout = crate::readout::Readout::new(period);
        let mut words = crate::readout::Words::with_room(4096);
        let screen = 1000.0 / 120.0;
        let mode = (screen, crate::readout::ReadoutMode::Image);
        let mut at = std::time::Instant::now();
        for _ in 0..count {
            readout.follow(&mut words, at, mode, crate::labels::Language::French);
            readout.measure(
                at,
                [
                    work,
                    Default::default(),
                    Default::default(),
                    Default::default(),
                ],
                (true, true),
                screen,
            );
            at += gap;
        }
        readout.follow(&mut words, at - gap, mode, crate::labels::Language::French);
        words
    }

    /// The width of words measured as they are written: their number apart from the words around
    /// it.
    fn by_parts(
        text: &t3dd_controls::text::Text,
        (line, (start, end)): crate::readout::Numbered<'_>,
    ) -> i64 {
        [&line[..start], &line[start..end], &line[end..]]
            .into_iter()
            .map(|part| text.width(READOUT_STYLE, part))
            .sum()
    }

    /// The readout of the header drawn from `words` at the end of a canvas: the canvas, where the
    /// button lies, and the columns from its start where a rule of a bar stands (a run of the
    /// colour of an edge as long as the rule, down the column).
    fn readout_drawn(
        (text, look): (&t3dd_controls::text::Text, &t3dd_controls::widgets::Look),
        words: &crate::readout::Words,
    ) -> (t3dd_controls::canvas::Canvas, Rect, Vec<i64>) {
        let place = ReadoutPlace {
            right: 590,
            y: 4,
            height: look.control,
        };
        let mut canvas = test_canvas(600, 72);
        let button = draw_readout(
            &mut canvas,
            (text, look),
            (place, place),
            (words, theme::chart().danger),
            crate::ui::Look::Resting,
        );
        let rules = (button.x..button.right())
            .filter(|x| {
                (button.y..button.y + button.h)
                    .filter(|y| canvas.pixel(*x, *y) == Some(look.border))
                    .count() as i64
                    >= look.parting.1
            })
            .map(|x| x - button.x)
            .collect();
        (canvas, button, rules)
    }

    /// The three figures of the readout, « N FPS │ X ms │ RAM M Mio », keep their units and the
    /// rules of a bar between them at the same places whatever their digits: « 9 FPS │ 7,0 ms »,
    /// « 99 FPS │ 99,9 ms », « 120 FPS │ 8,6 ms » and « 120 FPS │ 8,0 ms » (a tenth always
    /// written) take the same width, each figure the room of its usual reading (« 999 FPS »,
    /// « 99,9 ms », « RAM 999 Mio »), its words at its end, the free room on the side of the rule
    /// before it; no « · », no bracket. A longer time, 120,0 ms, widens its own room alone.
    #[test]
    fn the_figures_of_the_readout_keep_their_units_and_rules_in_place_whatever_their_digits() {
        let (look, text) = (crate::test_kit::look(2.0), crate::test_kit::text(2.0));
        let line = |words: &crate::readout::Words| {
            format!("{}|{}|{}", words.rate, words.work, words.memory)
        };
        let shown = [
            (111_111, 7_000, "9 FPS|7,0\u{a0}ms|RAM "),
            (10_101, 99_900, "99 FPS|99,9\u{a0}ms|RAM "),
            (8_333, 8_600, "120 FPS|8,6\u{a0}ms|RAM "),
            (8_333, 8_000, "120 FPS|8,0\u{a0}ms|RAM "),
            (8_333, 120_000, "120 FPS|120,0\u{a0}ms|RAM "),
        ]
        .map(|(gap, work, said)| {
            let words = readout_after(
                std::time::Duration::from_micros(gap),
                std::time::Duration::from_micros(work),
            );
            assert!(line(&words).starts_with(said), "{}", line(&words));
            assert!(!line(&words).contains(['·', '(', ')']), "{}", line(&words));
            words
        });
        let wide = |words: &str| text.width(READOUT_STYLE, words);
        // Digits of one width: a « 1 » as wide as an « 8 ».
        assert_eq!(wide("111"), wide("888"), "digits of one width");
        let (usual, usual_width) = readout_figures((&text, &look), &shown[2]);
        assert_eq!(
            usual[0].room,
            by_parts(&text, ("999 FPS", (0, 3))),
            "the room of the images a second"
        );
        assert_eq!(
            usual[1].room,
            by_parts(&text, ("99,9\u{a0}ms", (0, 4))),
            "the room of the time"
        );
        let memory = shown[2].figures()[2].0;
        assert_eq!(
            usual[2].room,
            by_parts(&text, ("RAM 999\u{a0}Mio", (4, 7))).max(by_parts(&text, memory)),
            "the room of the memory"
        );
        let (_, _, usual_rules) = readout_drawn((&text, &look), &shown[2]);
        assert_eq!(usual_rules.len(), 2 * look.edge as usize, "{usual_rules:?}");
        // The last ink before each rule: the end of the unit of the figure before it.
        let unit_ends = |words: &crate::readout::Words| {
            let (canvas, button, rules) = readout_drawn((&text, &look), words);
            let ground = canvas.pixel(0, 0);
            let rule_starts = rules
                .iter()
                .copied()
                .filter(|x| !rules.contains(&(x - 1)))
                .collect::<Vec<_>>();
            let ends = rule_starts
                .iter()
                .map(|rule| {
                    (0..*rule).rev().find(|x| {
                        (button.y..button.y + button.h)
                            .any(|y| canvas.pixel(button.x + x, y) != ground)
                    })
                })
                .collect::<Vec<_>>();
            (rules, ends)
        };
        let (_, usual_ends) = unit_ends(&shown[2]);
        for (at, words) in shown.iter().enumerate() {
            let (laid, width) = readout_figures((&text, &look), words);
            // Its words, measured part by part as they are written, within its room.
            for (figure, (line, _)) in laid.iter().zip(words.figures()) {
                let written = by_parts(&text, line);
                assert!(written <= figure.room, "{}: {written}", line.0);
            }
            let longer = at == 4;
            assert_eq!(width == usual_width, !longer, "{}", line(words));
            assert_eq!(laid[0].room, usual[0].room, "{}", line(words));
            if longer {
                assert!(laid[1].room > usual[1].room, "{}", line(words));
                continue;
            }
            let (rules, ends) = unit_ends(words);
            assert_eq!(rules, usual_rules, "the rules in place: {}", line(words));
            assert_eq!(ends, usual_ends, "the units in place: {}", line(words));
        }
        // The first images of a move, their time not known yet: its room kept, the same width.
        let first = readout_of(
            (std::time::Duration::from_micros(8_333), 3),
            std::time::Duration::from_micros(8_300),
        );
        assert!(
            first.work.is_empty() && !first.rate.is_empty(),
            "{}",
            first.rate
        );
        assert_eq!(
            readout_figures((&text, &look), &first).1,
            usual_width,
            "no move a moment later"
        );
    }

    /// The readout of the header starts with its figure, no glyph before it, whatever its way of
    /// counting: the button is as wide as its figures, the rules between them and its margins, its
    /// first ink a margin in; at rest the memory alone, no rule.
    #[test]
    fn the_readout_starts_with_its_figure_and_no_glyph_before_it() {
        let (look, text) = (crate::test_kit::look(1.0), crate::test_kit::text(1.0));
        let room = look.labelled_tool.0;
        let moving = readout_after(
            std::time::Duration::from_micros(8_333),
            std::time::Duration::from_micros(8_400),
        );
        let resting = crate::readout::Words {
            memory: moving.memory.clone(),
            numbers: [(0, 0), (0, 0), moving.numbers[2]],
            usual: moving.usual.clone(),
            usual_numbers: moving.usual_numbers,
            ..Default::default()
        };
        for (words, rules) in [(&moving, 2), (&resting, 0)] {
            let (canvas, button, drawn) = readout_drawn((&text, &look), words);
            // Each figure and its usual reading measured as written, its number apart.
            let figures = words
                .figures()
                .into_iter()
                .filter(|(figure, _)| !figure.0.is_empty())
                .map(|(figure, usual)| by_parts(&text, figure).max(by_parts(&text, usual)))
                .sum::<i64>();
            assert_eq!(
                button.w,
                2 * room + figures + rules * t3dd_controls::widgets::Rule::parting_length(&look),
                "{}",
                words.rate
            );
            assert_eq!(drawn.len() as i64, rules * look.edge, "{drawn:?}");
            let ground = canvas.pixel(0, 0);
            let first = (button.x..button.right())
                .find(|x| (button.y..button.y + button.h).any(|y| canvas.pixel(*x, y) != ground));
            assert!(
                first.is_some_and(|x| x >= button.x + room),
                "{}: nothing before the words, the first ink at {first:?}",
                words.rate
            );
        }
    }
}

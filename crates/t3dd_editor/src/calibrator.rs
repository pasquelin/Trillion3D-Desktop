//! The calibrator of the test scenes (`011-affichage-a-l-ecran-et-latence`; docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md
//! §3.12, step 7): the submenu Tools › Debug, the tab « Test scene calibrator » among the
//! documents, split in one to four panes, and the windows of their own of the views past them.
//!
//! **What it keeps** ([`CalibratorKept`], written by the commands `editor.calibrator.*` alone):
//! the views open, each a test scene of the catalogue or the test image of a backend, in a pane
//! or in a window of its own; the layout of the tab and its boundaries; the view chosen, whose
//! details the panel of the details shows. **What it shows** ([`CalibratorShown`], the window's):
//! the split of the tab, the list of the test scenes in its first free pane, and each view: an
//! empty pane that describes its test scene, the test image its program made, or why it could not.
//!
//! **What plays.** A test scene of the catalogue plays nothing yet: the engine does not list them
//! before `test_scenes.list` (time 3); the calibrator reads a table of example
//! (`sample_data::SCENES`), and each is greyed with what it waits for. The test image plays: its
//! program (`p2-image-d-essai`) is launched beside the editor, its file read off the loop
//! (`child.rs`). A test scene that times what the screen shows never plays in a pane: its pane says
//! it is played in the window of its own program (A1.2 C).
//!
//! Closed, it costs nothing: no program, no thread, no image; the menu is a fixed table.

use crate::command::Action;
use crate::labels::{self, Label, Language};
use crate::sample_data::{SCENE_COUNT, SCENES, SceneFamily, SceneSample};
use crate::ui::{Hit, Paint, Rect};
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Style;
use t3dd_controls::widgets::{
    ActionLine, ActionWords, Cells, Column, ImagePane, Intent, Look, MOST_PANES, PaneLayout,
    PaneSplit, PanelHead, PanelNote, PanelTitle, Segment, Segmented, SplitEdge, Table, Tool,
};
use t3dd_gpu::BackendChoice;

/// Fixed (format): the domain of the settings of the test scenes themselves (`test_scenes.*`),
/// which the details of a test scene link to (A1.2 G).
pub(crate) const OWN_DOMAIN: &str = "test_scenes";

/// Fixed (format): the name the test image of a backend is opened by, beside the names of the test
/// scenes (`editor.calibrator.open {"name": "test-image", "backend": "metal"}`).
pub(crate) const TEST_IMAGE: &str = "test-image";

/// Fixed (structure): the backends a row of the test image is written for, in the order of the
/// menu: those `gpu.backend` names, but the automatic choice, which is no backend, and a
/// console's, which comes with the crate of its maker (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md).
pub(crate) const TEST_IMAGE_BACKENDS: [BackendChoice; 4] = [
    BackendChoice::Reference,
    BackendChoice::Metal,
    BackendChoice::Vulkan,
    BackendChoice::D3d12,
];

/// Whether the program of the test image takes `backend` here: its `--backend` takes the
/// reference, on every system, and Metal on macOS, the one system of Apple the editor runs on
/// (`examples/p2-image-d-essai`, its option `--backend`).
pub(crate) fn backend_held(backend: BackendChoice) -> bool {
    match backend {
        BackendChoice::Reference => true,
        BackendChoice::Metal => cfg!(target_os = "macos"),
        BackendChoice::Auto
        | BackendChoice::Vulkan
        | BackendChoice::D3d12
        | BackendChoice::Console => false,
    }
}

/// What a view shows: a test scene of the catalogue, by its place, or the test image of a backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Subject {
    Scene(usize),
    TestImage(BackendChoice),
}

/// Why a subject does not play here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Greyed {
    /// A test scene the engine does not play yet: the lots it waits for.
    Waits(&'static str),
    /// A backend the program of the test image does not take.
    NotHeld(BackendChoice),
}

impl Greyed {
    /// What it says in `language`.
    pub(crate) fn words(self, language: Language) -> String {
        match self {
            Self::Waits(lots) => labels::filled(Label::SceneWaitsFor.text(language), &[lots]),
            Self::NotHeld(backend) => labels::filled(
                Label::BackendNotHeld.text(language),
                &[backend_words(backend, language)],
            ),
        }
    }
}

/// The words of `backend` in `language`: the reference translated, the others by their names.
pub(crate) fn backend_words(backend: BackendChoice, language: Language) -> &'static str {
    match backend {
        BackendChoice::Reference => Label::BackendReference.text(language),
        BackendChoice::Metal => "Metal",
        BackendChoice::Vulkan => "Vulkan",
        BackendChoice::D3d12 => Label::BackendD3d12.text(language),
        BackendChoice::Auto | BackendChoice::Console => backend.as_str(),
    }
}

impl Subject {
    /// The subject `name` names (a test scene of the catalogue, or [`TEST_IMAGE`] with the backend
    /// `backend` names, the reference when none); none when nothing has that name, or a backend
    /// is given to a test scene.
    pub(crate) fn named(name: &str, backend: Option<&str>) -> Option<Self> {
        if name == TEST_IMAGE {
            let backend = match backend {
                None => BackendChoice::Reference,
                Some(words) => TEST_IMAGE_BACKENDS
                    .into_iter()
                    .find(|one| one.as_str() == words)?,
            };
            return Some(Self::TestImage(backend));
        }
        if backend.is_some() {
            return None;
        }
        SCENES
            .iter()
            .position(|scene| scene.name == name)
            .map(Self::Scene)
    }

    /// Its name, as `editor.calibrator.open` takes it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Scene(place) => scene(place).name,
            Self::TestImage(_) => TEST_IMAGE,
        }
    }

    /// The backend of a test image.
    pub(crate) fn backend(self) -> Option<BackendChoice> {
        match self {
            Self::Scene(_) => None,
            Self::TestImage(backend) => Some(backend),
        }
    }

    /// Whether its program runs: a test image whose backend the program takes.
    pub(crate) fn plays(self) -> bool {
        matches!(self, Self::TestImage(_)) && self.greyed().is_none()
    }

    /// Whether it times what the screen shows: never in a pane (A1.2 C).
    pub(crate) fn timed(self) -> bool {
        matches!(self, Self::Scene(place) if scene(place).timed)
    }

    /// Why it does not play here, if it does not.
    pub(crate) fn greyed(self) -> Option<Greyed> {
        match self {
            Self::Scene(place) => Some(Greyed::Waits(scene(place).waits_for)),
            Self::TestImage(backend) if backend_held(backend) => None,
            Self::TestImage(backend) => Some(Greyed::NotHeld(backend)),
        }
    }

    /// The domains of settings of the systems it judges (`concerns`, A1.5): the test image, the
    /// card's alone.
    pub(crate) fn concerns(self) -> &'static [&'static str] {
        match self {
            Self::Scene(place) => scene(place).concerns,
            Self::TestImage(_) => &["gpu"],
        }
    }

    /// The title of its pane in `language`: the name of its test scene, or the row of its test
    /// image.
    pub(crate) fn title(self, language: Language) -> String {
        match self {
            Self::Scene(place) => scene(place).name.to_owned(),
            Self::TestImage(backend) => labels::filled(
                Label::TestImageOf.text(language),
                &[backend_words(backend, language)],
            ),
        }
    }

    /// What its empty pane says in `language`: a test scene, its name, its family, its two
    /// sentences, what it measures and what it waits for; one that times the screen, that it is
    /// played in its own window; a test image, why it does not play, or that it is being made.
    pub(crate) fn described(self, language: Language) -> String {
        match self {
            Self::Scene(place) => {
                let scene = scene(place);
                let [shows, right, measures] = crate::sample_data::scene_words(place, language);
                let mut out = labels::filled(
                    Label::DescribeScene.text(language),
                    &[
                        scene.name,
                        family_label(scene.family).text(language),
                        shows,
                        right,
                        measures,
                        scene.waits_for,
                    ],
                );
                if scene.timed {
                    out.push(' ');
                    out.push_str(Label::PlayedInWindow.text(language));
                }
                out
            }
            Self::TestImage(_) => match self.greyed() {
                Some(greyed) => greyed.words(language),
                None => Label::TestImageRunning.text(language).to_owned(),
            },
        }
    }
}

/// The test scene of place `place` in the catalogue; the first past its end (a place a command
/// checked: never past it).
fn scene(place: usize) -> &'static SceneSample {
    SCENES.get(place).unwrap_or(&SCENES[0])
}

/// The label of the family `family`.
pub(crate) const fn family_label(family: SceneFamily) -> Label {
    match family {
        SceneFamily::Optimisation => Label::FamilyOptimisation,
        SceneFamily::Motion => Label::FamilyMotion,
        SceneFamily::Ghosting => Label::FamilyGhosting,
        SceneFamily::DirectLight => Label::FamilyDirectLight,
        SceneFamily::IndirectLight => Label::FamilyIndirectLight,
        SceneFamily::Reflections => Label::FamilyReflections,
        SceneFamily::Shadows => Label::FamilyShadows,
        SceneFamily::ObjectDetail => Label::FamilyObjectDetail,
        SceneFamily::WorldDetail => Label::FamilyWorldDetail,
        SceneFamily::Flicker => Label::FamilyFlicker,
        SceneFamily::Transparency => Label::FamilyTransparency,
    }
}

/// The label of the layout `layout`.
pub(crate) const fn layout_label(layout: PaneLayout) -> Label {
    match layout {
        PaneLayout::Single => Label::LayoutOne,
        PaneLayout::SideBySide => Label::LayoutAcross,
        PaneLayout::Stacked => Label::LayoutDown,
        PaneLayout::Three => Label::LayoutThree,
        PaneLayout::Four => Label::LayoutFour,
    }
}

/// The bubble of the layout `layout`: what showing it gives.
pub(crate) const fn layout_hint(layout: PaneLayout) -> Label {
    match layout {
        PaneLayout::Single => Label::LayoutOneHint,
        PaneLayout::SideBySide => Label::LayoutAcrossHint,
        PaneLayout::Stacked => Label::LayoutDownHint,
        PaneLayout::Three => Label::LayoutThreeHint,
        PaneLayout::Four => Label::LayoutFourHint,
    }
}

/// Fixed (format): the names `editor.calibrator.layout.set` takes, in the order of
/// [`PaneLayout::ALL`].
pub(crate) const LAYOUT_NAMES: [(PaneLayout, &str); PaneLayout::ALL.len()] = [
    (PaneLayout::Single, "one"),
    (PaneLayout::SideBySide, "two_across"),
    (PaneLayout::Stacked, "two_down"),
    (PaneLayout::Three, "three"),
    (PaneLayout::Four, "four"),
];

/// The one `table` names `name`: a layout, a boundary, a place, by the name a command gives.
pub(crate) fn named<T: Copy>(table: &[(T, &str)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, one)| *one == name)
        .map(|(value, _)| *value)
}

/// The name `table` gives `value`; none for one it does not name.
pub(crate) fn name_of<T: PartialEq>(table: &[(T, &'static str)], value: T) -> &'static str {
    table
        .iter()
        .find(|(one, _)| *one == value)
        .map_or("", |(_, name)| name)
}

/// Fixed (format): the names of the boundaries `editor.calibrator.split.set` takes: between the
/// columns, between the rows.
pub(crate) const EDGE_NAMES: [(SplitEdge, &str); 2] =
    [(SplitEdge::Across, "across"), (SplitEdge::Down, "down")];

/// Fixed (structure): the room for the views made once: four panes and as many windows.
const VIEWS_ROOM: usize = MOST_PANES * crate::numbers::TWICE_USIZE;

/// Fixed (structure): the tools of the head of a pane, before the button that closes it: launch
/// again (a test image only), the settings it judges. The button that puts a view in a window of
/// its own comes with that window (its command, `editor.calibrator.view.move`, is there already:
/// `009-editeur`).
const PANE_TOOLS: usize = 2;

/// Fixed (structure): the order the columns of the list of the test scenes are let go in when it
/// is narrow: what it waits for first, then its family; its name never.
const WAITS_DROPS: u8 = 1;
/// Fixed (structure): see [`WAITS_DROPS`].
const FAMILY_DROPS: u8 = WAITS_DROPS + 1;

/// Where a view is opened: in a pane of the tab, or in a window of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Pane,
    Window,
}

/// Fixed (format): in a list of views (`--open calibrator.<views>`), the sign between two views.
const VIEWS_APART: char = ',';

/// Fixed (format): in a list of views, the sign before the backend of a test image.
const BACKEND_MARK: char = '@';

/// The subjects of the list `views` (apart by commas, each the name of a test scene, `@` and a
/// backend after it for a test image), every name read before any is used: the first that names
/// nothing refuses the whole list (it is given back).
pub(crate) fn subjects_named(views: &str) -> Result<Vec<Subject>, &str> {
    views
        .split(VIEWS_APART)
        .map(|view| {
            let (scene, backend) = view
                .split_once(BACKEND_MARK)
                .map_or((view, None), |(scene, backend)| (scene, Some(backend)));
            Subject::named(scene, backend).ok_or(view)
        })
        .collect()
}

/// Fixed (format): the names of the places `editor.calibrator.open` takes.
pub(crate) const PLACE_NAMES: [(Place, &str); 2] =
    [(Place::Pane, "pane"), (Place::Window, "window")];

/// A view open: its number (never given twice in a session), its subject, whether it is in a
/// window of its own, and how many times its program was asked to start (a restart asks once
/// more).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct View {
    pub(crate) id: u32,
    pub(crate) subject: Subject,
    pub(crate) apart: bool,
    pub(crate) launches: u32,
}

impl View {
    /// Whether its program runs: a test image whose backend the program takes, in a pane. A view
    /// in a window of its own plays nothing until that window shows it (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md,
    /// amendment 23, point 10): no program makes an image nothing shows.
    pub(crate) fn plays(&self) -> bool {
        self.subject.plays() && !self.apart
    }

    /// Whether what the launch numbered `launch` delivered is for it: it plays, and that launch is
    /// the one it waits for (an older launch, or one for a view gone to a window of its own, is
    /// let go).
    pub(crate) fn takes(&self, launch: u32) -> bool {
        self.plays() && self.launches == launch
    }

    /// Where it is: a pane, or a window of its own.
    pub(crate) fn place(&self) -> Place {
        if self.apart {
            Place::Window
        } else {
            Place::Pane
        }
    }
}

/// What the commands keep of the calibrator: its views, in the order they were opened (those in
/// panes in the order of reading of the panes), the layout of its tab and its boundaries (none:
/// the share of a new split, `controls.look.pane_split`), the view chosen, and the number the
/// next view takes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CalibratorKept {
    views: Vec<View>,
    layout: PaneLayout,
    shares: [Option<f64>; EDGE_NAMES.len()],
    chosen: Option<u32>,
    next: u32,
}

/// Why a command of the calibrator is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CalibratorRefusal {
    /// No view has that number.
    NoView,
    /// The layout holds fewer panes than the views in panes.
    TooFewPanes,
    /// Every pane of the tab is taken.
    PanesTaken,
}

impl Default for CalibratorKept {
    fn default() -> Self {
        Self::new()
    }
}

impl CalibratorKept {
    /// No view, one pane. Its room for the views made once: four panes and as many windows.
    pub(crate) fn new() -> Self {
        Self {
            views: Vec::with_capacity(VIEWS_ROOM),
            layout: PaneLayout::Single,
            shares: [None; EDGE_NAMES.len()],
            chosen: None,
            next: 1,
        }
    }

    /// The views open.
    pub(crate) fn views(&self) -> &[View] {
        &self.views
    }

    /// The view numbered `id`.
    pub(crate) fn view(&self, id: u32) -> Option<&View> {
        self.views.iter().find(|view| view.id == id)
    }

    /// The views in panes, in the order of reading of the panes.
    pub(crate) fn paned(&self) -> impl Iterator<Item = &View> {
        self.views.iter().filter(|view| !view.apart)
    }

    /// How many views are in panes.
    pub(crate) fn paned_count(&self) -> usize {
        self.paned().count()
    }

    /// The layout of the tab.
    pub(crate) fn layout(&self) -> PaneLayout {
        self.layout
    }

    /// The share of the boundary `edge`, if one was set.
    pub(crate) fn share(&self, edge: SplitEdge) -> Option<f64> {
        self.shares[edge_place(edge)]
    }

    /// The view chosen.
    pub(crate) fn chosen(&self) -> Option<u32> {
        self.chosen
    }

    /// Refused for a view asked in a pane (`place`) while every pane is taken: past them, a view
    /// asked nowhere opens in a window of its own.
    pub(crate) fn room_for(&self, place: Option<Place>) -> Result<(), CalibratorRefusal> {
        if place == Some(Place::Pane) && self.paned_count() >= MOST_PANES {
            return Err(CalibratorRefusal::PanesTaken);
        }
        Ok(())
    }

    /// Opens `subject` in a new view, at `place` (none: the next free pane, else a window of its
    /// own past the panes): the tab passes to the layout that holds its panes. The view chosen;
    /// its number.
    pub(crate) fn open(&mut self, subject: Subject, place: Option<Place>) -> u32 {
        let paned = self.paned_count();
        let apart = place == Some(Place::Window) || paned >= MOST_PANES;
        if !apart {
            self.hold_one_more(paned);
        }
        let id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        self.views.push(View {
            id,
            subject,
            apart,
            launches: 1,
        });
        self.chosen = Some(id);
        id
    }

    /// The tab passes to the layout that holds a pane past the `paned` views in panes, if it holds
    /// fewer.
    fn hold_one_more(&mut self, paned: usize) {
        if self.layout.panes() <= paned {
            self.layout = PaneLayout::holding(paned + 1).unwrap_or(PaneLayout::Four);
        }
    }

    /// Closes the view `id`: the views after it in panes move up a pane; the tab keeps its
    /// layout. Whether there was one.
    pub(crate) fn close(&mut self, id: u32) -> bool {
        let Some(place) = self.views.iter().position(|view| view.id == id) else {
            return false;
        };
        self.views.remove(place);
        if self.chosen == Some(id) {
            self.chosen = self.views.last().map(|view| view.id);
        }
        true
    }

    /// Closes every view.
    pub(crate) fn close_all(&mut self) {
        self.views.clear();
        self.chosen = None;
    }

    /// Asks the program of the view `id` to start again.
    pub(crate) fn restart(&mut self, id: u32) -> Result<(), CalibratorRefusal> {
        let view = self
            .views
            .iter_mut()
            .find(|view| view.id == id)
            .ok_or(CalibratorRefusal::NoView)?;
        view.launches = view.launches.wrapping_add(1);
        Ok(())
    }

    /// Puts the view `id` in a window of its own (`apart`), or back in the next free pane, where
    /// its program is launched anew (a launch numbered apart from the one before); the tab
    /// passes to the layout that holds its panes. Refused back in a tab whose four panes are taken.
    pub(crate) fn set_apart(&mut self, id: u32, apart: bool) -> Result<(), CalibratorRefusal> {
        let paned = self.paned_count();
        let place = self
            .views
            .iter()
            .position(|view| view.id == id)
            .ok_or(CalibratorRefusal::NoView)?;
        if self.views[place].apart == apart {
            return Ok(());
        }
        if !apart {
            self.room_for(Some(Place::Pane))?;
            self.hold_one_more(paned);
            // Back in the next free pane: after the views in panes.
            let mut view = self.views.remove(place);
            view.apart = false;
            // A launch of its own: the thread of the launch before, still ending, never takes
            // the folder or the image of this one.
            view.launches = view.launches.wrapping_add(1);
            self.views.push(view);
        } else {
            self.views[place].apart = true;
        }
        Ok(())
    }

    /// Refused for a layout that holds fewer panes than the views in panes.
    pub(crate) fn fits(&self, layout: PaneLayout) -> Result<(), CalibratorRefusal> {
        if layout.panes() < self.paned_count() {
            return Err(CalibratorRefusal::TooFewPanes);
        }
        Ok(())
    }

    /// The layout of the tab; refused for one that holds fewer panes than the views in panes.
    pub(crate) fn set_layout(&mut self, layout: PaneLayout) -> Result<(), CalibratorRefusal> {
        self.fits(layout)?;
        self.layout = layout;
        Ok(())
    }

    /// The share of the boundary `edge`, a number from 0 to 1.
    pub(crate) fn set_share(&mut self, edge: SplitEdge, share: f64) {
        self.shares[edge_place(edge)] = Some(share.clamp(0.0, 1.0));
    }

    /// Chooses the view `id`.
    pub(crate) fn choose(&mut self, id: u32) -> Result<(), CalibratorRefusal> {
        if self.view(id).is_none() {
            return Err(CalibratorRefusal::NoView);
        }
        self.chosen = Some(id);
        Ok(())
    }
}

/// The place of `edge` among the shares.
const fn edge_place(edge: SplitEdge) -> usize {
    match edge {
        SplitEdge::Across => 0,
        SplitEdge::Down => 1,
    }
}

/// A row of Tools › Debug (A1.2 A), in its order: the calibrator; a rule; a heading per family,
/// under it a row per test scene; a heading of the test images, a row per backend; a rule; the
/// row that closes them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuRow {
    Calibrator,
    Rule,
    Heading(Label),
    /// A test scene, or the test image of a backend.
    Open(Subject),
    CloseAll,
}

/// Fixed (structure): the rows of Tools › Debug over the families: the calibrator, then a rule.
const HEAD_ROWS: usize = 2;

/// Fixed (structure): the rows of Tools › Debug under the test images: a rule, then the row that
/// closes them all.
const TAIL_ROWS: usize = 2;

/// Fixed (structure): the rows of Tools › Debug: those over the families and under the test
/// images, a heading per family and one for the test images, a row per test scene and per backend.
pub(crate) const MENU_ROWS: usize =
    HEAD_ROWS + TAIL_ROWS + SceneFamily::ALL.len() + 1 + SCENE_COUNT + TEST_IMAGE_BACKENDS.len();

/// The rows of Tools › Debug, in their order: written once, read by the bar of the system and by
/// `editor.calibrator.menu`.
pub(crate) const MENU: [MenuRow; MENU_ROWS] = {
    let mut rows = [MenuRow::Rule; MENU_ROWS];
    rows[0] = MenuRow::Calibrator;
    let mut at = HEAD_ROWS;
    let mut family = 0;
    while family < SceneFamily::ALL.len() {
        rows[at] = MenuRow::Heading(family_label(SceneFamily::ALL[family]));
        at += 1;
        let mut place = 0;
        while place < SCENE_COUNT {
            if SCENES[place].family as usize == family {
                rows[at] = MenuRow::Open(Subject::Scene(place));
                at += 1;
            }
            place += 1;
        }
        family += 1;
    }
    rows[at] = MenuRow::Heading(Label::TestImages);
    at += 1;
    let mut backend = 0;
    while backend < TEST_IMAGE_BACKENDS.len() {
        rows[at] = MenuRow::Open(Subject::TestImage(TEST_IMAGE_BACKENDS[backend]));
        at += 1;
        backend += 1;
    }
    // A rule at `at`, then the row that closes them all, the last.
    rows[at + 1] = MenuRow::CloseAll;
    assert!(
        at + TAIL_ROWS == MENU_ROWS,
        "every row of the debug menu has its place"
    );
    rows
};

/// Fixed (structure): the place of the calibrator among the documents: past those of the project
/// (`editor.document.open {"document": 7}` opens its tab).
pub(crate) const CALIBRATOR_DOCUMENT: usize = crate::sample_data::DOCUMENT_COUNT;

impl MenuRow {
    /// Its words in `language`; a row greyed says why after its name, the menu of the system
    /// having no bubble on a row (`muda`, docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md A1.14).
    pub(crate) fn words(self, language: Language) -> String {
        match self {
            Self::Calibrator => Label::CalibratorTitle.text(language).to_owned(),
            Self::Rule => String::new(),
            Self::Heading(label) => label.text(language).to_owned(),
            Self::Open(subject) => {
                let mut out = subject.title(language);
                if let Some(greyed) = subject.greyed() {
                    out.push_str(" — ");
                    out.push_str(&greyed.words(language));
                }
                out
            }
            Self::CloseAll => Label::CloseAllScenes.text(language).to_owned(),
        }
    }

    /// The action it plays when clicked; none for a heading, a rule, a greyed row.
    pub(crate) fn action(self) -> Option<Action> {
        match self {
            Self::Calibrator => Some(Action::DocumentOpen(number(CALIBRATOR_DOCUMENT))),
            Self::Rule | Self::Heading(_) => None,
            Self::Open(subject) => subject
                .greyed()
                .is_none()
                .then_some(Action::CalibratorOpen(subject)),
            Self::CloseAll => Some(Action::CalibratorCloseAll),
        }
    }

    /// Whether it can be played as `kept` stands: closing them all while one is open.
    pub(crate) fn enabled(self, kept: &CalibratorKept) -> bool {
        match self {
            Self::CloseAll => !kept.views().is_empty(),
            _ => self.action().is_some(),
        }
    }
}

/// The number a command takes for the place `place`.
fn number(place: usize) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

/// What the program of a view is doing, as the window last heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ViewState {
    /// It plays nothing: its pane describes it.
    Describing,
    /// Its program makes the test image.
    Making,
    /// The image its program made is shown.
    Shown,
    /// Its program failed: why. The editor goes on.
    Failed(crate::child::Failure),
}

impl ViewState {
    /// Its name, as `editor.calibrator.status` says it.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Describing => "describing",
            Self::Making => "making",
            Self::Shown => "shown",
            Self::Failed(_) => "failed",
        }
    }
}

/// A view as the window shows it: its number, its subject, its pane of an image, the words of its
/// head and of its empty pane (written when it opens or its state or the language changes, never
/// at an image), and the state of its program.
#[derive(Debug)]
pub(crate) struct ViewShown {
    pub(crate) id: u32,
    pub(crate) subject: Subject,
    pub(crate) image: ImagePane,
    title: String,
    words: String,
    pub(crate) state: ViewState,
}

/// What the window shows of the calibrator: the split of its tab, the list of the test scenes in
/// its first free pane, each view; the language their words are written in.
#[derive(Debug)]
pub(crate) struct CalibratorShown {
    pub(crate) split: PaneSplit,
    pub(crate) list: Table,
    pub(crate) views: Vec<ViewShown>,
    language: Option<Language>,
    /// Where its panes were last laid: the room of the split, and the room of the image of each
    /// view in a pane, which a test image is scaled for off the loop.
    pub(crate) body: Rect,
    laid: [Option<(u32, Rect)>; MOST_PANES],
    /// The shares of the boundaries as last set from what is kept.
    shares: Option<[f64; EDGE_NAMES.len()]>,
    /// The run of the layouts: the one under the pointer, the one pressed.
    pub(crate) layouts: Segmented,
    /// Its words, measured once for a language and a look.
    measured: Option<Measured>,
    /// The views waiting for their window of their own (`009-editeur`,
    /// point 10): the first of them and how many, and the line that says so, written when they
    /// change.
    waiting: Option<(u32, usize)>,
    waiting_words: String,
    /// The share of the width of its list each column but the name takes
    /// (`editor.calibrator.list_column_share`).
    pub(crate) column_share: f64,
    /// The version of the settings of the calibrator it last took ([`Self::follow_settings`]).
    settings_version: Option<u64>,
}

/// What the calibrator measured of its words, kept until the language or the look changes: the
/// segments of its layouts, and the note of a test image.
#[derive(Debug, Clone, Copy)]
struct Measured {
    language: Language,
    look: Look,
    layouts: [Segment<'static>; PaneLayout::ALL.len()],
    note: PanelNote<'static>,
}

impl Default for CalibratorShown {
    fn default() -> Self {
        Self::new()
    }
}

impl CalibratorShown {
    /// Nothing shown. Its room for the views made once.
    pub(crate) fn new() -> Self {
        Self {
            split: PaneSplit::new(PaneLayout::Single, f64::NAN),
            list: Table::default(),
            views: Vec::with_capacity(VIEWS_ROOM),
            language: None,
            body: Rect::default(),
            laid: [None; MOST_PANES],
            shares: None,
            layouts: Segmented::default(),
            measured: None,
            waiting: None,
            waiting_words: String::new(),
            column_share: crate::settings::CalibratorSettings::default().list_column_share,
            settings_version: None,
        }
    }

    /// Takes the settings of the calibrator `settings`, at `version`, if that version is not the
    /// one it took last: a setting changed applies at once, and nothing is read again while none
    /// changes. Whether what it shows changed.
    pub(crate) fn follow_settings(
        &mut self,
        settings: &crate::settings::CalibratorSettings,
        version: u64,
    ) -> bool {
        if self.settings_version == Some(version) {
            return false;
        }
        self.settings_version = Some(version);
        let changed = self.column_share != settings.list_column_share;
        self.column_share = settings.list_column_share;
        changed
    }

    /// The bubble of the layout under the pointer in the run at `rect`, and where it lies.
    pub(crate) fn layout_tip(&self, look: &Look, rect: Rect) -> Option<(Rect, &'static str)> {
        let measured = self.measured.as_ref()?;
        self.layouts.tip(look, rect, &measured.layouts)
    }

    /// The words of the calibrator measured for `language` in `look`: measured again only when
    /// either changed (the look is made again at each image, a zoom or a density changes it).
    fn measured(
        &mut self,
        text: &t3dd_controls::text::Text,
        look: &Look,
        language: Language,
    ) -> Measured {
        match self.measured {
            Some(measured) if measured.language == language && measured.look == *look => measured,
            _ => {
                let layouts = PaneLayout::ALL.map(|layout| {
                    let (words, hint) = (layout_label(layout), layout_hint(layout));
                    Segment::new(text, look, (words.text(language), hint.text(language)))
                });
                let note = PanelNote::new(text, Label::TestImageFixed.text(language));
                let measured = Measured {
                    language,
                    look: *look,
                    layouts,
                    note,
                };
                self.measured = Some(measured);
                measured
            }
        }
    }

    /// Shows the views `kept` holds, in `language`, the split at the layout and the shares kept
    /// (`share`: the share of a new split): a view opened gets its pane and its words, one closed
    /// is let go, the words written again for another language. Whether what it shows changed.
    pub(crate) fn follow(&mut self, kept: &CalibratorKept, language: Language, share: f64) -> bool {
        let before = (self.views.len(), self.language);
        self.views.retain(|shown| {
            kept.view(shown.id)
                .is_some_and(|view| view.subject == shown.subject)
        });
        let mut changed = before.0 != self.views.len();
        for view in kept.views() {
            if self.views.iter().any(|shown| shown.id == view.id) {
                continue;
            }
            let state = if view.plays() {
                ViewState::Making
            } else {
                ViewState::Describing
            };
            self.views.push(ViewShown {
                id: view.id,
                subject: view.subject,
                image: ImagePane::new(),
                title: view.subject.title(language),
                words: view.subject.described(language),
                state,
            });
            changed = true;
        }
        if before.1 != Some(language) {
            self.language = Some(language);
            for shown in &mut self.views {
                shown.title = shown.subject.title(language);
                shown.write_words(language);
            }
            changed = true;
        }
        // The views waiting for their window: the line says how many, written when it changes.
        let waiting = kept
            .views()
            .iter()
            .find(|view| view.apart)
            .map(|first| (first.id, kept.views().len() - kept.paned_count()));
        if self.waiting != waiting || before.1 != Some(language) {
            self.waiting = waiting;
            self.waiting_words.clear();
            if let Some((_, count)) = waiting {
                let count = count.to_string();
                labels::fill(
                    &mut self.waiting_words,
                    Label::ViewsWaitWindow.text(language),
                    &[count.as_str()],
                );
            }
            changed = true;
        }
        self.split.set_layout(kept.layout());
        // The boundaries set again only when what is kept of them, or the share of a new split,
        // moved: a boundary being dragged is never put back by a write of something else.
        let shares = EDGE_NAMES.map(|(edge, _)| kept.share(edge).unwrap_or(share));
        if self.shares != Some(shares) {
            self.shares = Some(shares);
            for ((edge, _), share) in EDGE_NAMES.into_iter().zip(shares) {
                self.split.set_share(edge, share);
            }
        }
        changed
    }

    /// The room of the image of the view `id` in its pane, as last laid; none laid yet: no room,
    /// the image is scaled once when it is first drawn.
    pub(crate) fn laid_at(&self, id: u32) -> Rect {
        self.laid
            .iter()
            .flatten()
            .find(|(view, _)| *view == id)
            .map_or(Rect::default(), |(_, room)| *room)
    }

    /// The views in panes and the room of the image of each, as last laid.
    pub(crate) fn laid(&self) -> impl Iterator<Item = (u32, Rect)> + '_ {
        self.laid.iter().flatten().copied()
    }

    /// The view numbered `id`, to change.
    pub(crate) fn view_mut(&mut self, id: u32) -> Option<&mut ViewShown> {
        self.views.iter_mut().find(|shown| shown.id == id)
    }

    /// The view numbered `id`.
    pub(crate) fn view(&self, id: u32) -> Option<&ViewShown> {
        self.views.iter().find(|shown| shown.id == id)
    }
}

impl ViewShown {
    /// Its state is `state` from now: the words of its empty pane written again; whether it
    /// changed.
    pub(crate) fn set_state(&mut self, state: ViewState, language: Language) -> bool {
        if self.state == state {
            return false;
        }
        self.state = state;
        self.write_words(language);
        true
    }

    /// Writes the words of its empty pane in `language`, as its state stands.
    fn write_words(&mut self, language: Language) {
        self.words = match &self.state {
            ViewState::Failed(why) => labels::filled(
                Label::TestImageFailed.text(language),
                &[why.words(language).as_str()],
            ),
            _ => self.subject.described(language),
        };
    }

    /// What its empty pane says, as last written.
    #[cfg(test)]
    pub(crate) fn words(&self) -> &str {
        &self.words
    }
}

/// The cells of the list of the test scenes, in `language`: the name, the family, what it waits
/// for. Read one by one, nothing built.
struct SceneCells(Language);

impl Cells for SceneCells {
    fn rows(&self) -> usize {
        SCENE_COUNT
    }

    fn cell(&self, row: usize, column: usize) -> &str {
        let scene = scene(row);
        match column {
            0 => scene.name,
            1 => family_label(scene.family).text(self.0),
            _ => scene.waits_for,
        }
    }
}

/// Fixed (structure): the columns of the list of the test scenes: its name, its family, what it
/// waits for.
const LIST_COLUMNS: usize = 3;

/// The columns of the list of the test scenes in `language`, `width` pixels wide each but the
/// first. No allocation.
fn list_columns(language: Language, width: i64) -> [Column<'static>; LIST_COLUMNS] {
    let column = |title: Label, drops: u8| Column {
        title: title.text(language),
        width,
        drops,
        numeric: false,
    };
    [
        column(Label::ColumnTestScene, 0),
        column(Label::ColumnFamily, FAMILY_DROPS),
        column(Label::ColumnWaitsFor, WAITS_DROPS),
    ]
}

/// The list of the test scenes, laid in the pane at `pane`: under the sentence that says what to
/// do, the table. Where the table lies.
fn list_rect(paint: &Paint<'_>, pane: Rect) -> Rect {
    let look = paint.inputs.look;
    pane.inset(look.gap).split_top(look.control).1
}

/// Takes `event` for the list of the test scenes laid at `rect` (as [`list_rect`] lays it): the
/// test scene chosen opens in the free pane ([`Action::CalibratorOpen`]).
pub(crate) fn list_event(
    shown: &mut CalibratorShown,
    event: t3dd_controls::widgets::Event<'_>,
    (look, language): (&t3dd_controls::widgets::Look, Language),
    rect: Rect,
) -> (bool, Option<Action>) {
    let columns = list_columns(language, column_width(rect, shown.column_share));
    let before = shown.list;
    let intent = shown
        .list
        .event(event, look, rect, (&columns, &SceneCells(language)));
    let action = match intent {
        t3dd_controls::widgets::TableIntent::Choose(row)
        | t3dd_controls::widgets::TableIntent::Open(row)
            if row < SCENE_COUNT =>
        {
            // Chosen, the row is let go: the list shows none chosen when it shows again.
            shown.list.chosen = None;
            Some(Action::CalibratorOpen(Subject::Scene(row)))
        }
        _ => None,
    };
    (shown.list != before || action.is_some(), action)
}

/// The width of a column of the list but the first, in a table at `rect`: its `share` of the
/// width each (`editor.calibrator.list_column_share`), the name of the test scene taking what they
/// leave.
fn column_width(rect: Rect, share: f64) -> i64 {
    share_of(rect.w, share)
}

/// The part `share` (bounded to between none and all) of `length` pixels, rounded to a pixel, never
/// past `length`.
fn share_of(length: i64, share: f64) -> i64 {
    let length = length.max(0);
    // A length of pixels is far within the integers a double holds whole (2^53).
    let part = (length as f64 * share.clamp(0.0, 1.0)).round() as i64;
    part.clamp(0, length)
}

/// Paints the tab of the calibrator at `rect`, as `kept` stands: the bar of its layouts, then its
/// panes; the first free pane holds the list of the test scenes. Allocates nothing: every word is
/// written when it changes ([`CalibratorShown::follow`]).
pub(crate) fn paint(paint: &mut Paint<'_>, rect: Rect, kept: &CalibratorKept) {
    let look = paint.inputs.look;
    let bar_height = Segmented::height(&look) + look.gap * crate::numbers::TWICE;
    let (bar, body) = rect.split_top(bar_height);
    layout_bar(paint, bar, kept);
    let laid = paint.inputs.calibrator.split.lay(&look, body);
    paint.inputs.calibrator.body = body;
    paint.inputs.calibrator.laid = [None; MOST_PANES];
    let mut paned = kept.paned();
    let mut list_shown = false;
    for (place, pane) in laid.panes().iter().enumerate() {
        match paned.next() {
            Some(view) => {
                let room = pane.split_top(PanelHead::height(&look)).1;
                if let Some(laid) = paint.inputs.calibrator.laid.get_mut(place) {
                    *laid = Some((view.id, room));
                }
                paint_view(paint, *pane, (view.id, kept.chosen() == Some(view.id)));
            }
            None if !list_shown => {
                list_shown = true;
                paint_list(paint, *pane);
            }
            None => {
                let words = paint.word(Label::PaneFree);
                t3dd_controls::widgets::Ground::flat(paint.canvas, *pane, look.panel);
                t3dd_controls::widgets::EmptyState::draw(
                    paint.canvas,
                    paint.text,
                    &look,
                    *pane,
                    (Icon::Square, words, None),
                );
            }
        }
    }
    paint
        .inputs
        .calibrator
        .split
        .draw(paint.canvas, &look, body);
    for (_, piece) in laid.gutters() {
        paint.note(*piece, Hit::CalibratorSplit);
    }
}

/// The place of the layout `kept` shows among the segments of the layouts.
fn layout_chosen(kept: &CalibratorKept) -> usize {
    PaneLayout::ALL
        .iter()
        .position(|layout| *layout == kept.layout())
        .unwrap_or(0)
}

/// Gives `event` to the run of the layouts at `rect`, as `kept` stands: a layout chosen by a
/// click, an arrow, Home or End is set by its command, which refuses, saying why, one that holds
/// fewer panes than the views in panes. Whether what it shows changed, and the command.
pub(crate) fn layouts_event(
    shown: &mut CalibratorShown,
    event: t3dd_controls::widgets::Event<'_>,
    (look, rect): (&Look, Rect),
    kept: &CalibratorKept,
) -> (bool, Option<Action>) {
    let Some(measured) = shown.measured else {
        return (false, None);
    };
    let chosen = layout_chosen(kept);
    let before = shown.layouts;
    let action = match shown
        .layouts
        .event(event, look, rect, (&measured.layouts, chosen))
    {
        Intent::Chosen(index) => PaneLayout::ALL
            .get(index)
            .map(|layout| Action::CalibratorLayout(*layout)),
        _ => None,
    };
    (shown.layouts != before || action.is_some(), action)
}

/// The bar of the layouts at `bar`: a run of segments, the layout shown chosen, noted as one
/// piece (a click, the keys).
fn layout_bar(paint: &mut Paint<'_>, bar: Rect, kept: &CalibratorKept) {
    let look = paint.inputs.look;
    paint.ground(bar);
    let measured = paint
        .inputs
        .calibrator
        .measured(paint.text, &look, paint.language);
    let run = Rect::new(
        bar.x + look.gap,
        bar.y + look.gap,
        Segmented::width(&look, &measured.layouts),
        Segmented::height(&look),
    );
    paint.note(run, Hit::CalibratorLayouts);
    // The views waiting for their window of their own, after the run: how many, and the button
    // that brings the first back to a pane.
    if let Some((first, _)) = paint.inputs.calibrator.waiting {
        let start = run.right() + look.gap * crate::numbers::TWICE;
        let row = Rect::new(
            start,
            run.centred_y(look.control),
            (bar.right() - look.gap - start).max(0),
            look.control,
        );
        let words = ActionWords {
            words: paint.inputs.calibrator.waiting_words.as_str(),
            action: paint.word(Label::BringBackToPane),
            ink: look.muted,
            wrap: false,
        };
        let (button, _) = ActionLine::button_at(paint.text, &look, row, words.action);
        // Greyed while the four panes are taken, its bubble saying why; its command refuses too.
        let full = kept.room_for(Some(Place::Pane)).is_err();
        let hit = if full {
            Hit::Refused(Label::PanesTakenHint)
        } else {
            Hit::Act(Action::CalibratorToPane(first))
        };
        let over = paint.ui.look(hit) != crate::ui::Look::Resting;
        ActionLine::lit(over, full).draw(paint.canvas, (paint.text, &look), row, &words);
        paint.note(button, hit);
    }
    paint.inputs.calibrator.layouts.draw(
        paint.canvas,
        (paint.text, &look),
        run,
        (&measured.layouts, layout_chosen(kept)),
    );
}

/// Paints the list of the test scenes in the free pane at `pane`: the sentence that says what to
/// do, then the table.
fn paint_list(paint: &mut Paint<'_>, pane: Rect) {
    let look = paint.inputs.look;
    t3dd_controls::widgets::Ground::flat(paint.canvas, pane, look.panel);
    let inner = pane.inset(look.gap);
    let (head, _) = inner.split_top(look.control);
    let words = paint.word(Label::CalibratorPick);
    paint.write(
        (head.x, head.y, head.h),
        Style::Row,
        look.muted,
        words,
        head.w,
    );
    let table = list_rect(paint, pane);
    paint.note(table, Hit::CalibratorList);
    let language = paint.language;
    let columns = list_columns(
        language,
        column_width(table, paint.inputs.calibrator.column_share),
    );
    paint.inputs.calibrator.list.draw(
        paint.canvas,
        paint.text,
        &look,
        table,
        (&columns, &SceneCells(language)),
    );
}

/// Paints the view numbered `id` in the pane at `pane`, `chosen` or not: its head (its title, in
/// the accent when it is chosen, the note that its image does not follow the settings yet for a
/// test image; at its end the buttons that open the settings it judges and, for a test image,
/// start its program again, then the one that closes it), then its image or its empty pane.
fn paint_view(paint: &mut Paint<'_>, pane: Rect, (id, chosen): (u32, bool)) {
    let look = paint.inputs.look;
    let (head, area) = pane.split_top(PanelHead::height(&look));
    // Under its buttons: a press on the pane chooses its view, if it is not chosen already.
    if !chosen {
        paint.note(pane, Hit::Act(Action::CalibratorChoose(id)));
    }
    t3dd_controls::widgets::Ground::flat(paint.canvas, head, look.panel);
    let Some(subject) = paint.inputs.calibrator.view(id).map(|view| view.subject) else {
        return;
    };
    let plays = subject.plays();
    // In the order of a head: launch again (a test image only), the settings, then the close.
    let tools: [Tool<'_>; PANE_TOOLS] = [Tool::new(Icon::Reset), Tool::new(Icon::Settings)];
    let hits = [
        Hit::Act(Action::CalibratorRestart(id)),
        Hit::Act(Action::CalibratorSettings(id)),
    ];
    // Launch again, the first, only for a program that runs.
    let from = usize::from(!plays);
    let (tools, hits) = (&tools[from..], &hits[from..]);
    let (lit, _) = paint.head_buttons(head, (tools, hits), Hit::Act(Action::CalibratorClose(id)));
    // The fact that the image does not follow the settings yet (A1.14), measured once.
    let note = if plays {
        paint
            .inputs
            .calibrator
            .measured(paint.text, &look, paint.language)
            .note
    } else {
        PanelNote::NONE
    };
    let glyph = if subject.timed() {
        Icon::Gauge
    } else {
        Icon::Picture
    };
    let Some(view) = paint.inputs.calibrator.view_mut(id) else {
        return;
    };
    let title = PanelTitle {
        words: view.title.as_str(),
        chosen,
        note,
    };
    PanelHead::draw(paint.canvas, (paint.text, &look), head, (title, tools), lit);
    view.image.draw(
        paint.canvas,
        (paint.text, &look),
        area,
        (glyph, view.words.as_str()),
    );
}

#[cfg(test)]
mod tests;

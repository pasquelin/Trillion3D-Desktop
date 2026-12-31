//! The pieces every panel of the window is drawn with, in the style of the editor: the card of
//! a panel and its line of title, a button with an icon, a search and a list to choose from as
//! they look at rest, the head of a section, a switch, a rule. Drawn at once into a canvas, in
//! points turned into pixels at the density; every piece the mouse can play is noted with what
//! it plays ([`Hit`]), so that what is clicked is what is drawn.

use t3dd_ecs::EntityHandle;

use crate::command::Action;
use crate::labels::{Label, Language};
use crate::session::PanelId;
use crate::theme;
use t3dd_controls::canvas::{Canvas, Pixel};
use t3dd_controls::icons::Icon;
use t3dd_controls::text::{Style, Text};
use t3dd_controls::widgets::{self, ToolHost};

/// A rectangle of the image, in pixels: the one of the controls.
pub(crate) use t3dd_controls::widgets::Rect;

/// A section that folds, in a panel: the panel and the section's place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fold {
    pub(crate) panel: PanelId,
    pub(crate) section: u8,
}

/// What a piece the mouse can play does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Hit {
    /// Calls a command.
    Act(Action),
    /// Folds or unfolds a section.
    Fold(Fold),
    /// The button of the head of a panel that folds all it folds (its sections, its categories,
    /// its branches) while one is open (`true`), else opens them all (`false`).
    FoldAll(PanelId, bool),
    /// The tree of the scene: its rows, their eyes, its bar.
    Tree,
    /// The trail of folders at the foot of the file browser.
    Crumbs,
    /// Drags the edge of a zone to resize it.
    Edge(Edge),
    /// The icon of a panel on its rail: a click opens or closes the panel, a drag moves it.
    Rail(PanelId),
    /// The head of a panel, under its buttons: a right click opens the menu of the panel.
    Head(PanelId),
    /// A line of a vector of the entity chosen, by its place in [`Inputs::vectors`]: its name that
    /// unfolds it, its values, its buttons, and the lines of its axes once unfolded.
    Vector(u8),
    /// The search of a panel, by its place in [`SEARCHES`].
    Search(u8),
    /// The field of a colour of the properties, by its place in [`Inputs::colours`].
    Colour(u8),
    /// The panel of things to place: its search, its categories, its lines.
    Shelves,
    /// A form of a panel, by its place in [`Inputs::forms`].
    Form(u8),
    /// The list of the kinds of a library, by the place it is shown at.
    LibraryKinds(LibraryPlace),
    /// The tiles of the templates of a library, by the place it is shown at.
    LibraryTiles(LibraryPlace),
    /// A list of a panel, by its place in [`Inputs::lists`].
    List(u8),
    /// The choice of the model of the panel of generation.
    Model,
    /// A field of a file of a panel, by its place in [`Inputs::assets`].
    Asset(u8),
    /// The name of the entity chosen, in the properties ([`Inputs::entity_name`]).
    EntityName,
    /// The bar of a collection, by its place in [`Inputs::bars`] (the file browser's, the tree
    /// of the scene's): its search, its order, its view, its sizes.
    Bar(u8),
    /// The bar of the log: its menus of filters, its search.
    LogBar,
    /// The button of an empty log that shows every line again: its filters and its search
    /// cleared.
    LogShowAll,
    /// The chooser of the project, in the header.
    Project,
    /// The tree of the folders of the file browser: the library, the collections and their
    /// « + », the favourites, the project and its folders.
    Folders,
    /// The list of the file browser shown as a list: a row per folder, under its columns.
    FileList,
    /// The tiles of the file browser shown as icons.
    FileTiles,
    /// A bar of tools over the view: its items and the lists they open.
    Tools(crate::view_tools::Bar),
    /// The band of the tabs of the documents.
    Tabs,
    /// The band of the tabs of the projects, in the header.
    ProjectTabs,
    /// The list of the test scenes in a free pane of the calibrator.
    CalibratorList,
    /// The run of the layouts of the calibrator: a click, the arrows, Home and End choose one.
    CalibratorLayouts,
    /// A gutter between the panes of the calibrator: a drag moves its boundary.
    CalibratorSplit,
    /// The head of the recent documents of the welcome, over their tiles: a click folds them.
    RecentFold,
    /// The button of the card of the recent document picked in the welcome: it opens it again.
    RecentOpen,
    /// A face of the status bar that opens its flyout, by its place ([`STATUS_JOBS`],
    /// [`STATUS_ACTIVITY`]).
    Status(u8),
    /// The accord an AI has for the session, said by the status bar: a click takes it back.
    Accord,
    /// A control the engine has not yet: it does nothing; its tooltip says so. Its number tells
    /// it from the others.
    Inert(u32),
    /// A whole line of property the editor cannot apply yet (`unbuilt`): greyed, played by
    /// nothing; its tooltip says so first, then what the setting does, when the line has words for
    /// it. Its number tells it from the others.
    Unbuilt(u32, Option<Label>),
    /// The name of a line of property cut in its column: it does nothing; its tooltip is its
    /// whole name.
    Name(Label),
    /// The scene open, named in the header: it does nothing; its tooltip says its file.
    Scene,
    /// The readout of the engine in the header: it does nothing; its tooltip says where the time
    /// of an image goes.
    Readout,
    /// A piece of the debugging of the engine: its pill over the view, a line of its panel.
    Debug(crate::debug::view::DebugHit),
    /// A control that cannot be played now, though the engine has it (nothing to clear): it does
    /// nothing; its tooltip says why. Its number tells it from the others refused for the same
    /// reason: the tooltip lies beside the one under the pointer ([`Ui::rect_of`]).
    Refused(u32, Label),
}

/// Fixed (structure): the faces of the status bar that open a flyout: the jobs, the activity.
pub(crate) const STATUS_FACES: usize = 2;

/// Fixed (structure): the tools of the head of a panel that fold: all, and all open.
const FOLD_TOOLS: usize = 2;

/// Fixed (structure): the vectors of the properties: the position, the rotation, the scale, the
/// velocity.
const VECTORS: usize = 4;

/// Fixed (structure): the places of the faces of the status bar that open a flyout: the generations under way, the
/// activity.
pub(crate) const STATUS_JOBS: u8 = 0;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const STATUS_ACTIVITY: u8 = 1;

/// The panels that have a search, in the order of their fields.
pub(crate) const SEARCHES: [PanelId; crate::session::SEARCH_COUNT] = [
    PanelId::Palette,
    PanelId::SceneTree,
    PanelId::Properties,
    PanelId::Files,
    PanelId::Library,
    PanelId::Log,
    PanelId::Debug,
];

/// The place of the search of `panel`, if it has one.
pub(crate) fn search_of(panel: PanelId) -> Option<u8> {
    SEARCHES
        .iter()
        .position(|known| *known == panel)
        .and_then(|place| u8::try_from(place).ok())
}

/// An edge between zones that a drag moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    /// The right edge of the left column.
    Left,
    /// The left edge of the right column.
    Right,
    /// The top edge of the low zone.
    Low,
    /// The edge between the two halves of the right column.
    Split,
    /// The edge between the two halves of the low band, when it runs the whole width.
    LowSplit,
    /// The edge between the two halves of the left column.
    LeftSplit,
    /// The edge between the two halves of the start of the low band, and of its end.
    LowStartSplit,
    LowEndSplit,
}

t3dd_base::define_choice_table!(pub(crate) Edge {
    Left,
    Right,
    Low,
    Split,
    LowSplit,
    LeftSplit,
    LowStartSplit,
    LowEndSplit
} read);

impl Hit {
    /// Whether the piece cannot be played now: the engine has not what it plays yet, or refuses it.
    pub(crate) fn waits(self) -> bool {
        matches!(self, Self::Inert(_) | Self::Refused(..))
    }
}

/// The number of a piece that plays nothing, drawn at `rect`: two of them are told apart by where
/// they lie.
fn number_at(rect: Rect) -> u32 {
    u32::try_from((rect.x << 16) ^ rect.y).unwrap_or_default()
}

/// How a button looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    /// At rest.
    Resting,
    /// Under the mouse.
    Hovered,
    /// Held down under the mouse.
    Pressed,
}

impl Look {
    /// The state its button is drawn in: lit under the mouse, held down or not.
    pub(crate) fn button(self) -> widgets::ButtonState {
        widgets::ButtonState::hovering(self != Self::Resting)
    }
}

/// The pieces drawn that the mouse can play, the one under it, and the one held.
#[derive(Debug)]
pub(crate) struct Ui {
    /// The pieces of the layer, and those drawn over the view (its bars, an open menu): the
    /// latter are over the former.
    under: Vec<(Rect, Hit)>,
    over: Vec<(Rect, Hit)>,
    pub(crate) hovered: Option<Hit>,
    pub(crate) pressed: Option<Hit>,
}

/// Fixed (structure): the pieces a layer holds at most: room reserved once.
const HITS: usize = 512;

impl Ui {
    pub(crate) fn new() -> Self {
        Self {
            under: Vec::with_capacity(HITS),
            over: Vec::with_capacity(HITS),
            hovered: None,
            pressed: None,
        }
    }

    /// The button of the mouse goes down at `at`: the piece under it is held, if one.
    pub(crate) fn press(&mut self, at: (f64, f64)) -> Option<Hit> {
        self.pressed = self.at(at);
        self.pressed
    }

    /// The button of the mouse comes up: the piece held, if it is still the one under the
    /// pointer, is played.
    pub(crate) fn release(&mut self) -> Option<Hit> {
        let pressed = self.pressed.take();
        pressed.filter(|_| pressed == self.hovered)
    }

    /// Where the pieces drawn lie in `area`, each cut to it. Cost: one pass over the pieces.
    pub(crate) fn pieces_in(&self, area: Rect) -> impl Iterator<Item = Rect> {
        self.under
            .iter()
            .chain(&self.over)
            .filter_map(move |(rect, _)| rect.cut_to(area))
    }

    /// Notes `rect` as the piece `hit` of the layer.
    pub(crate) fn note(&mut self, rect: Rect, hit: Hit) {
        self.under.push((rect, hit));
    }

    /// Notes `rect` as a control that cannot be played now, `why` its reason.
    pub(crate) fn note_refused(&mut self, rect: Rect, why: Label) {
        self.note(rect, Hit::Refused(number_at(rect), why));
    }

    /// Whether a control refused for `why` is drawn.
    #[cfg(test)]
    pub(crate) fn refuses(&self, why: Label) -> bool {
        let refused = |hit: &Hit| matches!(hit, Hit::Refused(_, said) if *said == why);
        let mut drawn = self.over.iter().chain(&self.under);
        drawn.any(|(_, hit)| refused(hit))
    }

    /// The layer is painted again: its pieces are noted again.
    pub(crate) fn begin_under(&mut self) {
        self.under.clear();
    }

    /// A part of the layer is painted again alone: the pieces that lie within `area` are noted
    /// again, the others kept. Cost: one pass over the pieces of the layer. No allocation.
    pub(crate) fn begin_under_within(&mut self, area: Rect) {
        self.under.retain(|(rect, _)| !rect.within(&area));
    }

    /// How many pieces of the layer are noted: where the pieces a part notes next begin.
    pub(crate) fn pieces_noted(&self) -> usize {
        self.under.len()
    }

    /// The pieces of the layer noted since `from`, each cut to the first of `rooms` it overlaps;
    /// one that overlaps none let go: every piece a part notes lies within its rooms, so that
    /// [`Self::begin_under_within`] forgets all of them when it is painted again alone.
    /// Cost: one pass over those pieces. No allocation.
    pub(crate) fn keep_within(&mut self, from: usize, rooms: &[Option<Rect>]) {
        let mut kept = from;
        for at in from..self.under.len() {
            let (rect, hit) = self.under[at];
            let cut = rooms.iter().flatten().find_map(|room| rect.cut_to(*room));
            if let Some(cut) = cut {
                self.under[kept] = (cut, hit);
                kept += 1;
            }
        }
        self.under.truncate(kept);
    }

    /// The pieces over the view are drawn again.
    pub(crate) fn begin_over(&mut self) {
        self.over.clear();
    }

    /// Notes `rect`, drawn over the view, as playing `hit`.
    pub(crate) fn note_over(&mut self, rect: Rect, hit: Hit) {
        self.over.push((rect, hit));
    }

    /// The piece under the point `at`, if any: those over the view first, the last drawn first.
    pub(crate) fn at(&self, at: (f64, f64)) -> Option<Hit> {
        self.over
            .iter()
            .rev()
            .chain(self.under.iter().rev())
            .find(|(rect, _)| rect.contains_exact(at))
            .map(|(_, hit)| *hit)
    }

    /// The head of the panel the piece at `rect` lies in: the nearest head over it across which it
    /// starts; none outside the panels.
    fn panel_of(&self, rect: &Rect) -> Option<Rect> {
        self.under
            .iter()
            .filter(|(head, hit)| {
                matches!(hit, Hit::Head(_))
                    && head.y <= rect.y
                    && head.x <= rect.x
                    && rect.x < head.right()
            })
            .map(|(head, _)| *head)
            .max_by_key(|head| head.y)
    }

    /// The field typed in that Tab reaches from `from` (Shift and Tab, `backward`, the one before
    /// it) among those `takes` keeps (the fields that can be played): within the panel of `from`,
    /// in the order of reading (from the top, then from the start of a line), by the walk every
    /// window shares ([`widgets::tab_target`]): round at its ends, `from` kept when the panel
    /// shows no other. None when `from` is not drawn. No allocation.
    pub(crate) fn field_after(
        &self,
        from: Hit,
        backward: bool,
        takes: impl Fn(Hit) -> bool,
    ) -> Option<Hit> {
        let place = |rect: &Rect| (rect.y, rect.x);
        let start = self.rect_of(from)?;
        let panel = self.panel_of(&start);
        // Each field known by its rank among the pieces drawn.
        let mut fields = self
            .under
            .iter()
            .enumerate()
            .filter(|(_, (rect, hit))| {
                (*hit == from || typed(*hit) && takes(*hit)) && self.panel_of(rect) == panel
            })
            .map(|(rank, (rect, _))| (place(rect), rank));
        let rank = widgets::tab_target(&mut fields, Some(place(&start)), backward)?;
        self.under.get(rank).map(|(_, hit)| *hit)
    }

    /// Where the piece `hit` is drawn, if it is.
    pub(crate) fn rect_of(&self, hit: Hit) -> Option<Rect> {
        self.over
            .iter()
            .chain(self.under.iter())
            .find(|(_, drawn)| *drawn == hit)
            .map(|(rect, _)| *rect)
    }

    /// Where the first control the engine has not yet is drawn, if one is, where nothing lies
    /// over its middle.
    #[cfg(any(test, feature = "self-test"))]
    pub(crate) fn first_inert(&self) -> Option<Rect> {
        self.under
            .iter()
            .filter(|(_, hit)| matches!(hit, Hit::Inert(_) | Hit::Unbuilt(..)))
            .map(|(rect, _)| *rect)
            .find(|rect| {
                matches!(
                    self.at(rect.centre()),
                    Some(Hit::Inert(_) | Hit::Unbuilt(..))
                )
            })
    }

    /// How the piece `hit` looks now.
    pub(crate) fn look(&self, hit: Hit) -> Look {
        match (self.hovered == Some(hit), self.pressed == Some(hit)) {
            (true, true) => Look::Pressed,
            (true, false) => Look::Hovered,
            (false, _) => Look::Resting,
        }
    }
}

/// The places a library of templates is shown at: the panel of the band, and the centre with no
/// document open. Each keeps what it looks at, so that neither moves the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LibraryPlace {
    Band,
    Start,
}

/// What a library shown looks at: its list of kinds, the kind chosen (by its place in the kinds of
/// a new document), its tiles of templates, and the template chosen by its rank among those of its
/// kind: a search that shows other tiles never makes another chosen. The tiles mark the tile of
/// that template when it is shown ([`crate::panels::library_tile`]).
///
/// The welcome's alone holds its recent documents, a family at the head of its column: whether
/// they are in front (their tiles shown under their head, in the place of the templates of a
/// kind), whether their section is folded, and the one picked, by its place in
/// [`crate::sample_data::DOCUMENTS`]: never with a template chosen.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct LibraryView {
    pub(crate) kinds: widgets::NavList,
    pub(crate) kind: usize,
    pub(crate) tiles: widgets::Tiles,
    pub(crate) template: Option<usize>,
    pub(crate) recent: bool,
    pub(crate) recent_folded: bool,
    pub(crate) picked: Option<usize>,
    /// How far its tiles are scrolled down, in pixels, as kept (`editor.scroll.move`), within
    /// their end once drawn.
    pub(crate) offset: i64,
}

impl LibraryView {
    /// The view of the centre with no document open: the scenes, the template a new scene starts
    /// from already chosen, as what a project with nothing open most often wants.
    pub(crate) fn scenes() -> Self {
        let mut view = Self::default();
        let first = crate::sample_data::NEW_KINDS[view.kind].first;
        view.template = Some(first);
        view.tiles.chosen = Some(first);
        view
    }
}

/// The controls of the window that take the keys (`widgets`): the lines of the transform of the
/// entity chosen and the searches of the panels, and their look.
pub(crate) struct Inputs {
    pub(crate) look: widgets::Look,
    pub(crate) searches: [widgets::TextField; crate::session::SEARCH_COUNT],
    /// The name of the entity chosen, in the properties: typed, it names the entity again.
    pub(crate) entity_name: widgets::TextField,
    /// The colour of the entity chosen; the colour of the background of the scene, which the
    /// engine does not set yet.
    pub(crate) colours: [widgets::ColorField; crate::panels::COLOUR_LABELS.len()],
    /// The shadow of the icon of a rail carried, kept while it keeps its size.
    pub(crate) carried_shadow: widgets::Shadow,
    /// The words of the time of a step of the debugging, written again at each painting.
    pub(crate) debug_time: String,
    /// The vectors of the entity chosen, by their places (`crate::panels::VECTOR_POSITION`…): its
    /// position, its rotation, its scale, its velocity. The engine does not change the velocity
    /// yet.
    pub(crate) vectors: [widgets::VectorField; VECTORS],
    /// Whether the engine moves, turns and scales the entity chosen (it has a shape).
    pub(crate) pose_live: bool,
    /// The axes of the position held, by entity: a way of editing, kept for the session, taken
    /// back by no undo.
    pub(crate) held_axes: Vec<(EntityHandle, [bool; crate::numbers::AXES])>,
    /// The panel of things to place.
    pub(crate) shelves: widgets::Shelves,
    /// The tree of the scene, and the row of the session (`tree_first`, which a command moves)
    /// it last went to.
    pub(crate) tree: widgets::ScrolledTree,
    pub(crate) tree_first: usize,
    /// The entity of the tree whose name is being typed over, if one, and its name typed over.
    pub(crate) renaming: Option<EntityHandle>,
    pub(crate) rename: widgets::NameEdit,
    /// The menu of a right click on a row of the tree, and the entity of its row.
    pub(crate) scene_menu: widgets::Menu,
    pub(crate) scene_menu_for: Option<EntityHandle>,
    /// The menu of a right click on a panel's icon or head, and the panel.
    pub(crate) panel_menu: widgets::Menu,
    pub(crate) panel_menu_for: Option<PanelId>,
    /// The trail of folders at the foot of the file browser.
    pub(crate) crumbs: widgets::Crumbs,
    /// The fields of a file of the panels (the sky of the scene, the files of the game setup), by
    /// their places, and the file of example each chose, if one.
    pub(crate) assets: [widgets::AssetField; crate::sample_data::ASSET_FIELDS],
    pub(crate) asset_chosen: [Option<usize>; crate::sample_data::ASSET_FIELDS],
    /// The lists of the panels, by their places, and the choice of those the engine does not
    /// keep.
    pub(crate) lists: [widgets::Select; crate::panels::LISTS],
    pub(crate) list_chosen: [usize; crate::panels::LISTS],
    /// The choice of the model of the panel of generation, and the model chosen.
    pub(crate) model: widgets::ModelChoice,
    pub(crate) model_chosen: usize,
    /// The forms of the panels, by their places (`crate::panels::FORM_GENERATION`…).
    pub(crate) forms: [widgets::Form; FORMS],
    /// How far each form was scrolled up within its block when last drawn, in pixels.
    pub(crate) form_offsets: [i64; FORMS],
    /// The library of the band (that of the centre is the documents').
    pub(crate) library: LibraryView,
    /// The bars of the collections, by their places (`crate::panels::BAR_FILES`…): their
    /// searches, orders, views, sizes.
    pub(crate) bars: [widgets::BrowserBar; crate::panels::BARS],
    /// Whether the file browser shows icons, the side of its tiles (none: the style's), and
    /// its tiles.
    pub(crate) files_grid: bool,
    pub(crate) files_tile: Option<i64>,
    pub(crate) files_tiles: widgets::Tiles,
    /// How far the tiles of the file browser are scrolled down, in pixels, as kept, within their
    /// end once drawn.
    pub(crate) files_tiles_offset: i64,
    /// The most lines each place that scrolls scrolls down to, as its content was last laid
    /// (no end while none is known): given to the session after each drawing
    /// ([`crate::session::Editor::scroll_ends`]).
    pub(crate) scroll_ends: [f32; crate::session::SCROLL_PLACES],
    /// The bar of the log: its menus of filters, its search.
    pub(crate) log_bar: widgets::LogBar,
    /// The menu of the chooser of the project.
    pub(crate) project_menu: widgets::MenuButton,
    /// The tree of the folders of the file browser, its list shown as a list, and the
    /// collections made (their names), which the engine does not keep yet.
    pub(crate) folders: widgets::ScrolledTree,
    pub(crate) files_list: widgets::ScrolledTree,
    pub(crate) collections: Vec<String>,
    /// The documents of the centre: their tabs, the one shown, the welcome.
    pub(crate) documents: crate::documents::Documents,
    /// The tabs of the projects open.
    pub(crate) project_tabs: crate::project_strip::ProjectStrip,
    /// What the window shows of the calibrator of the test scenes: its split, its list, its views.
    pub(crate) calibrator: crate::calibrator::CalibratorShown,
    /// The flyouts of the faces of the status bar, by their places.
    pub(crate) status: [widgets::StatusFlyout; STATUS_FACES],
}

/// The count of the forms of the panels: the generation's, a group of the character each, the
/// resolution and the diagnostics of the quality of the rendering, the world and the five effects
/// of the image of the scene, the five parts of its sky and its HLOD.
pub(crate) const FORMS: usize = crate::panels::FORM_COUNT;

/// Fixed (structure): the room of the words of a search, in bytes.
const SEARCH_BYTES: usize = 64;

/// Whether `hit` is a field one types in, which Tab reaches: a search of a panel, the name of the
/// entity chosen, a line of a vector, the value of a colour.
pub(crate) fn typed(hit: Hit) -> bool {
    matches!(
        hit,
        Hit::Search(_) | Hit::EntityName | Hit::Vector(_) | Hit::Colour(_)
    )
}

impl Inputs {
    /// Whether the engine changes the vector of place `place`, so played: the position, the
    /// rotation and the scale of an entity it moves; the velocity shows what it does not change
    /// yet.
    pub(crate) fn vector_live(&self, place: u8) -> bool {
        crate::panels::pose_way_of(place).is_some() && self.pose_live
    }

    /// Whether the field `hit` can be typed in now: not greyed; of the vectors, those the
    /// engine changes ([`Self::vector_live`]).
    pub(crate) fn can_type(&self, hit: Hit) -> bool {
        match hit {
            Hit::Search(place) => self
                .searches
                .get(usize::from(place))
                .is_some_and(|field| !field.disabled),
            Hit::EntityName => !self.entity_name.disabled,
            Hit::Vector(place) => self.vector_live(place),
            Hit::Colour(place) => self
                .colours
                .get(usize::from(place))
                .is_some_and(widgets::ColorField::can_type),
            _ => false,
        }
    }

    /// Whether the field `hit` is being typed in.
    pub(crate) fn typing(&self, hit: Hit) -> bool {
        match hit {
            Hit::Search(place) => self
                .searches
                .get(usize::from(place))
                .is_some_and(widgets::TextField::is_editing),
            Hit::EntityName => self.entity_name.is_editing(),
            Hit::Vector(place) => self
                .vectors
                .get(usize::from(place))
                .is_some_and(|field| field.editing().is_some()),
            Hit::Colour(place) => self
                .colours
                .get(usize::from(place))
                .is_some_and(widgets::ColorField::is_typing),
            _ => false,
        }
    }

    /// Begins the typing of the field `hit`, all its text selected, reached by Tab (by Shift and
    /// Tab, `backward`: a vector from its last axis); the values of a vector of `spec`.
    pub(crate) fn start_typing(&mut self, hit: Hit, backward: bool) {
        match hit {
            Hit::Search(place) => {
                if let Some(field) = self.searches.get_mut(usize::from(place)) {
                    field.start_selected();
                }
            }
            Hit::EntityName => self.entity_name.start_selected(),
            Hit::Vector(place) => {
                if let Some(field) = self.vectors.get_mut(usize::from(place)) {
                    let spec = crate::panels::vector_spec(place);
                    field.start_typing(backward, &spec, &self.look);
                }
            }
            Hit::Colour(place) => {
                if let Some(field) = self.colours.get_mut(usize::from(place)) {
                    field.start_typing();
                }
            }
            _ => {}
        }
    }

    /// The library shown at `place`.
    pub(crate) fn library_at(&self, place: LibraryPlace) -> &LibraryView {
        match place {
            LibraryPlace::Band => &self.library,
            LibraryPlace::Start => &self.documents.start,
        }
    }

    /// The library shown at `place`, to change.
    pub(crate) fn library_at_mut(&mut self, place: LibraryPlace) -> &mut LibraryView {
        match place {
            LibraryPlace::Band => &mut self.library,
            LibraryPlace::Start => &mut self.documents.start,
        }
    }

    pub(crate) fn new() -> Self {
        // Made again by the window, with what it read of the system, before anything is drawn.
        let look = widgets::Look::chart(
            &t3dd_controls::settings::LookValues::default(),
            &widgets::SystemLook::default(),
            1.0,
        );
        Self {
            look,
            carried_shadow: widgets::Shadow::default(),
            debug_time: String::new(),
            searches: std::array::from_fn(|_| {
                widgets::TextField::new(widgets::FieldKind::Search, "", SEARCH_BYTES)
            }),
            entity_name: widgets::TextField::new(
                widgets::FieldKind::Text,
                "",
                crate::swarm::NAME_BYTES,
            ),
            colours: std::array::from_fn(|place| {
                let mut field = widgets::ColorField::new(Pixel::default(), None);
                field.disabled = place == usize::from(crate::panels::VIEWPORT_COLOUR);
                field
            }),
            vectors: std::array::from_fn(crate::panels::vector_field),
            pose_live: false,
            held_axes: Vec::new(),
            shelves: widgets::Shelves::new(crate::panels::PALETTE_CATEGORIES, SEARCH_BYTES),
            // A double click on an entity renames it.
            tree: widgets::ScrolledTree::default().renaming_on_double_click(),
            tree_first: 0,
            renaming: None,
            rename: widgets::NameEdit::new(crate::swarm::NAME_BYTES),
            scene_menu: widgets::Menu::default(),
            scene_menu_for: None,
            panel_menu: widgets::Menu::default(),
            panel_menu_for: None,
            crumbs: widgets::Crumbs::default(),
            bars: std::array::from_fn(|_| widgets::BrowserBar::new(SEARCH_BYTES)),
            files_grid: false,
            files_tile: None,
            files_tiles: widgets::Tiles::default(),
            files_tiles_offset: 0,
            scroll_ends: [f32::INFINITY; crate::session::SCROLL_PLACES],
            log_bar: widgets::LogBar::new(SEARCH_BYTES),
            project_menu: widgets::MenuButton::default(),
            folders: widgets::ScrolledTree::default(),
            files_list: widgets::ScrolledTree::default(),
            collections: Vec::new(),
            documents: crate::documents::Documents::new(),
            project_tabs: crate::project_strip::ProjectStrip::default(),
            calibrator: crate::calibrator::CalibratorShown::new(),
            status: [widgets::StatusFlyout::default(); STATUS_FACES],
            assets: std::array::from_fn(|_| widgets::AssetField::new()),
            asset_chosen: [None; crate::sample_data::ASSET_FIELDS],
            lists: std::array::from_fn(|_| widgets::Select::default()),
            list_chosen: [0; crate::panels::LISTS],
            model: widgets::ModelChoice::new(SEARCH_BYTES),
            model_chosen: 0,
            forms: std::array::from_fn(|place| {
                let place = u8::try_from(place).unwrap_or(u8::MAX);
                let (fields, count) = crate::panels::form_fields(place, Language::English);
                widgets::Form::new(&fields[..count], &[], &look)
            }),
            form_offsets: [0; FORMS],
            library: LibraryView::default(),
        }
    }
}

/// What draws: the canvas, the text, the density, the language, the pieces noted, the controls.
pub(crate) struct Paint<'a> {
    pub(crate) canvas: &'a mut Canvas,
    pub(crate) text: &'a Text,
    pub(crate) scale: f64,
    pub(crate) language: Language,
    pub(crate) ui: &'a mut Ui,
    pub(crate) inputs: &'a mut Inputs,
}

/// The state of a button with an icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Tool {
    /// Its tool is armed, or its panel open: a raised ground.
    pub(crate) active: bool,
    /// Filled with the accent.
    pub(crate) accented: bool,
    /// Not in the engine yet: dim, and the mouse does nothing on it.
    pub(crate) inert: bool,
    /// The color of its glyph, if not the one of its state (Play in the green of success).
    pub(crate) tone: Option<Pixel>,
}

impl Paint<'_> {
    /// Draws with `draw` a part of the layer lying in `rooms`: what it draws cut to the rectangle
    /// that holds them, the pieces it notes to the rooms ([`Ui::keep_within`]). In a window too small
    /// for it, a part never draws over its neighbour: painted again alone, each gives the pixels the
    /// layer painted whole gives. A part of no room draws nothing.
    pub(crate) fn within_rooms<R>(
        &mut self,
        rooms: &[Option<Rect>],
        draw: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let from = self.ui.pieces_noted();
        let held = rooms.iter().flatten().copied();
        let held = held.reduce(|one, other| one.bounding(&other));
        let held = held.unwrap_or(Rect::new(0, 0, 0, 0));
        let before = self.canvas.clip_to((held.x, held.y, held.w, held.h));
        let drawn = draw(self);
        self.canvas.restore(before);
        self.ui.keep_within(from, rooms);
        drawn
    }

    /// The pixels of `points` points.
    pub(crate) fn p(&self, points: f64) -> i64 {
        theme::px(points, self.scale)
    }

    /// The words of `label`.
    pub(crate) fn word(&self, label: Label) -> &'static str {
        label.text(self.language)
    }

    /// Notes `rect`, in the layer, as playing `hit`.
    pub(crate) fn note(&mut self, rect: Rect, hit: Hit) {
        self.ui.note(rect, hit);
    }

    /// Notes `rect` as a control the engine has not yet.
    pub(crate) fn note_inert(&mut self, rect: Rect) {
        self.note(rect, Hit::Inert(number_at(rect)));
    }

    /// Notes the whole line at `rect` as one the editor cannot apply yet (`unbuilt`), `help` what
    /// the setting does: greyed by its caller, it still takes the pointer for its tooltip.
    pub(crate) fn note_unbuilt(&mut self, rect: Rect, help: Option<Label>) {
        self.note(rect, Hit::Unbuilt(number_at(rect), help));
    }

    /// The ground of the frame at `rect` (a bar, a rail): the component of a ground.
    pub(crate) fn ground(&mut self, rect: Rect) {
        let look = self.inputs.look;
        widgets::Ground::window(self.canvas, &look, rect);
    }

    /// The card of a panel or of the documents at `rect`: the component of a card.
    pub(crate) fn card(&mut self, rect: Rect) {
        let look = self.inputs.look;
        widgets::Ground::card(self.canvas, &look, rect);
    }

    /// The width of an edge or a rule, in pixels.
    pub(crate) fn edge(&self) -> i64 {
        self.inputs.look.edge
    }

    /// A rule across from `x`, `y`, `width` long: the component of a rule.
    pub(crate) fn rule(&mut self, x: i64, y: i64, width: i64) {
        let look = self.inputs.look;
        widgets::Rule::across(self.canvas, &look, (x, y), width);
    }

    /// `icon` of `size` points, its top left at `at`: the component of a glyph.
    pub(crate) fn icon(&mut self, icon: Icon, at: (i64, i64), size: f64, color: Pixel) {
        let side = self.p(size);
        widgets::Glyph::put(self.canvas, self.text, icon, (at, side), color);
    }

    /// Writes `words` in `style` from `x`, in the middle of the band `y`, `height` high, within
    /// `room` pixels (an ellipsis past it); where it ends: the component of a line of words.
    pub(crate) fn write(
        &mut self,
        band: (i64, i64, i64),
        style: Style,
        color: Pixel,
        words: &str,
        room: i64,
    ) -> i64 {
        widgets::Words::write(self.canvas, self.text, band, (style, color), words, room)
    }

    /// Writes `words` ending at `right`, in the middle of the band `y`, `height` high; where it
    /// starts: the component of a line of words.
    pub(crate) fn write_right(
        &mut self,
        band: (i64, i64, i64),
        style: Style,
        color: Pixel,
        words: &str,
    ) -> i64 {
        widgets::Words::write_right(self.canvas, self.text, band, (style, color), words)
    }

    /// `tagged`, a glyph with its words, ending at `right` in the band `y`, `height` high; where
    /// its glyph starts: the component of a glyph with its words.
    pub(crate) fn tagged_right(
        &mut self,
        tagged: &widgets::Tagged<'_>,
        band: (i64, i64, i64),
    ) -> i64 {
        tagged.write_right(self.canvas, self.text, band)
    }

    /// `tagged`, a glyph with its words, from `x` in the band `y`, `height` high, within `room`
    /// pixels; where its words end: the component of a glyph with its words.
    pub(crate) fn tagged(
        &mut self,
        tagged: &widgets::Tagged<'_>,
        band: (i64, i64, i64),
        room: i64,
    ) -> i64 {
        tagged.write(self.canvas, self.text, band, room)
    }

    /// The width of `words` in `style`, in pixels.
    pub(crate) fn width(&self, style: Style, words: &str) -> i64 {
        self.text.width(style, words)
    }

    /// How the button of `hit` looks, noted at `rect`: at rest when inert (its tooltip says
    /// why), else as the mouse leaves it.
    fn button_look(&mut self, rect: Rect, hit: Hit, inert: bool) -> Look {
        if inert {
            self.note_inert(rect);
            Look::Resting
        } else {
            self.note(rect, hit);
            self.ui.look(hit)
        }
    }

    /// The state the button that plays `hit` is drawn in: greyed when it waits for the engine or is
    /// refused ([`Hit::waits`]), else lit under the mouse. The one rule of every button of words.
    pub(crate) fn button_state(&self, hit: Hit) -> widgets::ButtonState {
        if hit.waits() {
            widgets::ButtonState::GREYED
        } else {
            self.ui.look(hit).button()
        }
    }

    /// Notes the button at `rect` as playing `hit`, or as waiting for the engine: its bubble says
    /// why.
    pub(crate) fn note_button(&mut self, rect: Rect, hit: Hit) {
        if matches!(hit, Hit::Inert(_)) {
            self.note_inert(rect);
        } else {
            self.note(rect, hit);
        }
    }

    /// The button of `words`, of `kind`, at `rect`, playing `hit`: the component of a button of
    /// words, noted and drawn, greyed when it waits.
    pub(crate) fn button(
        &mut self,
        rect: Rect,
        hit: Hit,
        (words, kind): (&str, widgets::ButtonKind),
    ) {
        self.note_button(rect, hit);
        let state = self.button_state(hit);
        widgets::Button::draw(
            self.canvas,
            self.text,
            &self.inputs.look,
            rect,
            (words, kind),
            &state,
        );
    }

    /// What an empty panel shows in `area` (§3.1 rule 6): its icon of 32 points in `muted` at 40 %,
    /// its phrase under it, then the button of `action`, what gets out of it, if there is one.
    pub(crate) fn empty(
        &mut self,
        area: Rect,
        (icon, phrase): (Icon, Label),
        action: Option<(Label, Hit)>,
    ) {
        let words = self.word(phrase);
        let Some((label, hit)) = action else {
            widgets::EmptyState::draw(
                self.canvas,
                self.text,
                &self.inputs.look,
                area,
                (icon, words, None),
            );
            return;
        };
        let label = self.word(label);
        let state = self.button_state(hit);
        let button = widgets::EmptyState::draw_with(
            self.canvas,
            (self.text, &self.inputs.look),
            area,
            (icon, words),
            (label, &state),
        );
        self.note_button(button, hit);
    }

    /// A square button with an icon (§4.1) in the middle of `rect`, at `host`, playing `hit`
    /// unless inert: the component of a button with a glyph, lit under the mouse, in the accent
    /// when accented or held.
    pub(crate) fn tool(&mut self, rect: Rect, hit: Hit, icon: Icon, host: ToolHost, state: Tool) {
        let look = self.button_look(rect, hit, state.inert);
        let (side, _) = widgets::ToolButton::sizes(&self.inputs.look, host);
        let square = rect.centred(side, side);
        let at = (square.x, square.y);
        let button = widgets::ButtonState::hovering(look == Look::Hovered);
        widgets::ToolButton::draw_kept(
            self.canvas,
            (self.text, &self.inputs.look),
            (host, icon),
            at,
            &button,
            (
                state.active,
                state.accented || look == Look::Pressed,
                state.tone,
            ),
        );
    }

    /// The card of a panel at `rect` and its head (§3.1), the component of a head: its title, its
    /// tools (a button of its own, `extra`, dim while the engine has not what it plays or refuses
    /// it, its bubble saying why; the one that folds everything, when
    /// the panel folds something, as `fold` says: two chevrons toward the middle while something
    /// is open, apart when all is folded, greyed with its reason when nothing folds), the rule
    /// and the button that closes it, each button noted as the piece it plays. The body under the
    /// head, and the room of a bar of the panel in the line of its title, from after the title to
    /// before the tools.
    pub(crate) fn panel(
        &mut self,
        rect: Rect,
        (panel, title): (PanelId, Label),
        fold: Option<widgets::FoldShown>,
        extra: Option<(Icon, Hit)>,
    ) -> (Rect, Rect) {
        self.card(rect);
        let look = self.inputs.look;
        let (head, body) = rect.split_top(widgets::PanelHead::height(&look));
        // In the order of the editor of the style: a new folder, then fold all.
        let own = extra.map(|(icon, hit)| {
            let tool = widgets::Tool {
                disabled: hit.waits(),
                ..widgets::Tool::new(icon)
            };
            (tool, hit)
        });
        let refusal = crate::panels::FoldRows::of(panel).refusal();
        let folding = fold.map(|shown| match (shown, refusal) {
            (widgets::FoldShown::Open, _) => (
                widgets::Tool::new(Icon::Collapse),
                Hit::FoldAll(panel, true),
            ),
            (widgets::FoldShown::Bare, Some(why)) => (
                widgets::Tool {
                    disabled: true,
                    ..widgets::Tool::new(Icon::Collapse)
                },
                Hit::Refused(t3dd_base::saturated_u32(panel.rank()), why),
            ),
            // All folded, or nothing that folds in a panel whose button is never greyed.
            (widgets::FoldShown::Folded | widgets::FoldShown::Bare, _) => {
                (widgets::Tool::new(Icon::Expand), Hit::FoldAll(panel, false))
            }
        });
        let mut tools = [widgets::Tool::new(Icon::Collapse); FOLD_TOOLS];
        let mut hits = [Hit::Inert(0); FOLD_TOOLS];
        let mut count = 0;
        for (tool, hit) in [own, folding].into_iter().flatten() {
            tools[count] = tool;
            hits[count] = hit;
            count += 1;
        }
        let (title_end, tools_x) =
            self.head(head, (panel, title), (&tools[..count], &hits[..count]));
        let inset = self.p(theme::chart().inset);
        let room = (tools_x - title_end - crate::numbers::TWICE * inset).max(0);
        (body, Rect::new(title_end + inset, head.y, room, head.h))
    }

    /// The head of the panel `panel` at `head`, the component of a head: its title, its tools,
    /// each playing the piece of the same place in their hits (dim and noted as waiting for the
    /// engine when it cannot be played, unless its hit says why it is refused), the rule and the
    /// button that closes the panel. Where
    /// its title ends and where its tools start: the room between is for a bar of the panel.
    pub(crate) fn head(
        &mut self,
        head: Rect,
        (panel, title): (PanelId, Label),
        (tools, hits): (&[widgets::Tool<'_>], &[Hit]),
    ) -> (i64, i64) {
        let look = self.inputs.look;
        // Under its buttons, noted before them: a right click there opens the menu of the panel.
        self.note(head, Hit::Head(panel));
        let (lit, tools_x) =
            self.head_buttons(head, (tools, hits), Hit::Act(Action::Panel(panel, false)));
        let words = self.word(title);
        let title = widgets::PanelTitle::plain(words);
        widgets::PanelHead::draw(self.canvas, (self.text, &look), head, (title, tools), lit);
        let start = head.x + look.panel_head_inset.0;
        let title_end = (start + self.width(Style::Title, words)).min(tools_x);
        (title_end, tools_x)
    }

    /// Notes the buttons of the head at `head` of a panel or a pane: its tools, each playing the
    /// piece of the same place in their hits (noted as waiting for the engine when it cannot be
    /// played, unless its hit says why it is refused), and the button that closes, playing
    /// `close`. The button under the pointer, as [`widgets::PanelHead::draw`] takes it, and where
    /// its tools start; the caller draws the head.
    pub(crate) fn head_buttons(
        &mut self,
        head: Rect,
        (tools, hits): (&[widgets::Tool<'_>], &[Hit]),
        close: Hit,
    ) -> (Option<usize>, i64) {
        let look = self.inputs.look;
        let (places, shut) = widgets::PanelHead::buttons(&look, head, tools.len());
        let mut lit = None;
        let mut first = None;
        for (index, (place, (tool, hit))) in places.zip(tools.iter().zip(hits)).enumerate() {
            first = first.or(Some(place.x));
            if tool.disabled {
                // Greyed for now: why, if its hit says it; else the engine has it not yet.
                match hit {
                    Hit::Refused(..) => self.note(place, *hit),
                    _ => self.note_inert(place),
                }
            } else {
                self.note(place, *hit);
                lit = lit.or((self.ui.hovered == Some(*hit)).then_some(index));
            }
        }
        self.note(shut, close);
        lit = lit.or((self.ui.hovered == Some(close)).then_some(tools.len()));
        (lit, first.unwrap_or(shut.x))
    }

    /// The search of the panel of place `index` at `rect` (§4.2, a field that takes the keys):
    /// its words, or its placeholder in `muted`.
    pub(crate) fn search(&mut self, rect: Rect, index: u8) {
        self.note(rect, Hit::Search(index));
        let placeholder = self.word(Label::Search);
        if let Some(field) = self.inputs.searches.get_mut(usize::from(index)) {
            field.draw(self.canvas, self.text, &self.inputs.look, rect, placeholder);
        }
    }

    /// The name of the entity chosen at `rect`, showing `name` unless it is being typed in (§4.3):
    /// a field of text, its name typed kept by Enter, Tab or a press elsewhere; greyed while it is
    /// `refused` for now (why), an edit under way undone.
    pub(crate) fn entity_name(&mut self, rect: Rect, name: &str, refused: Option<Label>) {
        match refused {
            Some(why) => self.ui.note_refused(rect, why),
            None => self.note(rect, Hit::EntityName),
        }
        let field = &mut self.inputs.entity_name;
        field.disabled = refused.is_some();
        field.set(name);
        field.draw(self.canvas, self.text, &self.inputs.look, rect, "");
    }

    /// The field of the colour `place` of [`Inputs::colours`] at `rect`, showing `colour` unless
    /// it is being used (§4.6): its swatch opens its picker, its value is typed. Greyed, `refused`
    /// says why if it is for now; else the engine has it not yet.
    pub(crate) fn colour(&mut self, rect: Rect, place: u8, colour: Pixel, refused: Option<Label>) {
        let Some(field) = self.inputs.colours.get_mut(usize::from(place)) else {
            return;
        };
        match (field.disabled, refused) {
            (false, _) => self.note(rect, Hit::Colour(place)),
            (true, Some(why)) => self.ui.note_refused(rect, why),
            (true, None) => self.note_inert(rect),
        }
        let Some(field) = self.inputs.colours.get_mut(usize::from(place)) else {
            return;
        };
        field.set(colour);
        field.draw(self.canvas, self.text, &self.inputs.look, rect);
    }

    /// The list of place `place` of [`Inputs::lists`] at `rect`, showing `words`: it opens in a
    /// surface of its own.
    pub(crate) fn list(&mut self, rect: Rect, place: u8, words: &str) {
        self.note(rect, Hit::List(place));
        if let Some(select) = self.inputs.lists.get(usize::from(place)) {
            select.draw(self.canvas, self.text, &self.inputs.look, rect, words);
        }
    }

    /// The head of a section (§4.4) at `rect`, open or folded, with its switch when it has one,
    /// on or off: the component of a head, `aside` its short value at its end. The head plays
    /// `hit` (it folds or unfolds); its switch plays its own, never the head's, greyed when that
    /// waits ([`Hit::waits`]).
    pub(crate) fn section(
        &mut self,
        rect: Rect,
        hit: Hit,
        (title, aside): (Label, &str),
        open: bool,
        switch: Option<(bool, Hit)>,
    ) {
        self.note(rect, hit);
        let look = self.inputs.look;
        if let Some((_, plays)) = switch {
            // Noted after the head: the last noted is found first under the pointer.
            let at = widgets::SectionHead::switch(&look, rect);
            self.note(at, plays);
        }
        let spec = widgets::SectionSpec {
            title: self.word(title),
            aside,
            enable: switch.map(|(on, _)| on),
        };
        let waits = switch.is_some_and(|(_, plays)| plays.waits());
        widgets::SectionHead::new(open).with_switch(waits).draw(
            self.canvas,
            self.text,
            &self.inputs.look,
            rect,
            &spec,
        );
    }

    /// The head of a group of lines the editor has none of yet (`unbuilt`) at `rect`, titled
    /// `title`: folded, greyed whole and played by nothing, its tooltip saying so, then `help`,
    /// what the group holds.
    pub(crate) fn section_unbuilt(&mut self, rect: Rect, title: Label, help: Label) {
        let spec = widgets::SectionSpec {
            title: self.word(title),
            aside: "",
            enable: None,
        };
        let look = self.inputs.look;
        widgets::SectionHead::new(false).draw_greyed(
            self.canvas,
            (self.text, &look),
            (rect, look.panel),
            &spec,
        );
        self.note_unbuilt(rect, Some(help));
    }

    /// The button that puts back the default at the end of the line of property at `line`,
    /// played only when the value `differs` from its default (inert until then).
    pub(crate) fn reset(&mut self, line: Rect, differs: bool) {
        let look = self.inputs.look;
        let parts = widgets::PropertyLine::at(&look, line);
        let at = parts.action(&look, look.line_actions - 1);
        self.note_inert(at);
        widgets::ResetButton::default().draw_kept(self.canvas, (self.text, &look), at, differs);
    }

    /// A line of property (§3.3) at `rect`: the component of a line, its name drawn (noted as a
    /// piece that tells its whole name when the column cuts it); the room of its control.
    pub(crate) fn property(&mut self, rect: Rect, name: Label) -> Rect {
        let line = widgets::PropertyLine::at(&self.inputs.look, rect);
        let words = self.word(name);
        line.draw_label(self.canvas, self.text, &self.inputs.look, words, None);
        // A name cut in its column gives its whole name in a tooltip; one read in full, none.
        if line.label_cut(self.text, &self.inputs.look, words, false) {
            self.note(line.label, Hit::Name(name));
        }
        line.control
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_reaches_the_fields_in_the_order_of_reading_and_turns_round() {
        let mut ui = Ui::new();
        // Noted out of their order: a search under the title, two lines of vectors, a colour.
        ui.under.push((Rect::new(10, 300, 200, 28), Hit::Colour(0)));
        ui.under.push((Rect::new(10, 40, 200, 28), Hit::Search(1)));
        ui.under.push((Rect::new(10, 200, 200, 28), Hit::Vector(1)));
        ui.under
            .push((Rect::new(400, 40, 80, 28), Hit::Act(Action::Quit)));
        ui.under.push((Rect::new(10, 100, 200, 28), Hit::Vector(0)));
        let walk = |backward: bool| {
            let mut at = Hit::Search(1);
            let mut seen = Vec::new();
            for _ in 0..4 {
                at = ui.field_after(at, backward, |_| true).unwrap_or(at);
                seen.push(at);
            }
            seen
        };
        assert_eq!(
            walk(false),
            [
                Hit::Vector(0),
                Hit::Vector(1),
                Hit::Colour(0),
                Hit::Search(1)
            ]
        );
        assert_eq!(
            walk(true),
            [
                Hit::Colour(0),
                Hit::Vector(1),
                Hit::Vector(0),
                Hit::Search(1)
            ]
        );
        // Alone, it keeps the keys.
        let mut alone = Ui::new();
        alone
            .under
            .push((Rect::new(10, 40, 200, 28), Hit::Search(1)));
        assert_eq!(
            alone.field_after(Hit::Search(1), false, |_| true),
            Some(Hit::Search(1))
        );
    }

    #[test]
    fn tab_goes_round_the_panel_it_is_in_and_steps_over_a_field_that_cannot_be_played() {
        let mut ui = Ui::new();
        // Two panels side by side, their heads at the top.
        ui.under
            .push((Rect::new(0, 0, 300, 40), Hit::Head(PanelId::Properties)));
        ui.under
            .push((Rect::new(310, 0, 300, 40), Hit::Head(PanelId::SceneTree)));
        ui.under.push((Rect::new(10, 50, 200, 28), Hit::Search(0)));
        ui.under.push((Rect::new(320, 60, 200, 28), Hit::Search(1)));
        ui.under.push((Rect::new(10, 100, 200, 28), Hit::Vector(0)));
        ui.under.push((Rect::new(10, 150, 200, 28), Hit::Vector(1)));
        let playable = |hit: Hit| hit != Hit::Vector(1);
        let next = |from: Hit| ui.field_after(from, false, playable);
        assert_eq!(next(Hit::Search(0)), Some(Hit::Vector(0)));
        assert_eq!(
            next(Hit::Vector(0)),
            Some(Hit::Search(0)),
            "the greyed line stepped over, round the panel, never into the other"
        );
        assert_eq!(
            next(Hit::Search(1)),
            Some(Hit::Search(1)),
            "alone in its panel, kept"
        );
    }

    #[test]
    fn only_what_the_engine_changes_and_fields_not_greyed_are_typed() {
        let mut inputs = Inputs::new();
        use crate::panels::{VECTOR_POSITION, VECTOR_ROTATION, VECTOR_SCALE};
        for live in [true, false] {
            inputs.pose_live = live;
            for place in [VECTOR_POSITION, VECTOR_ROTATION, VECTOR_SCALE] {
                assert_eq!(inputs.can_type(Hit::Vector(place)), live, "{place}");
            }
            assert!(
                !inputs.can_type(Hit::Vector(VECTOR_SCALE + 1)),
                "the velocity"
            );
        }
        assert!(inputs.can_type(Hit::Search(0)));
        inputs.searches[0].disabled = true;
        assert!(!inputs.can_type(Hit::Search(0)));
    }

    #[test]
    fn a_field_reached_by_tab_is_typed_all_its_text_selected() {
        let mut inputs = Inputs::new();
        assert!(!inputs.typing(Hit::Search(0)));
        inputs.start_typing(Hit::Search(0), false);
        assert!(inputs.typing(Hit::Search(0)));
        inputs.start_typing(Hit::Vector(0), true);
        assert_eq!(
            inputs.vectors[0].editing(),
            Some(2),
            "Shift and Tab: its last axis"
        );
        inputs.start_typing(Hit::Colour(0), false);
        assert!(inputs.typing(Hit::Colour(0)));
    }

    /// The fault: a piece a part noted past its rooms was never forgotten when the part was
    /// painted again alone, and the list of the pieces grew at each painting. Each piece is cut to
    /// the rooms of its part; one outside them is let go; the list keeps its length.
    #[test]
    fn a_part_painted_again_alone_keeps_the_length_of_the_pieces() {
        let mut ui = Ui::new();
        let room = Rect::new(0, 0, 100, 50);
        let elsewhere = Rect::new(200, 0, 20, 20);
        ui.note(elsewhere, Hit::Readout);
        let paint = |ui: &mut Ui| {
            ui.begin_under_within(room);
            let from = ui.pieces_noted();
            ui.note(Rect::new(10, 10, 20, 20), Hit::Tree);
            // Past the room by half, and wholly out of it.
            ui.note(Rect::new(90, 40, 20, 20), Hit::FileList);
            ui.note(Rect::new(300, 300, 5, 5), Hit::Crumbs);
            ui.keep_within(from, &[Some(room), None]);
        };
        paint(&mut ui);
        let length = ui.pieces_noted();
        for _ in 0..10 {
            paint(&mut ui);
        }
        assert_eq!(ui.pieces_noted(), length, "the list never grows");
        assert_eq!(length, 3);
        assert_eq!(ui.rect_of(Hit::FileList), Some(Rect::new(90, 40, 10, 10)));
        assert_eq!(ui.rect_of(Hit::Crumbs), None);
        assert_eq!(
            ui.rect_of(Hit::Readout),
            Some(elsewhere),
            "another part's kept"
        );
    }
}

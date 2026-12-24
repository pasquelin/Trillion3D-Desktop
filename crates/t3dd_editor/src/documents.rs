//! The documents of the centre (`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/032-etudes-trillion3d-interface-composants-partages.md` §4.8, §7.3): a tab per
//! document open, the one chosen shown under the band. The scene shows the view; another kind
//! shows its editor, an empty state while the engine edits none. With none open, the welcome, as
//! the web editor's: the library of templates under a title that says what to do, opened on the
//! scenes, the documents of the project opened last a family at the head of its column
//! ([`crate::panels::library_browser`]); File › Recent documents lists them too.
//!
//! The documents are those of example of the project (`sample_data::DOCUMENTS`), but the scene:
//! its tab is named after the file of the scene open (`009-editeur`).

use crate::calibrator::CALIBRATOR_DOCUMENT;
use crate::labels::{self, Label, Language};
use crate::sample_data::{DOCUMENT_COUNT, DOCUMENTS, NEW_KINDS};
use crate::theme;
use crate::ui::{Hit, LibraryPlace, LibraryView, Paint, Rect};
use t3dd_controls::canvas::Canvas;
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{
    self, Event, Look, PanelHead, Surface, Tab, TabIntent, TabStrip, TileLay, TileSpec, Tiles,
};

/// Fixed (structure): the place of the scene the view shows among the documents of example.
pub(crate) const SCENE: usize = 0;

/// Fixed (structure): the tabs the band holds at most: every document of the project, and the
/// calibrator of the test scenes ([`CALIBRATOR_DOCUMENT`]).
const TAB_COUNT: usize = DOCUMENT_COUNT + 1;

/// What the documents ask of the editor after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocumentAsk {
    /// Nothing seen changed.
    None,
    /// What they show changed: drawn again.
    Changed,
    /// The tab of this rank chosen: by its command (`editor.document.set_chosen`).
    Choose(usize),
    /// The tab of this rank closed: by its command (`editor.document.close`).
    Close(usize),
    /// The document of this place in [`DOCUMENTS`] opened: by its command
    /// (`editor.document.open`).
    Open(usize),
}

/// The documents the editor keeps (`009-editeur`): those open, by
/// their places in [`DOCUMENTS`] in the order of their tabs, the tab chosen, and those of the
/// project opened last, the most recent first. Written by the commands `editor.document.*` alone;
/// the band of the tabs shows a copy of them ([`Documents::follow`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DocumentsKept {
    open: Vec<usize>,
    chosen: usize,
    recent: Vec<usize>,
}

impl DocumentsKept {
    /// The scene open and chosen, as at the start; the documents of example opened last in their
    /// order, the scene first. Its room made once: nothing is allocated after.
    pub(crate) fn new() -> Self {
        let mut open = Vec::with_capacity(TAB_COUNT);
        open.push(SCENE);
        Self {
            open,
            chosen: 0,
            recent: (0..DOCUMENT_COUNT).collect(),
        }
    }

    /// The count of the documents open.
    pub(crate) fn count(&self) -> usize {
        self.open.len()
    }

    /// The document shown, by its place in [`DOCUMENTS`]; none: the welcome.
    pub(crate) fn shown(&self) -> Option<usize> {
        self.open.get(self.chosen).copied()
    }

    /// Opens the document of place `document` in [`DOCUMENTS`], or chooses its tab if it is open:
    /// it becomes the most recent. Past them, [`CALIBRATOR_DOCUMENT`] opens the tab of the
    /// calibrator, never among the recent documents. Whether it is one of them.
    pub(crate) fn open_document(&mut self, document: usize) -> bool {
        if document > CALIBRATOR_DOCUMENT {
            return false;
        }
        match self.open.iter().position(|open| *open == document) {
            Some(tab) => self.chosen = tab,
            None => {
                self.open.push(document);
                self.chosen = self.open.len() - 1;
            }
        }
        if document == CALIBRATOR_DOCUMENT {
            return true;
        }
        match self.recent.iter().position(|one| *one == document) {
            Some(rank) => self.recent[..=rank].rotate_right(1),
            None => self.recent.insert(0, document),
        }
        true
    }

    /// Chooses the tab `tab`; whether there is one.
    pub(crate) fn choose(&mut self, tab: usize) -> bool {
        let there = tab < self.open.len();
        if there {
            self.chosen = tab;
        }
        there
    }

    /// The document of the tab `tab`, if it is open.
    pub(crate) fn document(&self, tab: usize) -> Option<usize> {
        self.open.get(tab).copied()
    }

    /// Whether no document is open: the welcome shows.
    pub(crate) fn none_open(&self) -> bool {
        self.open.is_empty()
    }

    /// Closes the tab `tab`: the one after it is chosen in its place, else the one before; whether
    /// there is one.
    pub(crate) fn close(&mut self, tab: usize) -> bool {
        if tab >= self.open.len() {
            return false;
        }
        self.open.remove(tab);
        if self.chosen > tab {
            self.chosen -= 1;
        }
        self.chosen = self.chosen.min(self.open.len().saturating_sub(1));
        true
    }
}

/// What the band of the tabs and the welcome show of the documents the editor keeps (a copy of
/// [`DocumentsKept`], taken after each boundary by [`Self::follow`]), the band of their tabs and
/// the welcome.
#[derive(Debug)]
pub(crate) struct Documents {
    /// The documents open, the tab chosen, those of the project opened last: a copy of what is
    /// kept, the one writing of them ([`DocumentsKept`]).
    kept: DocumentsKept,
    /// The band of the tabs.
    strip: TabStrip,
    /// What each document says of itself under its name, by its place in [`DOCUMENTS`] (its kind
    /// in its folder), and the language it is written in: written again only when it changes.
    hints: ([String; DOCUMENT_COUNT], Option<Language>),
    /// What the library of the welcome looks at: on the scenes again each time the centre empties.
    pub(crate) start: LibraryView,
    /// Whether the scene was edited and not saved, as its band was last drawn: its tab wears the
    /// mark, and the band is laid with it until it is drawn again.
    scene_unsaved: bool,
    /// The name of the scene, as its band was last drawn: its tab is named so.
    scene_name: String,
    /// The language the band was last painted in: the tab of the calibrator is named in it.
    tab_language: Language,
    /// What the view says in place of the scene, while another project opens.
    waits: Option<Label>,
}

impl Documents {
    /// What shows the documents kept at the start: the scene open and chosen.
    pub(crate) fn new() -> Self {
        Self {
            kept: DocumentsKept::new(),
            strip: TabStrip::default(),
            hints: (std::array::from_fn(|_| String::new()), None),
            start: LibraryView::scenes(),
            scene_unsaved: false,
            scene_name: String::new(),
            tab_language: Language::English,
            waits: None,
        }
    }

    /// The documents of the project opened last, the most recent first, by their places in
    /// [`DOCUMENTS`].
    pub(crate) fn recent(&self) -> &[usize] {
        &self.kept.recent
    }

    /// Writes what each document says of itself under its name in `language`, if it is not
    /// written in it yet: nothing is written again while the language stays.
    pub(crate) fn write_hints(&mut self, language: Language) {
        if self.hints.1 == Some(language) {
            return;
        }
        for (hint, (kind, _)) in self.hints.0.iter_mut().zip(&DOCUMENTS) {
            let kind = &NEW_KINDS[*kind];
            hint.clear();
            labels::fill(
                hint,
                Label::RecentKindIn.text(language),
                &[kind.name.text(language), kind.folder],
            );
        }
        self.hints.1 = Some(language);
    }

    /// What the document of place `document` says of itself under its name (its kind in its
    /// folder), as last written ([`Self::write_hints`]).
    pub(crate) fn hint(&self, document: usize) -> &str {
        self.hints.0.get(document).map_or("", String::as_str)
    }

    /// The recent document under the pointer in the welcome, its tiles laid in `tiles` `side`
    /// large: where its tile lies, and what its bubble says (its kind in its folder).
    pub(crate) fn recent_tip(
        &self,
        setup: (&Text, &Look),
        (tiles, side): (Rect, i64),
    ) -> Option<(Rect, &str)> {
        let view = &self.start;
        if !self.kept.open.is_empty() || !view.recent || view.recent_folded {
            return None;
        }
        let rank = view.tiles.hovered()?;
        let document = *self.kept.recent.get(rank)?;
        let tile = Tiles::place(setup.0, setup.1, (tiles, 0), TileLay::Grid(side), rank);
        Some((tile, self.hint(document)))
    }

    /// The document shown, by its place in [`DOCUMENTS`]; none: the welcome.
    pub(crate) fn shown(&self) -> Option<usize> {
        self.kept.shown()
    }

    /// Whether the scene is the document shown and the view shows it: not while another project
    /// opens ([`Self::wait_for`]).
    pub(crate) fn scene_shown(&self) -> bool {
        self.shown() == Some(SCENE) && self.waits.is_none()
    }

    /// The view of the scene says `said` in its place while another project opens; nothing: it
    /// shows the scene again.
    pub(crate) fn wait_for(&mut self, said: Option<Label>) {
        self.waits = said;
    }

    /// Whether the calibrator of the test scenes is the document shown.
    pub(crate) fn calibrator_shown(&self) -> bool {
        self.shown() == Some(CALIBRATOR_DOCUMENT)
    }

    /// What the pointer looks like over `point` of the band of the tabs at `band`, as the band
    /// says.
    pub(crate) fn cursor_at(
        &self,
        setup: (&Text, &Look),
        band: Rect,
        point: (f32, f32),
    ) -> widgets::Cursor {
        let (tabs, count) = self.tabs();
        self.strip
            .cursor_at(setup, band, (&tabs[..count], self.kept.chosen), point)
    }

    /// The count of the documents open.
    #[cfg(any(test, feature = "self-test"))]
    pub(crate) fn count(&self) -> usize {
        self.kept.count()
    }

    /// Shows the documents `kept` (after a boundary): copied into the room made at the start,
    /// nothing allocated; the welcome back on the scenes when the last document closed. Whether
    /// what is shown changed.
    pub(crate) fn follow(&mut self, kept: &DocumentsKept, welcome: (bool, i64)) -> bool {
        let mut moved = (self.start.recent_folded, self.start.offset) != welcome;
        if self.kept != *kept {
            let emptied = !self.kept.open.is_empty() && kept.open.is_empty();
            self.kept.clone_from(kept);
            if emptied {
                self.start = LibraryView::scenes();
            }
            moved = true;
        }
        // What is kept of the welcome, kept across a centre emptied: its recent documents folded
        // or not, how far its tiles scroll.
        (self.start.recent_folded, self.start.offset) = welcome;
        moved
    }

    /// The tabs of the documents open, the first `count` of them; the tab of the scene named after
    /// its file, the tab of the calibrator in the language its words were last written in. No
    /// allocation.
    fn tabs(&self) -> ([Tab<'_>; TAB_COUNT], usize) {
        let mut tabs = [Tab {
            label: "",
            icon: None,
            unsaved: false,
            closable: true,
        }; TAB_COUNT];
        let language = self.tab_language;
        for (tab, document) in tabs.iter_mut().zip(&self.kept.open) {
            match DOCUMENTS.get(*document) {
                Some((kind, name)) => {
                    tab.label = if *document == SCENE && !self.scene_name.is_empty() {
                        &self.scene_name
                    } else {
                        name
                    };
                    tab.icon = Some(NEW_KINDS[*kind].icon);
                }
                None => {
                    tab.label = Label::CalibratorTitle.text(language);
                    tab.icon = Some(Icon::Gauge);
                }
            }
            tab.unsaved = *document == SCENE && self.scene_unsaved;
        }
        (tabs, self.kept.open.len())
    }

    /// Takes `event` for the band of the tabs at `band`: a tab chosen, a tab closed, asked of
    /// their commands; the band drawn again when it changed.
    pub(crate) fn event_band(
        &mut self,
        event: Event<'_>,
        setup: (&Text, &Look),
        band: Rect,
    ) -> DocumentAsk {
        let (tabs, count) = self.tabs();
        let before = self.strip;
        // The band moved apart from the tabs it lays, which borrow the names of the documents.
        let mut strip = self.strip;
        let intent = strip.event(event, setup, band, (&tabs[..count], self.kept.chosen));
        let ask = match intent {
            TabIntent::Choose(tab) if tab < count && tab != self.kept.chosen => {
                DocumentAsk::Choose(tab)
            }
            TabIntent::Close(tab) if tab < count => DocumentAsk::Close(tab),
            // The menu of a tab is the system's, which the editor has not yet.
            _ if strip == before => DocumentAsk::None,
            _ => DocumentAsk::Changed,
        };
        self.strip = strip;
        ask
    }

    /// Where the button that closes the tab shown lies in the band at `band`, as the band lays it.
    pub(crate) fn close_place(&self, setup: (&Text, &Look), band: Rect) -> Option<Rect> {
        let (tabs, count) = self.tabs();
        TabStrip::tab_rect(
            setup,
            band,
            (&tabs[..count], self.kept.chosen),
            self.kept.chosen,
        )?
        .1
    }

    /// The menu of the overflow of the band: what the window gives the clock to, and the pointer
    /// over its surface.
    pub(crate) fn menu_mut(&mut self) -> &mut widgets::MenuButton {
        self.strip.menu_mut()
    }

    /// What the menu of the overflow of the band opens over the content, if open.
    pub(crate) fn surface(&self, setup: (&Text, &Look)) -> Option<Surface> {
        let (tabs, count) = self.tabs();
        self.strip
            .surface(setup, (&tabs[..count], self.kept.chosen))
    }

    /// Takes `event`, in the pixels of the surface of the overflow (`size` large).
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        size: (i64, i64),
    ) -> DocumentAsk {
        let (tabs, count) = self.tabs();
        let mut strip = self.strip;
        let intent = strip.event_surface(event, look, (&tabs[..count], self.kept.chosen), size);
        self.strip = strip;
        match intent {
            TabIntent::Choose(tab) if tab < count => DocumentAsk::Choose(tab),
            _ => DocumentAsk::None,
        }
    }

    /// What the pointer looks like at `point` of the surface of the overflow, `size` large.
    pub(crate) fn surface_cursor(
        &self,
        look: &Look,
        at: ((i64, i64), (f32, f32)),
    ) -> widgets::Cursor {
        let (tabs, count) = self.tabs();
        self.strip
            .surface_cursor(look, (&tabs[..count], self.kept.chosen), at)
    }

    /// Draws the surface of the overflow at (0, 0) of `canvas`, `size` large.
    pub(crate) fn draw_surface(
        &self,
        canvas: &mut Canvas,
        setup: (&Text, &Look),
        size: (i64, i64),
    ) {
        let (tabs, count) = self.tabs();
        self.strip
            .draw_surface(canvas, setup, (&tabs[..count], self.kept.chosen), size);
    }
}

#[cfg(test)]
impl Documents {
    /// What the commands `editor.document.*` keep, as this copy shows it.
    fn as_kept(&self) -> DocumentsKept {
        self.kept.clone()
    }

    /// The document of place `document` opened by its command, and shown.
    pub(crate) fn open_document(&mut self, document: usize) {
        let mut kept = self.as_kept();
        kept.open_document(document);
        self.follow(&kept, (self.start.recent_folded, self.start.offset));
    }

    /// The tab `tab` closed by its command, and shown.
    pub(crate) fn close(&mut self, tab: usize) {
        let mut kept = self.as_kept();
        kept.close(tab);
        self.follow(&kept, (self.start.recent_folded, self.start.offset));
    }
}

/// The band of the tabs of the documents at `document`, over the view at `view`: the one place it
/// is worked out, for what paints it and what marks it to paint again.
pub(crate) fn tabs_band(document: Rect, view: Rect) -> Rect {
    document.split_top(view.y - document.y).0
}

/// Paints the documents at `document`, the view at `view` under their band (§4.8): the panel,
/// the band of the tabs, the editor of the document chosen when it is not the scene (the view is
/// the caller's; the calibrator as `calibrator` stands); the welcome at `document` whole when none
/// is open. The tab of the scene is named `scene_name`, and wears the mark of a document not saved
/// when `scene_unsaved`.
pub(crate) fn paint(
    paint: &mut Paint<'_>,
    (document, view): (Rect, Rect),
    ((scene_unsaved, scene_name), calibrator): ((bool, &str), &crate::calibrator::CalibratorKept),
) {
    paint.inputs.documents.scene_unsaved = scene_unsaved;
    let named = &mut paint.inputs.documents.scene_name;
    if named != scene_name {
        // Its room kept: written again only when the scene is named otherwise.
        named.clear();
        named.push_str(scene_name);
    }
    paint.inputs.documents.tab_language = paint.language;
    let band = tabs_band(document, view);
    // Under the scene, the view lies over its room: the card of the whole document is painted
    // within the band alone, its corners those of the document, and nothing of the room of the
    // view is touched (no pixel written there, none laid over what was there).
    let room = if paint.inputs.documents.scene_shown() {
        band
    } else {
        document
    };
    let whole = paint.canvas.clip_to((room.x, room.y, room.w, room.h));
    paint.card(document);
    paint.canvas.restore(whole);
    if paint.inputs.documents.kept.open.is_empty() {
        home(paint, document);
        return;
    }
    paint.note(band, Hit::Tabs);
    let look = paint.inputs.look;
    let documents = &paint.inputs.documents;
    let (tabs, count) = documents.tabs();
    documents.strip.draw(
        paint.canvas,
        paint.text,
        &look,
        (band, true),
        (&tabs[..count], documents.kept.chosen),
    );
    // Under the scene, the view lies over its room: the editor of a document is not painted.
    if documents.scene_shown() {
        return;
    }
    let Some(shown) = documents.shown() else {
        return;
    };
    if shown == CALIBRATOR_DOCUMENT {
        crate::calibrator::paint(paint, view, calibrator);
        return;
    }
    // The scene while another project opens: what the editor does, never an image of before.
    let said = documents.waits.filter(|_| shown == SCENE);
    let said = said.unwrap_or(Label::EditorLater);
    let icon = NEW_KINDS[DOCUMENTS[shown].0].icon;
    paint.note_inert(view);
    paint.empty(view, (icon, said), None);
}

/// Paints the welcome at `rect`: under a head titled as the web editor's (« To start, pick a
/// template »), the library of templates in the rest ([`crate::panels::library_browser`]), opened
/// on the scenes, the documents opened last a family at the head of its column.
fn home(paint: &mut Paint<'_>, rect: Rect) {
    let look = paint.inputs.look;
    let (head, rest) = rect.split_top(PanelHead::height(&look));
    let title = paint.word(Label::LibraryStartTitle);
    PanelHead::draw_title(paint.canvas, (paint.text, &look), head, title);
    let inset = paint.p(theme::chart().inset);
    let (library, _) = rest.split_bottom(inset);
    let language = paint.language;
    paint.inputs.documents.write_hints(language);
    crate::panels::library_browser(paint, library, (LibraryPlace::Start, ""));
}

/// The tiles of the documents `recent`, by their places in [`DOCUMENTS`], in their order: each the
/// glyph and the tint of its kind and its name; and their count. No allocation.
pub(crate) fn recent_tiles(recent: &[usize]) -> ([TileSpec<'static>; DOCUMENT_COUNT], usize) {
    let mut count = 0;
    let specs = std::array::from_fn(|rank| {
        let Some(tile) = recent
            .get(rank)
            .and_then(|document| document_tile(*document))
        else {
            return TileSpec {
                kind: (NEW_KINDS[0].icon, NEW_KINDS[0].tint.pixel()),
                title: "",
                sentence: "",
            };
        };
        count += 1;
        tile
    });
    (specs, count)
}

/// The tile of the document of place `document` in [`DOCUMENTS`]: the glyph and the tint of its
/// kind, and its name; what its tile, its card and its row of File › Recent documents show.
pub(crate) fn document_tile(document: usize) -> Option<TileSpec<'static>> {
    let &(kind, name) = DOCUMENTS.get(document)?;
    let kind = &NEW_KINDS[kind];
    Some(TileSpec {
        kind: (kind.icon, kind.tint.pixel()),
        title: name,
        sentence: "",
    })
}

/// The documents `recent`, by their places in [`DOCUMENTS`], held in an array, and their count:
/// kept or read without a borrow of the documents. No allocation.
pub(crate) fn held(recent: &[usize]) -> ([usize; DOCUMENT_COUNT], usize) {
    let count = recent.len().min(DOCUMENT_COUNT);
    let mut held = [0; DOCUMENT_COUNT];
    held[..count].copy_from_slice(&recent[..count]);
    (held, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_controls::widgets::test_kit::canvas as sized_canvas;

    /// Paints the documents of `inputs` at 2 pixels a point in a centre of 1 000 by 700 points.
    fn painted(inputs: &mut crate::ui::Inputs, ui: &mut crate::ui::Ui, text: &Text) -> Canvas {
        let mut canvas = sized_canvas(2400, 1600);
        let centre = Rect::new(100, 100, 2000, 1400);
        painted_on(&mut canvas, (inputs, ui, text), (centre, centre));
        canvas
    }

    /// Paints the documents of `inputs` on `canvas` at 2 pixels a point, at `document`, the view
    /// at `view`.
    fn painted_on(
        canvas: &mut Canvas,
        (inputs, ui, text): (&mut crate::ui::Inputs, &mut crate::ui::Ui, &Text),
        (document, view): (Rect, Rect),
    ) {
        ui.begin_under();
        let mut painter = Paint {
            canvas,
            text,
            scale: 2.0,
            language: Language::French,
            ui,
            inputs,
        };
        let calibrator = crate::calibrator::CalibratorKept::new();
        paint(
            &mut painter,
            (document, view),
            ((false, crate::panels::SCENE_NAME), &calibrator),
        );
    }

    /// The fault: under the scene, the card of the document filled the whole room of the view, in
    /// millions of pixels unseen at each hover of a tab, and laid its corners over what was there
    /// before, so that the band painted alone did not paint as the layer painted whole. Under the
    /// scene, the painting of the documents touches no pixel of the view, and paints the band the
    /// same whatever lies under the view.
    #[test]
    fn under_the_scene_the_documents_touch_no_pixel_of_the_view() {
        let (mut inputs, mut ui, text) = at_scale_two();
        assert!(
            inputs.documents.scene_shown(),
            "the scene in front at the opening"
        );
        let document = Rect::new(100, 100, 2000, 1400);
        let view = Rect::new(100, 180, 2000, 1320);
        let band = tabs_band(document, view);
        let ground = inputs.look.chassis;
        let mut painted_over = |under: t3dd_controls::canvas::Pixel| {
            let mut canvas = sized_canvas(2400, 1600);
            canvas.fill(0, 0, 2400, 1600, ground);
            canvas.fill(view.x, view.y, view.w, view.h, under);
            painted_on(&mut canvas, (&mut inputs, &mut ui, &text), (document, view));
            canvas
        };
        let (red, blue) = (
            t3dd_controls::canvas::rgb(255, 0, 0),
            t3dd_controls::canvas::rgb(0, 0, 255),
        );
        let (over_red, over_blue) = (painted_over(red), painted_over(blue));
        let room = (view.x, view.y, view.w, view.h);
        assert!(
            over_red
                .pixels_of(room)
                .iter()
                .all(|pixel| *pixel == Some(red)),
            "a pixel of the view was written"
        );
        let strip = (band.x, band.y, band.w, band.h);
        assert_eq!(
            over_red.pixels_of(strip),
            over_blue.pixels_of(strip),
            "the band painted alone depends on nothing under the view"
        );
    }

    /// The tab of the scene wears the mark of a document not saved once the scene was edited, as
    /// the header does, and only it; the band is laid with the mark until it is drawn again.
    #[test]
    fn the_tab_of_the_scene_edited_wears_the_mark_of_a_document_not_saved() {
        let (mut inputs, mut ui, text) = at_scale_two();
        inputs.documents.open_document(2);
        let setup = (&text, &crate::test_kit::look(2.0));
        let band = Rect::new(0, 0, 2000, setup.1.control);
        let mut laid = |inputs: &mut crate::ui::Inputs, unsaved: bool| {
            let mut canvas = sized_canvas(2400, 1600);
            ui.begin_under();
            let mut painter = Paint {
                canvas: &mut canvas,
                text: &text,
                scale: 2.0,
                language: Language::French,
                ui: &mut ui,
                inputs,
            };
            let centre = Rect::new(100, 100, 2000, 1400);
            let calibrator = crate::calibrator::CalibratorKept::new();
            paint(
                &mut painter,
                (centre, centre),
                ((unsaved, crate::panels::SCENE_NAME), &calibrator),
            );
            let (tabs, count) = inputs.documents.tabs();
            assert_eq!(count, 2);
            let marks = [tabs[0].unsaved, tabs[1].unsaved];
            let width = |index| {
                TabStrip::tab_rect(setup, band, (&tabs[..count], 1), index)
                    .map_or(0, |(tab, _)| tab.w)
            };
            (marks, width(0), width(1))
        };
        let (marks, scene, other) = laid(&mut inputs, false);
        assert_eq!(marks, [false, false]);
        let (marks, edited, still) = laid(&mut inputs, true);
        assert_eq!(marks, [true, false], "the scene's tab only");
        assert!(edited > scene, "the mark has its room in the tab");
        assert_eq!(still, other);
    }

    /// What the documents lay, the image and the text, at 2 pixels a point.
    fn at_scale_two() -> (crate::ui::Inputs, crate::ui::Ui, Text) {
        let text = crate::test_kit::text(2.0);
        let ui = crate::ui::Ui::new();
        let mut inputs = crate::ui::Inputs::new();
        inputs.look = crate::test_kit::look(2.0);
        (inputs, ui, text)
    }

    /// The welcome painted at 2 pixels a point, the tab of the scene closed: what it laid, the
    /// image, the text.
    fn welcome() -> (crate::ui::Inputs, crate::ui::Ui, Text) {
        let (mut inputs, ui, text) = at_scale_two();
        inputs.documents.close(0);
        (inputs, ui, text)
    }

    /// The documents of `inputs` painted, as `painted` paints them: the image, the look, and the
    /// column of the library at `place`.
    fn library_column(
        inputs: &mut crate::ui::Inputs,
        ui: &mut crate::ui::Ui,
        (text, place): (&Text, LibraryPlace),
    ) -> (Canvas, Look, Rect) {
        let canvas = painted(inputs, ui, text);
        let look = inputs.look;
        let Some(column) = ui.rect_of(Hit::LibraryKinds(place)) else {
            panic!("the welcome shows the library");
        };
        (canvas, look, column)
    }

    /// The pixels of `canvas` in the band `line` from `from` to `to` across.
    fn band(
        canvas: &Canvas,
        line: Rect,
        (from, to): (i64, i64),
    ) -> Vec<t3dd_controls::canvas::Pixel> {
        canvas
            .pixels_of((from, line.y, to - from, line.h))
            .into_iter()
            .flatten()
            .collect()
    }

    /// Whether `line` of `canvas` shows `count` at its end, nothing between its name and it.
    fn counted(canvas: &Canvas, (text, look): (&Text, &Look), line: Rect, count: usize) -> bool {
        let written = widgets::Small::of(&count);
        let end = line.right() - look.field_padding;
        let width = text.width(t3dd_controls::text::Style::Figures, written.as_str());
        let ground = canvas.pixel(line.right() - 1, line.y + line.h / 2);
        band(canvas, line, (end - width, end))
            .iter()
            .any(|pixel| Some(*pixel) != ground)
            && band(canvas, line, (end - width - look.gap, end - width))
                .iter()
                .all(|pixel| Some(*pixel) == ground)
    }

    /// A press and a release at the middle of `rect`.
    fn click_at(rect: Rect) -> [Event<'static>; 2] {
        let middle = rect.middle();
        let mods = widgets::Mods::default();
        [Event::Down(middle, mods), Event::Up(middle, mods)]
    }

    /// The column of the library lists each kind in its color, with how many templates it holds
    /// at the end of its line; a project with no recent document lists no family of them, and
    /// its welcome shows no head of them.
    #[test]
    fn each_kind_of_the_library_wears_its_color_and_its_count_of_templates() {
        let (mut inputs, mut ui, text) = welcome();
        inputs.documents.kept.recent.clear();
        let (canvas, look, column) =
            library_column(&mut inputs, &mut ui, (&text, LibraryPlace::Start));
        let kinds = &inputs.documents.start.kinds;
        for (index, kind) in NEW_KINDS.iter().enumerate().take(3) {
            let line = kinds.line_rect(&look, column, (NEW_KINDS.len(), index));
            let glyph = band(&canvas, line, (line.x, line.x + line.w / 4));
            assert!(
                glyph.contains(&kind.tint.pixel()),
                "the glyph of line {index} in its color"
            );
            assert!(
                counted(&canvas, (&text, &look), line, kind.templates.len()),
                "the count of line {index} at its end"
            );
        }
        assert_eq!(ui.rect_of(Hit::RecentFold), None);
    }

    /// The recent documents are the first family of the welcome's column, over the scenes, with
    /// their count; the library of the band, and a library over no recent document, have none.
    #[test]
    fn the_welcome_lists_its_recent_documents_first_with_their_count() {
        let (mut inputs, mut ui, text) = welcome();
        let (canvas, look, column) =
            library_column(&mut inputs, &mut ui, (&text, LibraryPlace::Start));
        let lines = NEW_KINDS.len() + 1;
        let kinds = &inputs.documents.start.kinds;
        let first = kinds.line_rect(&look, column, (lines, 0));
        assert!(counted(&canvas, (&text, &look), first, DOCUMENT_COUNT));
        let scenes = kinds.line_rect(&look, column, (lines, 1));
        let glyph = band(&canvas, scenes, (scenes.x, scenes.x + scenes.w / 4));
        assert!(
            glyph.contains(&theme::chart().tint_scene),
            "the scenes under them"
        );
        // Opened on the scenes, as the web editor's: the head of the recent documents waits.
        assert!(ui.rect_of(Hit::RecentFold).is_none());
        let column = crate::panels::LibraryColumn::new(Language::French, DOCUMENT_COUNT, look.text);
        assert_eq!(
            column.lines().0.first(),
            Some(&(
                Some(t3dd_controls::icons::Icon::History),
                "Documents récents"
            ))
        );
        assert_eq!(
            column.lines().1.1.first(),
            Some(&DOCUMENT_COUNT),
            "their count"
        );
        assert_eq!(column.line_of(&inputs.documents.start), 1);
        let band_column = crate::panels::LibraryColumn::new(Language::French, 0, look.text);
        assert_eq!(band_column.lines().0.len(), NEW_KINDS.len());
        assert_eq!(
            crate::panels::library_recent(&inputs, LibraryPlace::Band).1,
            0
        );
    }

    /// Chosen in the column, the recent documents show their tiles under their head, which folds
    /// them; a click picks one (letting go of the template chosen) and shows its card, whose
    /// button opens it again; a second click opens it, and it becomes the most recent.
    #[test]
    fn the_recent_documents_chosen_show_their_tiles_a_click_picks_one_a_double_click_opens_it() {
        let (mut inputs, mut ui, text) = welcome();
        let place = LibraryPlace::Start;
        let (_, look, column) = library_column(&mut inputs, &mut ui, (&text, place));
        let family =
            inputs
                .documents
                .start
                .kinds
                .line_rect(&look, column, (NEW_KINDS.len() + 1, 0));
        for event in click_at(family) {
            crate::panels::library_column_event(
                &mut inputs,
                (place, column),
                event,
                Language::French,
            );
        }
        assert!(inputs.documents.start.recent, "their family in front");
        painted(&mut inputs, &mut ui, &text);
        let (Some(head), Some(tiles)) = (
            ui.rect_of(Hit::RecentFold),
            ui.rect_of(Hit::LibraryTiles(place)),
        ) else {
            panic!("their head and their tiles");
        };
        assert!(head.y + head.h <= tiles.y, "their tiles under their head");
        let found = ("", Language::French);
        assert_eq!(
            crate::panels::library_tile_count(&inputs, place, found),
            DOCUMENT_COUNT
        );
        assert_eq!(
            ui.rect_of(Hit::RecentOpen),
            None,
            "no card before one is picked"
        );
        // A click on the tile of the material picks it, the template « Base » let go.
        let side = crate::theme::px(crate::theme::chart().library_tile, 2.0);
        let stone = Tiles::place(&text, &look, (tiles, 0), TileLay::Grid(side), 1);
        let press = click_at(stone)[0];
        let tiles_at = (place, (tiles, side));
        crate::panels::library_tiles_event(&mut inputs, tiles_at, (press, &text), found);
        let start = inputs.documents.start;
        assert_eq!((start.picked, start.template), (Some(1), None));
        painted(&mut inputs, &mut ui, &text);
        assert!(
            ui.rect_of(Hit::RecentOpen).is_some(),
            "its card and its button"
        );
        // Folded by its head: no tile, the head stays.
        inputs.documents.start.recent_folded = true;
        painted(&mut inputs, &mut ui, &text);
        assert!(ui.rect_of(Hit::LibraryTiles(place)).is_none());
        assert!(ui.rect_of(Hit::RecentFold).is_some());
        inputs.documents.start.recent_folded = false;
        painted(&mut inputs, &mut ui, &text);
        // A plain press again opens nothing; a double click opens it: the welcome gives way to
        // it, the most recent now.
        crate::panels::library_tiles_event(&mut inputs, tiles_at, (press, &text), found);
        assert_eq!(
            inputs.documents.shown(),
            None,
            "a plain press opens nothing"
        );
        let widgets::Event::Down(point, mods) = press else {
            panic!("a press");
        };
        let double = widgets::Event::Down(point, mods.with_double(true));
        assert_eq!(
            crate::panels::library_tiles_event(&mut inputs, tiles_at, (double, &text), found),
            DocumentAsk::Open(1),
            "asked of its command, which the band shows at the boundary"
        );
        inputs.documents.open_document(1);
        assert_eq!(inputs.documents.shown(), Some(1));
        assert_eq!(inputs.documents.recent()[..2], [1, 0]);
    }

    /// The card of a recent document shows only while the recent documents are in front: chosen
    /// with none picked, they say to pick one, no template shown as chosen among them; one picked,
    /// then a kind chosen, the templates of that kind show without the card of the document.
    #[test]
    fn the_card_of_a_recent_document_shows_only_while_the_recent_documents_are_in_front() {
        let (mut inputs, mut ui, text) = welcome();
        let place = LibraryPlace::Start;
        let (canvas, look, column) = library_column(&mut inputs, &mut ui, (&text, place));
        // Opened on the scenes, their first template chosen: its card and its button that creates.
        let Some(create) = ui.first_inert() else {
            panic!("the card of the template chosen and its button");
        };
        let Some(tiles) = ui.rect_of(Hit::LibraryTiles(place)) else {
            panic!("the tiles of the scenes");
        };
        // The column of what is chosen, past the tiles: a card writes its title in the ink of the
        // text; an empty state says what to do in the muted ink only.
        let inset = theme::px(theme::chart().inset, 2.0);
        let chosen_column = Rect::new(tiles.x + tiles.w + inset, column.y, 2_000, column.h);
        let inks = |canvas: &Canvas| {
            let seen = band(
                canvas,
                chosen_column,
                (chosen_column.x, chosen_column.right()),
            );
            (seen.contains(&look.text), seen.contains(&look.muted))
        };
        assert_eq!(inks(&canvas), (true, true), "a template chosen: its card");
        let lines = NEW_KINDS.len() + 1;
        let line = |inputs: &crate::ui::Inputs, rank| {
            inputs
                .documents
                .start
                .kinds
                .line_rect(&look, column, (lines, rank))
        };
        let chosen = |inputs: &mut crate::ui::Inputs, rank| {
            for event in click_at(line(inputs, rank)) {
                crate::panels::library_column_event(
                    inputs,
                    (place, column),
                    event,
                    Language::French,
                );
            }
        };
        chosen(&mut inputs, 0);
        let canvas = painted(&mut inputs, &mut ui, &text);
        assert!(inputs.documents.start.recent && inputs.documents.start.picked.is_none());
        assert!(
            !matches!(ui.at(create.centre()), Some(Hit::Inert(_))),
            "no template card among the recent documents"
        );
        assert_eq!(ui.rect_of(Hit::RecentOpen), None);
        assert_eq!(
            inks(&canvas),
            (false, true),
            "no card: they say to pick one"
        );
        // One picked: its card.
        let Some(tiles) = ui.rect_of(Hit::LibraryTiles(place)) else {
            panic!("their tiles");
        };
        let side = crate::theme::px(crate::theme::chart().library_tile, 2.0);
        let stone = Tiles::place(&text, &look, (tiles, 0), TileLay::Grid(side), 1);
        let tiles_at = (place, (tiles, side));
        let found = ("", Language::French);
        let press = click_at(stone)[0];
        crate::panels::library_tiles_event(&mut inputs, tiles_at, (press, &text), found);
        painted(&mut inputs, &mut ui, &text);
        assert!(ui.rect_of(Hit::RecentOpen).is_some(), "its card");
        // The scenes chosen: their templates, none chosen, and no card of the document picked.
        chosen(&mut inputs, 1);
        painted(&mut inputs, &mut ui, &text);
        assert!(!inputs.documents.start.recent);
        assert_eq!(
            ui.rect_of(Hit::RecentOpen),
            None,
            "the document's card gone"
        );
        assert!(ui.rect_of(Hit::LibraryTiles(place)).is_some());
    }

    /// The bubble of a recent document under the pointer says its kind in its folder.
    #[test]
    fn the_bubble_of_a_recent_document_says_its_kind_in_its_folder() {
        let (mut inputs, mut ui, text) = welcome();
        let place = LibraryPlace::Start;
        inputs.documents.start.recent = true;
        painted(&mut inputs, &mut ui, &text);
        let look = inputs.look;
        let Some(tiles) = ui.rect_of(Hit::LibraryTiles(place)) else {
            panic!("the tiles of the recent documents");
        };
        let side = crate::theme::px(crate::theme::chart().library_tile, 2.0);
        let lay = (tiles, side);
        assert_eq!(inputs.documents.recent_tip((&text, &look), lay), None);
        let stone = Tiles::place(&text, &look, (tiles, 0), TileLay::Grid(side), 1);
        let moved = Event::Move(stone.middle(), widgets::Mods::default());
        crate::panels::library_tiles_event(
            &mut inputs,
            (place, lay),
            (moved, &text),
            ("", Language::French),
        );
        let said = format!("Matière dans {}", NEW_KINDS[8].folder);
        assert_eq!(
            inputs.documents.recent_tip((&text, &look), lay),
            Some((stone, said.as_str()))
        );
    }

    #[test]
    fn the_welcome_is_the_library_opened_on_the_scenes_under_its_title() {
        assert_eq!(
            Label::LibraryStartTitle.text(Language::French),
            "Pour commencer, choisissez un modèle"
        );
        let (mut inputs, mut ui, text) = welcome();
        painted(&mut inputs, &mut ui, &text);
        assert!(ui.rect_of(Hit::LibraryTiles(LibraryPlace::Start)).is_some());
        // On the scenes, the template a new scene starts from chosen (« Base »).
        let start = inputs.documents.start;
        assert_eq!((start.kind, start.tiles.chosen), (0, Some(1)));
        // Its own: the library of the band does not move with it.
        inputs.documents.start.kind = 8;
        assert_eq!(inputs.library.kind, 0);
        // Back to the scenes each time the centre empties.
        inputs.documents.open_document(2);
        inputs.documents.close(0);
        assert_eq!(inputs.documents.start, LibraryView::scenes());
    }

    /// The recent documents wear the glyph and the tint of their kind, as the web editor inks
    /// them, the most recent first: a document opened becomes the first. Each says its kind in its
    /// folder, in the language asked.
    #[test]
    fn a_recent_document_wears_the_glyph_and_the_tint_of_its_kind_as_the_web_editor_inks_them() {
        let mut documents = Documents::new();
        let seen = |documents: &Documents| {
            let (tiles, count) = recent_tiles(documents.recent());
            tiles[..count]
                .iter()
                .map(|tile| (tile.title, tile.kind))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            seen(&documents),
            [
                ("Main", (Icon::Scene, theme::chart().tint_scene)),
                ("Stone", (Icon::Hexagon, theme::chart().tint_material)),
                ("Player", (Icon::Code, theme::chart().tint_code)),
                (
                    "Title menu",
                    (Icon::GridView, theme::chart().tint_interface)
                ),
                ("Opening", (Icon::Play, theme::chart().tint_sequence)),
                ("Dusk", (Icon::Cloud, theme::chart().tint_sky)),
                ("Logo", (Icon::Picture, theme::chart().tint_image)),
            ]
        );
        documents.open_document(4);
        assert_eq!(documents.recent(), [4, 0, 1, 2, 3, 5, 6]);
        documents.write_hints(Language::French);
        assert_eq!(documents.hint(0), "Scène dans Scenes");
        documents.write_hints(Language::English);
        assert_eq!(documents.hint(0), "Scene in Scenes");
    }

    /// A tab chosen is drawn again even when the band itself did not change: pressed again while
    /// a first press on it was never released on the band (the pointer let go out of the window),
    /// after the menu of the overflow chose another tab.
    #[test]
    fn a_tab_chosen_is_drawn_again_even_when_its_band_did_not_change() {
        let text = crate::test_kit::text(2.0);
        let look = crate::test_kit::look(2.0);
        let setup = (&text, &look);
        let band = Rect::new(0, 0, 2000, look.control);
        let mut documents = Documents::new();
        documents.open_document(2);
        let (tabs, count) = documents.tabs();
        let Some((tab, _)) = TabStrip::tab_rect(setup, band, (&tabs[..count], 1), 0) else {
            panic!("the tab of the scene laid");
        };
        let down = Event::Down(tab.middle(), widgets::Mods::default());
        let press = |documents: &mut Documents| documents.event_band(down, setup, band);
        // The tab asked of its command, which the band shows at the boundary.
        assert_eq!(press(&mut documents), DocumentAsk::Choose(0));
        let mut kept = documents.as_kept();
        assert!(kept.choose(0));
        assert!(documents.follow(&kept, (false, 0)));
        assert!(documents.scene_shown());
        // The menu of the overflow chooses the other tab, as `event_surface` asks it.
        assert!(kept.choose(1));
        assert!(documents.follow(&kept, (false, 0)));
        assert_eq!(press(&mut documents), DocumentAsk::Choose(0));
    }

    /// The last tab closed, the welcome starts afresh on the scenes but keeps what is kept of it:
    /// its recent documents folded, how far its tiles scroll.
    #[test]
    fn the_welcome_left_by_the_last_tab_keeps_its_folds_and_its_scroll() {
        let mut documents = Documents::new();
        let mut kept = documents.as_kept();
        assert!(kept.close(0));
        assert!(documents.follow(&kept, (true, 120)));
        assert_eq!(documents.shown(), None, "the welcome");
        let start = documents.start;
        assert_eq!((start.recent_folded, start.offset), (true, 120));
        assert_eq!(start.kind, LibraryView::scenes().kind, "on the scenes");
        assert!(!documents.follow(&kept, (true, 120)), "nothing moved");
    }

    #[test]
    fn closing_a_tab_chooses_its_neighbour_and_the_last_shows_the_welcome() {
        let mut documents = Documents::new();
        assert!(documents.scene_shown());
        documents.open_document(2);
        documents.open_document(4);
        assert_eq!(documents.shown(), Some(4));
        // Opened again: its tab is chosen, not a second one made.
        documents.open_document(2);
        assert_eq!((documents.count(), documents.shown()), (3, Some(2)));
        documents.close(1);
        assert_eq!(documents.shown(), Some(4));
        documents.close(1);
        assert!(documents.scene_shown());
        documents.close(0);
        assert_eq!((documents.count(), documents.shown()), (0, None));
        // Past the documents of the project and the calibrator, nothing opens.
        documents.open_document(CALIBRATOR_DOCUMENT + 1);
        assert_eq!(documents.count(), 0);
    }
}

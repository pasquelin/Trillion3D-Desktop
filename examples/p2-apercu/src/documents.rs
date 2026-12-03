//! The documents of the centre (`docs/references/trillion3d-interface.md` §4.8, §7.3): a tab per
//! document open, the one chosen shown under the band. The scene shows the view; another kind
//! shows its editor, an empty state while the engine edits none. With none open, the welcome, as
//! the web editor's: the library of templates under a title that says what to do, opened on the
//! scenes; and, over it, the recent documents of the project in tiles, with the button of a new
//! document (the web editor's welcome has no recent documents yet).
//!
//! The documents are those of example of the project (`sample_data::DOCUMENTS`): the engine opens
//! no file yet.

use crate::canvas::Canvas;
use crate::labels::{Label, Language};
use crate::sample_data::{DOCUMENT_COUNT, DOCUMENTS, NEW_KINDS};
use crate::text::{Style, Text};
use crate::theme;
use crate::ui::{Hit, LibraryPlace, LibraryView, Paint, Rect};
use crate::widgets::{
    self, Button, ButtonKind, ButtonState, EmptyState, Event, Intent, Look, PanelHead, Rule,
    Surface, Tab, TabIntent, TabKind, TabStrip, TileIntent, TileLay, TileSpec, Tiles,
};

/// The place of the scene the view shows among the documents of example.
pub(crate) const SCENE: usize = 0;

/// What the documents ask of the editor after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocumentAsk {
    /// Nothing seen changed.
    None,
    /// What they show changed: drawn again.
    Changed,
    /// The window of a new document is to open.
    NewDocument,
}

/// Where the welcome laid its parts when last drawn, in pixels of the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct HomeLay {
    /// The button of a new document.
    button: widgets::Rect,
    /// The tiles of the recent documents, and their side.
    tiles: widgets::Rect,
    side: i64,
}

/// The documents open, the one chosen, the band of their tabs and the welcome.
#[derive(Debug)]
pub(crate) struct Documents {
    /// The documents open, by their places in [`DOCUMENTS`], in the order of their tabs.
    open: Vec<usize>,
    /// The tab chosen.
    chosen: usize,
    /// The band of the tabs.
    strip: TabStrip,
    /// The tiles of the recent documents of the welcome, and its button of a new document.
    recent: Tiles,
    new: ButtonState,
    /// Where the welcome lies, as last drawn.
    home: HomeLay,
    /// What the library of the welcome looks at: on the scenes again each time the centre empties.
    pub(crate) start: LibraryView,
}

impl Documents {
    /// The scene open and chosen, as at the start.
    pub(crate) fn new() -> Self {
        let mut open = Vec::with_capacity(DOCUMENT_COUNT);
        open.push(SCENE);
        Self {
            open,
            chosen: 0,
            strip: TabStrip::default(),
            recent: Tiles::default(),
            new: ButtonState::AT_REST,
            home: HomeLay::default(),
            start: LibraryView::scenes(),
        }
    }

    /// The recent document under the pointer in the welcome, as last drawn, where its tile lies
    /// and the name of its kind in `language`: what its bubble says.
    pub(crate) fn recent_tip(
        &self,
        setup: (&Text, &Look),
        language: Language,
    ) -> Option<(widgets::Rect, &'static str)> {
        if !self.open.is_empty() {
            return None;
        }
        let document = self.recent.hovered()?;
        let (kind, _) = DOCUMENTS.get(document)?;
        let tile = self.recent_place(setup, document);
        Some((tile, NEW_KINDS[*kind].name.text(language)))
    }

    /// The document shown, by its place in [`DOCUMENTS`]; none: the welcome.
    pub(crate) fn shown(&self) -> Option<usize> {
        self.open.get(self.chosen).copied()
    }

    /// Whether the scene is the document shown: the view shows it.
    pub(crate) fn scene_shown(&self) -> bool {
        self.shown() == Some(SCENE)
    }

    /// What the pointer looks like over `point` of the band of the tabs at `band`, as the band
    /// says.
    pub(crate) fn cursor_at(
        &self,
        setup: (&Text, &Look),
        band: widgets::Rect,
        point: (f32, f32),
    ) -> widgets::Cursor {
        let (tabs, count) = self.tabs();
        self.strip
            .cursor_at(setup, band, (&tabs[..count], self.chosen), point)
    }

    /// The count of the documents open.
    pub(crate) fn count(&self) -> usize {
        self.open.len()
    }

    /// Opens the document of place `document` in [`DOCUMENTS`], or chooses its tab if it is open.
    pub(crate) fn open_document(&mut self, document: usize) {
        if document >= DOCUMENT_COUNT {
            return;
        }
        match self.open.iter().position(|open| *open == document) {
            Some(tab) => self.chosen = tab,
            None => {
                self.open.push(document);
                self.chosen = self.open.len() - 1;
            }
        }
    }

    /// Closes the tab `tab`: the one after it is chosen in its place, else the one before.
    fn close(&mut self, tab: usize) {
        if tab >= self.open.len() {
            return;
        }
        self.open.remove(tab);
        if self.chosen > tab {
            self.chosen -= 1;
        }
        self.chosen = self.chosen.min(self.open.len().saturating_sub(1));
        self.recent.chosen = None;
        if self.open.is_empty() {
            self.start = LibraryView::scenes();
        }
    }

    /// The tabs of the documents open, the first `count` of them. No allocation.
    fn tabs(&self) -> ([Tab<'static>; DOCUMENT_COUNT], usize) {
        let mut tabs = [Tab {
            label: "",
            icon: None,
            unsaved: false,
            closable: true,
        }; DOCUMENT_COUNT];
        for (tab, document) in tabs.iter_mut().zip(&self.open) {
            let (kind, name) = DOCUMENTS[*document];
            tab.label = name;
            tab.icon = Some(NEW_KINDS[kind].icon);
        }
        (tabs, self.open.len())
    }

    /// Takes `event` for the band of the tabs at `band`: a tab chosen, a tab closed.
    pub(crate) fn event_band(
        &mut self,
        event: Event<'_>,
        setup: (&Text, &Look),
        band: widgets::Rect,
    ) -> DocumentAsk {
        let (tabs, count) = self.tabs();
        let before = (self.strip, self.chosen);
        match self
            .strip
            .event(event, setup, band, (&tabs[..count], self.chosen))
        {
            TabIntent::Choose(tab) if tab < count => self.chosen = tab,
            TabIntent::Close(tab) => self.close(tab),
            // The menu of a tab is the system's, which the editor has not yet.
            _ => {}
        }
        if (self.strip, self.chosen) == before && self.open.len() == count {
            DocumentAsk::None
        } else {
            DocumentAsk::Changed
        }
    }

    /// Where the button that closes the tab shown lies in the band at `band`, as the band lays it.
    pub(crate) fn close_place(
        &self,
        setup: (&Text, &Look),
        band: widgets::Rect,
    ) -> Option<widgets::Rect> {
        let (tabs, count) = self.tabs();
        TabStrip::tab_rect(setup, band, (&tabs[..count], self.chosen), self.chosen)?.1
    }

    /// The menu of the overflow of the band: what the window gives the clock to, and the pointer
    /// over its surface.
    pub(crate) fn menu_mut(&mut self) -> &mut widgets::MenuButton {
        self.strip.menu_mut()
    }

    /// What the menu of the overflow of the band opens over the content, if open.
    pub(crate) fn surface(&self, setup: (&Text, &Look)) -> Option<Surface> {
        let (tabs, count) = self.tabs();
        self.strip.surface(setup, (&tabs[..count], self.chosen))
    }

    /// Takes `event`, in the pixels of the surface of the overflow (`size` large).
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        size: (i64, i64),
    ) -> DocumentAsk {
        let (tabs, count) = self.tabs();
        match self
            .strip
            .event_surface(event, look, (&tabs[..count], self.chosen), size)
        {
            TabIntent::Choose(tab) if tab < count => {
                self.chosen = tab;
                DocumentAsk::Changed
            }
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
            .surface_cursor(look, (&tabs[..count], self.chosen), at)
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
            .draw_surface(canvas, setup, (&tabs[..count], self.chosen), size);
    }

    /// Takes `event` for the welcome, as last drawn: a recent document opened (pressed twice, or
    /// chosen then Enter), the button of a new document pressed.
    pub(crate) fn event_home(&mut self, event: Event<'_>, setup: (&Text, &Look)) -> DocumentAsk {
        if !self.open.is_empty() {
            return DocumentAsk::None;
        }
        let home = self.home;
        let before = (self.recent, self.new);
        if !matches!(event, Event::Key(..)) && self.new.event(event, home.button) == Intent::Pressed
        {
            return DocumentAsk::NewDocument;
        }
        let lay = (TileLay::Grid(home.side), DOCUMENT_COUNT);
        if let TileIntent::Open(document) = self.recent.event(event, setup, (home.tiles, 0), lay) {
            self.open_document(document);
            return DocumentAsk::Changed;
        }
        if (self.recent, self.new) == before {
            DocumentAsk::None
        } else {
            DocumentAsk::Changed
        }
    }

    /// Where the button of a new document lies in the welcome, as last drawn.
    pub(crate) fn new_place(&self) -> widgets::Rect {
        self.home.button
    }

    /// Where the tile of the recent document `document` lies in the welcome, as last drawn.
    pub(crate) fn recent_place(&self, setup: (&Text, &Look), document: usize) -> widgets::Rect {
        let home = self.home;
        Tiles::place(
            setup.0,
            setup.1,
            (home.tiles, 0),
            TileLay::Grid(home.side),
            document,
        )
    }
}

/// Paints the documents at `document`, the view at `view` under their band (§4.8): the panel,
/// the band of the tabs, the editor of the document chosen when it is not the scene (the view is
/// the caller's); the welcome at `document` whole when none is open.
pub(crate) fn paint(paint: &mut Paint<'_>, (document, view): (Rect, Rect)) {
    paint.card(document);
    if paint.inputs.documents.open.is_empty() {
        paint.note(document, Hit::Home);
        home(paint, document);
        return;
    }
    let band = Rect::new(document.x, document.y, document.width, view.y - document.y);
    paint.note(band, Hit::Tabs);
    let look = paint.inputs.look;
    let documents = &paint.inputs.documents;
    let (tabs, count) = documents.tabs();
    documents.strip.draw(
        paint.canvas,
        paint.text,
        &look,
        (band.control(), TabKind::Documents { focused: true }),
        (&tabs[..count], documents.chosen),
    );
    if documents.scene_shown() {
        widgets::Ground::flat(paint.canvas, view.control(), theme::VIEWPORT);
        return;
    }
    let Some(shown) = documents.shown() else {
        return;
    };
    let icon = NEW_KINDS[DOCUMENTS[shown].0].icon;
    let words = paint.word(Label::EditorLater);
    paint.note_inert(view);
    EmptyState::draw(
        paint.canvas,
        paint.text,
        &look,
        view.control(),
        (icon, words, None),
    );
}

/// Paints the welcome at `rect`: under a head titled as the web editor's (« To start, pick a
/// template »), the block of the recent documents (its words and its button of a new document on
/// a line, a row of their tiles under it), a rule, and the library of templates in the rest
/// ([`crate::panels::library_browser`]), opened on the scenes.
fn home(paint: &mut Paint<'_>, rect: Rect) {
    let look = paint.inputs.look;
    let head = Rect::new(rect.x, rect.y, rect.width, PanelHead::height(&look));
    let title = paint.word(Label::LibraryStartTitle);
    PanelHead::draw_title(paint.canvas, (paint.text, &look), head.control(), title);
    let inset = paint.p(theme::INSET);
    let control = look.control;
    let (start, end) = look.panel_head_inset;
    let (left, right) = (rect.x + start, rect.right() - end);
    let block_y = head.bottom();
    let new_words = paint.word(Label::MenuNewDocument);
    let new_width = Button::width(paint.text, &look, new_words);
    let button = widgets::Rect::new(right - new_width, block_y, new_width, control);
    let recent_words = paint.word(Label::HomeRecent);
    paint.write(
        (left, block_y, control),
        Style::Block,
        theme::MUTED,
        recent_words,
        button.x - left - inset,
    );
    // One row of tiles, as high as a tile and its name.
    let side = paint.p(theme::LIBRARY_TILE);
    let row = widgets::Rect::new(left, block_y + control + inset, (right - left).max(0), 0);
    let height = Tiles::place(paint.text, &look, (row, 0), TileLay::Grid(side), 0).h;
    let tiles = widgets::Rect::new(row.x, row.y, row.w, height);
    let rule_y = tiles.bottom() + inset;
    Rule::across(paint.canvas, &look, (rect.x, rule_y), rect.width);
    let library = Rect::new(
        rect.x,
        rule_y + look.edge,
        rect.width,
        (rect.bottom() - rule_y - look.edge - inset).max(0),
    );
    crate::panels::library_browser(paint, library, (LibraryPlace::Start, ""));
    let language = paint.language;
    let specs = recent_tiles(language);
    let documents = &mut paint.inputs.documents;
    documents.home = HomeLay {
        button,
        tiles,
        side,
    };
    Button::draw(
        paint.canvas,
        paint.text,
        &look,
        button,
        (new_words, ButtonKind::Neutral),
        &documents.new,
    );
    documents.recent.draw(
        paint.canvas,
        (paint.text, &look),
        (tiles, 0),
        (TileLay::Grid(side), &specs),
        None,
    );
}

/// The tiles of the recent documents, in `language`: each the glyph and the tint of its kind, its
/// name, and the name of its kind.
fn recent_tiles(language: Language) -> [TileSpec<'static>; DOCUMENT_COUNT] {
    std::array::from_fn(|document| {
        let (kind, name) = DOCUMENTS[document];
        let kind = &NEW_KINDS[kind];
        TileSpec {
            kind: (kind.icon, kind.tint),
            title: name,
            sentence: kind.name.text(language),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::Icon;

    /// Paints the documents of `inputs` at 2 pixels a point in a centre of 1 000 by 700 points.
    fn painted(inputs: &mut crate::ui::Inputs, ui: &mut crate::ui::Ui, text: &Text) -> Canvas {
        let scale = 2.0;
        let mut canvas = Canvas::with_capacity(2400 * 1600);
        canvas.resize(2400, 1600);
        let mut painter = Paint {
            canvas: &mut canvas,
            text,
            scale,
            language: Language::French,
            ui,
            inputs,
        };
        let centre = Rect::new(100, 100, 2000, 1400);
        paint(&mut painter, (centre, centre));
        canvas
    }

    /// The column of the library lists each kind in its color, with how many templates it holds
    /// at the end of its line.
    #[test]
    fn each_kind_of_the_library_wears_its_color_and_its_count_of_templates() {
        let text = crate::widgets::test_kit::text(2.0);
        let mut ui = crate::ui::Ui::new();
        let mut inputs = crate::ui::Inputs::new();
        inputs.look = Look::chart(2.0);
        inputs.documents.close(0);
        let canvas = painted(&mut inputs, &mut ui, &text);
        let look = inputs.look;
        let Some(column) = ui.rect_of(Hit::LibraryKinds(LibraryPlace::Start)) else {
            panic!("the welcome shows the library");
        };
        let kinds = &inputs.documents.start.kinds;
        for (index, kind) in NEW_KINDS.iter().enumerate().take(3) {
            let line = kinds.line_rect(&look, column.control(), (NEW_KINDS.len(), index));
            let pixels = |(from, to): (i64, i64)| {
                (from..to)
                    .flat_map(|x| (line.y..line.bottom()).map(move |y| (x, y)))
                    .filter_map(|(x, y)| canvas.pixel(x, y))
                    .collect::<Vec<_>>()
            };
            let glyph = pixels((line.x, line.x + line.w / 4));
            assert!(
                glyph.contains(&kind.tint),
                "the glyph of line {index} in its color"
            );
            let written = widgets::Small::of(kind.templates.len());
            let end = line.right() - look.field_padding;
            let width = text.width(Style::Figures, written.as_str());
            let ground = canvas.pixel(line.right() - 1, line.y + line.h / 2);
            let count = pixels((end - width, end));
            assert!(
                count.iter().any(|pixel| Some(*pixel) != ground),
                "the count of line {index} at its end"
            );
            assert!(
                pixels((end - width - look.gap, end - width))
                    .iter()
                    .all(|pixel| Some(*pixel) == ground),
                "nothing between the name of line {index} and its count"
            );
        }
    }

    #[test]
    fn the_welcome_is_the_library_opened_on_the_scenes_under_its_title_the_recent_documents_over_it()
     {
        assert_eq!(
            Label::LibraryStartTitle.text(Language::French),
            "Pour commencer, choisissez un modèle"
        );
        let text = crate::widgets::test_kit::text(2.0);
        let mut ui = crate::ui::Ui::new();
        let mut inputs = crate::ui::Inputs::new();
        inputs.look = Look::chart(2.0);
        inputs.documents.close(0);
        painted(&mut inputs, &mut ui, &text);
        let (Some(kinds), Some(tiles)) = (
            ui.rect_of(Hit::LibraryKinds(LibraryPlace::Start)),
            ui.rect_of(Hit::LibraryTiles(LibraryPlace::Start)),
        ) else {
            panic!("the welcome shows the library");
        };
        // The recent documents over it, a row of tiles.
        let recent = inputs.documents.home.tiles;
        assert!(recent.h > 0 && recent.bottom() < kinds.y && recent.bottom() < tiles.y);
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

    #[test]
    fn the_bubble_of_a_recent_document_says_its_kind() {
        let text = crate::widgets::test_kit::text(2.0);
        let mut ui = crate::ui::Ui::new();
        let mut inputs = crate::ui::Inputs::new();
        inputs.look = Look::chart(2.0);
        inputs.documents.close(0);
        painted(&mut inputs, &mut ui, &text);
        let look = inputs.look;
        let setup = (&text, &look);
        assert_eq!(inputs.documents.recent_tip(setup, Language::French), None);
        let stone = inputs.documents.recent_place(setup, 1);
        let middle = (
            (stone.x + stone.w / 2) as f32,
            (stone.y + stone.h / 2) as f32,
        );
        let moved = Event::Move(middle, widgets::Mods::default());
        let _ = inputs.documents.event_home(moved, setup);
        assert_eq!(
            inputs.documents.recent_tip(setup, Language::French),
            Some((stone, "Matière"))
        );
    }

    #[test]
    fn a_recent_document_wears_the_glyph_and_the_tint_of_its_kind_as_the_web_editor_inks_them() {
        let french = Language::French;
        let tiles = recent_tiles(french);
        let seen = tiles
            .iter()
            .map(|tile| (tile.title, tile.kind, tile.sentence))
            .collect::<Vec<_>>();
        assert_eq!(
            seen,
            [
                ("Main", (Icon::Scene, theme::TINT_SCENE), "Scène"),
                ("Stone", (Icon::Hexagon, theme::TINT_MATERIAL), "Matière"),
                ("Player", (Icon::Code, theme::TINT_CODE), "Script"),
                (
                    "Title menu",
                    (Icon::GridView, theme::TINT_INTERFACE),
                    "Interface"
                ),
                ("Opening", (Icon::Play, theme::TINT_SEQUENCE), "Séquence"),
                ("Dusk", (Icon::Cloud, theme::TINT_SKY), "Ciel"),
                ("Logo", (Icon::Picture, theme::TINT_IMAGE), "Image"),
            ]
        );
    }

    /// A tab chosen is drawn again even when the band itself did not change: pressed again while
    /// a first press on it was never released on the band (the pointer let go out of the window),
    /// after the menu of the overflow chose another tab.
    #[test]
    fn a_tab_chosen_is_drawn_again_even_when_its_band_did_not_change() {
        let text = crate::widgets::test_kit::text(2.0);
        let look = Look::chart(2.0);
        let setup = (&text, &look);
        let band = widgets::Rect::new(0, 0, 2000, look.control);
        let mut documents = Documents::new();
        documents.open_document(2);
        let (tabs, count) = documents.tabs();
        let Some((tab, _)) = TabStrip::tab_rect(setup, band, (&tabs[..count], 1), 0) else {
            panic!("the tab of the scene laid");
        };
        let middle = ((tab.x + tab.w / 2) as f32, (tab.y + tab.h / 2) as f32);
        let down = Event::Down(middle, widgets::Mods::default());
        let press = |documents: &mut Documents| documents.event_band(down, setup, band);
        assert_eq!(press(&mut documents), DocumentAsk::Changed);
        assert!(documents.scene_shown());
        // The menu of the overflow chooses the other tab, as `event_surface` does.
        documents.chosen = 1;
        assert_eq!(press(&mut documents), DocumentAsk::Changed);
        assert!(documents.scene_shown());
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
        documents.open_document(DOCUMENT_COUNT);
        assert_eq!(documents.count(), 0);
    }
}

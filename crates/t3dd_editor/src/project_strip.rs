//! The band of the tabs of the projects open in the window, in its header
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! the tabs of the documents ([`TabStrip`]), one a project, shown once two are open. What it shows
//! is a copy of [`crate::tabs::ProjectTabs`]; what it means is played by the commands.

use std::path::{Path, PathBuf};

use t3dd_controls::canvas::Canvas;
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{self, Event, Look, Rect, Surface, Tab, TabIntent, TabStrip};

use crate::command::commands::same_folder;

/// What the band means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StripAsk {
    /// Nothing seen changed.
    None,
    /// What it shows changed: drawn again.
    Changed,
    /// The project of this tab is shown.
    Show(usize),
    /// The project of this tab closes.
    Close(usize),
}

/// The band of the tabs of the projects.
#[derive(Debug, Default)]
pub(crate) struct ProjectStrip {
    /// The name of each project, and whether it has changes not saved.
    projects: Vec<(String, bool)>,
    /// The tab of the project shown.
    chosen: usize,
    strip: TabStrip,
}

impl ProjectStrip {
    /// Shows the projects of `folders`, that of `shown` in front, those `unsaved` marked. Whether
    /// what is shown changed.
    pub(crate) fn follow(
        &mut self,
        (folders, shown): (&[PathBuf], &Path),
        unsaved: impl Fn(&Path) -> bool,
    ) -> bool {
        let same = self.projects.len() == folders.len()
            && self
                .projects
                .iter()
                .zip(folders)
                .all(|((name, mark), folder)| {
                    *mark == unsaved(folder)
                        && folder.file_name().is_some_and(|last| last == name.as_str())
                })
            && folders
                .get(self.chosen)
                .is_none_or(|chosen| same_folder(chosen, shown));
        if same {
            return false;
        }
        let named = |folder: &PathBuf| {
            let name = crate::panels::Project::named(folder).name;
            (name, unsaved(folder))
        };
        self.projects = folders.iter().map(named).collect();
        let at = folders.iter().position(|folder| same_folder(folder, shown));
        self.chosen = at.unwrap_or_default();
        true
    }

    /// Whether there are tabs to show.
    pub(crate) fn shown(&self) -> bool {
        !self.projects.is_empty()
    }

    fn tabs(&self) -> Vec<Tab<'_>> {
        self.projects
            .iter()
            .map(|(name, unsaved)| Tab {
                label: name,
                icon: Some(Icon::Folder),
                unsaved: *unsaved,
                closable: true,
            })
            .collect()
    }

    /// What `intent` of the band asks, `before` the band as it was.
    fn ask(&self, intent: TabIntent, before: TabStrip) -> StripAsk {
        match intent {
            TabIntent::Choose(tab) if tab != self.chosen => StripAsk::Show(tab),
            TabIntent::Close(tab) => StripAsk::Close(tab),
            _ if self.strip == before => StripAsk::None,
            _ => StripAsk::Changed,
        }
    }

    /// Takes `event` for the band at `band`.
    pub(crate) fn event_band(
        &mut self,
        event: Event<'_>,
        setup: (&Text, &Look),
        band: Rect,
    ) -> StripAsk {
        let before = self.strip;
        let mut strip = self.strip;
        let intent = strip.event(event, setup, band, (&self.tabs(), self.chosen));
        self.strip = strip;
        self.ask(intent, before)
    }

    /// Takes `event`, in the pixels of the surface of the overflow (`size` large).
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        size: (i64, i64),
    ) -> StripAsk {
        let before = self.strip;
        let mut strip = self.strip;
        let intent = strip.event_surface(event, look, (&self.tabs(), self.chosen), size);
        self.strip = strip;
        self.ask(intent, before)
    }

    /// What the pointer looks like over `point` of the band at `band`.
    pub(crate) fn cursor_at(
        &self,
        setup: (&Text, &Look),
        band: Rect,
        point: (f32, f32),
    ) -> widgets::Cursor {
        let shown = (&self.tabs()[..], self.chosen);
        self.strip.cursor_at(setup, band, shown, point)
    }

    /// The menu of the overflow of the band.
    pub(crate) fn menu_mut(&mut self) -> &mut widgets::MenuButton {
        self.strip.menu_mut()
    }

    /// What the menu of the overflow opens over the content, if open.
    pub(crate) fn surface(&self, setup: (&Text, &Look)) -> Option<Surface> {
        if !self.shown() {
            return None;
        }
        self.strip.surface(setup, (&self.tabs(), self.chosen))
    }

    /// What the pointer looks like at `at` of the surface of the overflow.
    pub(crate) fn surface_cursor(
        &self,
        look: &Look,
        at: ((i64, i64), (f32, f32)),
    ) -> widgets::Cursor {
        self.strip
            .surface_cursor(look, (&self.tabs(), self.chosen), at)
    }

    /// Draws the surface of the overflow at (0, 0) of `canvas`, `size` large.
    pub(crate) fn draw_surface(
        &self,
        canvas: &mut Canvas,
        setup: (&Text, &Look),
        size: (i64, i64),
    ) {
        self.strip
            .draw_surface(canvas, setup, (&self.tabs(), self.chosen), size);
    }

    /// Draws the band at `band` of `canvas`.
    pub(crate) fn draw(&self, canvas: &mut Canvas, (text, look): (&Text, &Look), band: Rect) {
        let shown = (&self.tabs()[..], self.chosen);
        self.strip.draw(canvas, text, look, (band, true), shown);
    }

    /// Where the tab `tab` lies in the band at `band`, and its button that closes it.
    #[cfg(test)]
    pub(crate) fn tab_rect(
        &self,
        setup: (&Text, &Look),
        band: Rect,
        tab: usize,
    ) -> Option<(Rect, Option<Rect>)> {
        TabStrip::tab_rect(setup, band, (&self.tabs(), self.chosen), tab)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_kit::{OpeningFrame, look, text};
    use crate::ui::Hit;
    use t3dd_controls::widgets::Mods;

    const FOLDERS: [&str; 3] = ["/work/Castle", "/work/Forest", "/work/Harbour"];

    /// The band of the projects of `FOLDERS`, the second shown, the first with changes not saved.
    fn strip() -> ProjectStrip {
        let folders = FOLDERS.map(PathBuf::from);
        let mut strip = ProjectStrip::default();
        let unsaved = |folder: &Path| folder == Path::new(FOLDERS[0]);
        assert!(strip.follow((&folders, Path::new(FOLDERS[1])), unsaved));
        assert!(
            !strip.follow((&folders, Path::new(FOLDERS[1])), unsaved),
            "at rest"
        );
        strip
    }

    /// A press and a release at the middle of `rect`.
    fn click(strip: &mut ProjectStrip, band: Rect, rect: Rect) -> StripAsk {
        let (text, look) = (text(1.0), look(1.0));
        let (x, y) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
        let at = (x as f32, y as f32);
        let setup = (&text, &look);
        let played = [
            Event::Move(at, Mods::default()),
            Event::Down(at, Mods::default()),
            Event::Up(at, Mods::default()),
        ]
        .map(|event| strip.event_band(event, setup, band));
        let does = |ask: &StripAsk| matches!(ask, StripAsk::Show(_) | StripAsk::Close(_));
        let asked: Vec<StripAsk> = played.into_iter().filter(does).collect();
        assert!(asked.len() <= 1, "once: {asked:?}");
        asked.first().copied().unwrap_or(StripAsk::None)
    }

    /// A click on a tab shows its project, its button closes it, that of the project shown does
    /// nothing; the changes not saved are marked. Faults posed: the tab chosen shown again → its
    /// engine started for nothing; the button of a tab that shows it.
    #[test]
    fn a_tab_shows_its_project_and_its_button_closes_it() {
        let (text, look) = (text(1.0), look(1.0));
        let band = Rect::new(0, 0, 900, look.control);
        let mut strip = strip();
        let place = |strip: &ProjectStrip, tab| {
            strip
                .tab_rect((&text, &look), band, tab)
                .unwrap_or_default()
        };
        let (first, _) = place(&strip, 0);
        assert_eq!(click(&mut strip, band, first), StripAsk::Show(0));
        let (_, close) = place(&strip, 2);
        let close = close.unwrap_or_default();
        assert_eq!(click(&mut strip, band, close), StripAsk::Close(2));
        let (shown, _) = place(&strip, 1);
        assert_eq!(click(&mut strip, band, shown), StripAsk::None);
        let marked: Vec<bool> = strip.tabs().iter().map(|tab| tab.unsaved).collect();
        assert_eq!(marked, [true, false, false]);
    }

    /// The header shows the band once two projects are open, clear of the buttons of the window and
    /// within its first half; one project alone has none. Fault posed: the band always there → an
    /// empty target over the header.
    #[test]
    fn the_header_shows_the_tabs_of_the_projects_once_two_are_open() {
        for (scale, tabs) in [(1.0, false), (1.0, true), (2.0, true)] {
            let mut frame = OpeningFrame::new(scale);
            if tabs {
                frame.inputs.project_tabs = strip();
            }
            let zones = frame.zones;
            let (mut paint, state) = frame.paint();
            let _place = crate::shell::header(&mut paint, zones.header, &state);
            let band = paint.ui.rect_of(Hit::ProjectTabs);
            assert_eq!(band.is_some(), tabs);
            let Some(band) = band else { continue };
            let room = paint.inputs.look.window_title_room;
            assert!(band.x >= room && band.w > 0, "{band:?}");
            assert!(band.right() <= zones.header.w / 2, "{band:?}");
        }
    }
}

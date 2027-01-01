//! The projects open in the tabs of one window
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! one alone has an engine, the one shown; the others keep here, in memory, what a person finds
//! again when she comes back: their scene and its changes not saved, the edits to undo, the choice,
//! the camera, the documents open and the panels. The change of engine is that of any other change of
//! project ([`crate::app`]): this swaps what is shown, whole or not at all.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::command::commands::same_folder;
use crate::history::History;
use crate::session::{Editor, EditorPlace, Session};
use crate::swarm::{GivenNames, Swarm};

/// Where the editor stood in a project: what comes back with its tab.
pub(crate) struct Place {
    pub(crate) swarm: Swarm,
    pub(crate) names: GivenNames,
    pub(crate) editor: EditorPlace,
    /// Whether the person agreed to lose its changes, the editor quitting.
    agreed: bool,
}

impl std::fmt::Debug for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Place")
            .field("entities", &self.swarm.entities())
            .field("unsaved", &self.unsaved())
            .finish_non_exhaustive()
    }
}

impl Place {
    /// The place of a project never opened in this window: the scene of example.
    fn fresh(session: &Session, rate_hz: u32) -> Result<Self, String> {
        Ok(Self {
            swarm: Swarm::new(0, Some(rate_hz))?,
            names: GivenNames::default(),
            editor: session.editor.fresh_place(),
            agreed: false,
        })
    }

    /// Whether the person agreed to lose its changes, the editor quitting.
    pub(crate) fn agreed(&self) -> bool {
        self.agreed
    }

    /// Whether its scene has changes no file holds.
    pub(crate) fn unsaved(&self) -> bool {
        self.editor.history.unsaved()
    }
}

/// Fixed (format): the bits left out of what names the changes not saved, whose number a confirmation
/// says: with one more, it stays an integer that JSON keeps exact.
const STATE_BITS_LEFT: u32 = u64::BITS - f64::MANTISSA_DIGITS + 1;

/// What names the changes not saved of `editor`, those of its tabs not shown comprised
/// ([`ProjectTabs::unsaved_state`]).
pub(crate) fn unsaved_state(editor: &Editor) -> Option<u64> {
    let shown = (editor.scene.project.as_path(), &editor.history);
    editor.tabs.unsaved_state(shown)
}

/// The projects open in tabs, that shown comprised.
#[derive(Debug, Default)]
pub(crate) struct ProjectTabs {
    /// Their folders, in the order of the tabs; empty until a second one opens.
    order: Vec<PathBuf>,
    /// Those not shown, each with where the editor stood in it.
    parked: Vec<(PathBuf, Place)>,
    /// Whether the change of project under way keeps the one shown in its tab.
    parks: bool,
    /// Whether the change under way closes the tab shown.
    closes: bool,
    /// Whether the project shown came back from its tab, until its engine serves: its scene is not
    /// that of a project just opened.
    returned: bool,
    /// The places closed, which the window ends off the images.
    left: Vec<Place>,
}

impl ProjectTabs {
    /// The change asked keeps the project shown in its tab (`parks`), or closes its tab (`closes`).
    pub(crate) fn asked(&mut self, parks: bool, closes: bool) {
        (self.parks, self.closes) = (parks, closes);
    }

    /// Whether the change under way keeps the project shown.
    pub(crate) fn parks(&self) -> bool {
        self.parks
    }

    /// Whether the change under way closes the tab shown.
    pub(crate) fn closes(&self) -> bool {
        self.closes
    }

    /// Whether the project shown came back from its tab, its engine not serving yet.
    pub(crate) fn returned(&self) -> bool {
        self.returned
    }

    /// The engine of the project shown serves: whether the project came back from its tab.
    pub(crate) fn settled(&mut self) -> bool {
        std::mem::take(&mut self.returned)
    }

    /// Where the project of `folder` is among those not shown.
    fn at(&self, folder: &Path) -> Option<usize> {
        // As written first, for what asks it at each turn: no memory is taken.
        let written = self.parked.iter().position(|(known, _)| known == folder);
        let same = |(known, _): &(PathBuf, Place)| same_folder(known, folder);
        written.or_else(|| self.parked.iter().position(same))
    }

    /// Where the editor stood in the project of `folder`, open in a tab not shown.
    pub(crate) fn place(&self, folder: &Path) -> Option<&Place> {
        self.at(folder).map(|at| &self.parked[at].1)
    }

    /// The project not shown whose folder holds `file`.
    pub(crate) fn holding(&self, file: &Path) -> Option<&Path> {
        self.parked
            .iter()
            .map(|(folder, _)| folder.as_path())
            .find(|folder| file.starts_with(folder))
    }

    /// The folders of the tabs, in their order; none while one project alone is open.
    pub(crate) fn folders(&self) -> &[PathBuf] {
        &self.order
    }

    /// The first project not shown whose changes nobody agreed to lose.
    pub(crate) fn unsaved(&self) -> Option<(&Path, &Place)> {
        self.parked
            .iter()
            .find(|(_, place)| place.unsaved() && !place.agreed)
            .map(|(folder, place)| (folder.as_path(), place))
    }

    /// What names the changes not saved of every project open, that shown, `shown`, comprised:
    /// another number for another state, another project shown comprised; none when they have none.
    fn unsaved_state(&self, shown: (&Path, &History)) -> Option<u64> {
        let state = |folder: &Path, history: &History, shows: bool| {
            let point = history.unsaved_point()?.number();
            let mut state = std::hash::DefaultHasher::new();
            (folder, point, shows).hash(&mut state);
            Some(state.finish())
        };
        let parked = self
            .parked
            .iter()
            .filter_map(|(folder, place)| state(folder, &place.editor.history, false));
        // Whatever the order they were left in: the sum of what each says.
        parked
            .chain(state(shown.0, shown.1, true))
            .reduce(u64::wrapping_add)
            .map(|sum| sum >> STATE_BITS_LEFT)
    }

    /// The person agrees to lose the changes of the project of `folder` as the editor quits, or
    /// (`agreed` false) she no longer does, the editor staying open.
    pub(crate) fn agree(&mut self, folder: &Path, agreed: bool) {
        if let Some(at) = self.at(folder) {
            self.parked[at].1.agreed = agreed;
        }
    }

    /// The editor stays open: what was agreed to be lost is kept.
    pub(crate) fn keep_all(&mut self) {
        for (_, place) in &mut self.parked {
            place.agreed = false;
        }
    }

    /// The tab beside that of `shown`: the next one, `back` the one before, around the ends.
    pub(crate) fn beside(&self, shown: &Path, back: bool) -> Option<&Path> {
        let at = self.order.iter().position(|one| same_folder(one, shown))?;
        let count = self.order.len();
        let step = if back { count - 1 } else { 1 };
        let beside = &self.order[(at + step) % count];
        (!same_folder(beside, shown)).then_some(beside.as_path())
    }

    /// The tab that takes the place of `shown` as it closes: the next one, or the one before at the
    /// end.
    pub(crate) fn neighbour(&self, shown: &Path) -> Option<&Path> {
        let last = self.order.last().is_some_and(|one| same_folder(one, shown));
        self.beside(shown, last)
    }

    /// Closes the tab of `folder`, not shown: whether there was one.
    pub(crate) fn close(&mut self, folder: &Path) -> bool {
        let Some(at) = self.at(folder) else {
            return false;
        };
        let (_, place) = self.parked.remove(at);
        self.left.push(place);
        self.forget(folder);
        true
    }

    /// Takes the places closed, for the window to end them.
    pub(crate) fn take_left(&mut self) -> Vec<Place> {
        std::mem::take(&mut self.left)
    }

    /// The places of the projects not shown, for the rescue copies written while the person works.
    pub(crate) fn parked_mut(&mut self) -> impl Iterator<Item = &mut Place> {
        self.parked.iter_mut().map(|(_, place)| place)
    }

    /// The projects not shown, for the rescue of their changes as the editor ends.
    pub(crate) fn take_parked(&mut self) -> Vec<(PathBuf, Place)> {
        std::mem::take(&mut self.parked)
    }

    /// `folder` leaves the tabs; one alone left, there is no tab to show.
    fn forget(&mut self, folder: &Path) {
        self.order.retain(|one| !same_folder(one, folder));
        if self.order.len() == 1 {
            self.order.clear();
        }
    }

    /// `next` is shown, `shown` kept beside it or not.
    fn follow(&mut self, (shown, keeps): (&Path, bool), next: &Path) {
        if self.order.is_empty() && !shown.as_os_str().is_empty() {
            self.order.push(shown.to_path_buf());
        }
        if !self.order.iter().any(|one| same_folder(one, next)) {
            let at = self.order.iter().position(|one| same_folder(one, shown));
            let after = at.map_or(self.order.len(), |at| at + 1);
            self.order.insert(after, next.to_path_buf());
        }
        if !keeps && !same_folder(shown, next) {
            self.order.retain(|one| !same_folder(one, shown));
        }
        if self.order.len() == 1 {
            self.order.clear();
        }
    }
}

/// The project of `next` takes the place of the one `session` shows, for the change under way: the
/// one shown kept in its tab when the change says so, `next` back as it was left when it has a tab.
/// Whether the scene shown is now that of `next`; when not, nothing but the tabs changed, and the
/// scene of the project before is still to close. `Err`, nothing changed: a world could not be made.
pub(crate) fn change_to(session: &mut Session, next: &Path, rate_hz: u32) -> Result<bool, String> {
    let editor = &mut session.editor;
    let shown = editor.scene.project.clone();
    let open = !editor.change.closed() && !shown.as_os_str().is_empty();
    let same = same_folder(&shown, next);
    if same {
        editor.tabs.asked(false, false);
        // Its engine did not start: what came back with its tab stays.
        return Ok(editor.tabs.returned);
    }
    let parks = open && editor.tabs.parks;
    let mut place = match editor.tabs.at(next) {
        Some(at) => {
            editor.tabs.parked[at].1.swarm.follow_rate(rate_hz)?;
            editor.tabs.returned = true;
            editor.tabs.parked.remove(at).1
        }
        None if parks => {
            let fresh = Place::fresh(session, rate_hz)?;
            session.editor.tabs.returned = false;
            fresh
        }
        None => {
            editor.tabs.returned = false;
            editor.tabs.asked(false, false);
            editor.tabs.follow((&shown, false), next);
            return Ok(false);
        }
    };
    std::mem::swap(&mut session.swarm, &mut place.swarm);
    std::mem::swap(&mut session.names, &mut place.names);
    let editor = &mut session.editor;
    editor.swap_place(&mut place.editor);
    editor.scene.in_project(next.to_path_buf());
    editor.tabs.asked(false, false);
    editor.tabs.follow((&shown, parks), next);
    if parks {
        place.agreed = false;
        editor.tabs.parked.push((shown, place));
    } else {
        editor.tabs.left.push(place);
    }
    Ok(true)
}

#[cfg(test)]
mod tests;

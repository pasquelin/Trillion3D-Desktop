//! The session of the editor and its host of commands: what every command reads and writes (the
//! world of the scene, the state of the editor) and the engine's registry of commands
//! (`t3dd_command`) that plays them. The window is a client of the registry: a key, a button, a
//! row of a menu or a gesture of the mouse calls a command by its name (`Host::play`, its
//! arguments lent); the command is applied at the boundary of the next image (`Host::boundary`),
//! on the session; its answer comes back in an envelope the log of the window reads
//! (`Host::answer`), then gives back (`Host::give_back`).

use std::any::{Any, TypeId};
use std::num::NonZeroU32;
use std::sync::Arc;

use t3dd_base::{
    HostKind, HostProfile, HostSet, KnownModule, ModuleName, SessionSeed, TickIndex, TrackId,
};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest, CallTicket, Capabilities,
    CommandSettingsValues, Envelope, Grants, HostFacts, LocalSource, NoDocuments, OpenDocuments,
    PlayLimits, PlayerTable, Registry, RegistryBuilder, ShippedOutput, TrackCommands, WorldAccess,
    WorldRead,
};
use t3dd_ecs::EntityHandle;
use t3dd_engine::ProgramStep;
use t3dd_reflect::Reflect;

use crate::closing::{CloseCall, CloseStep};
use crate::command;
use crate::engine_host::HeldTrack;
use crate::engine_settings::{EngineSettings, Refusal};
use crate::history::{Edit, History};
use crate::pose::{Pose, PoseWay};
use crate::sample_data::Samples;
use crate::space::Camera;
use crate::swarm::Swarm;

/// The module of the commands of the editor, as the registry knows it: the owner of the
/// reserved domain `editor` the grammar declares, so that the name is written once.
pub(crate) const MODULE: ModuleName = t3dd_command::grammar::EDITOR_MODULE;

/// The modules the registry knows: the editor's.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: MODULE,
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// Fixed (structure): the seed of the session the registry is told; the editor has none yet, this
/// names it.
const SESSION_SEED: u64 = 0x0a9e_2c00;
/// Fixed (structure): the fingerprint of the project the registry is told; the editor opens no
/// project of the engine yet, this names it.
const PROJECT_FINGERPRINT: u64 = 0x0a9e_2c01;

/// Fixed (structure): the place of the low zone among the places of the zones (left, right, low).
const LOW_PLACE: u8 = 2;

/// The memory the settings of the registry may take, in bytes, at most.
const SETTINGS_MEMORY_BYTES: u64 = 1 << 30;

/// The panels of the window, by their places in [`Editor::panels`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelId {
    /// The palette of what to place, top of the left column.
    Palette,
    /// The tree of the scene, top of the right column.
    SceneTree,
    /// The properties of what is chosen, bottom of the right column.
    Properties,
    /// The files of the project, in the low zone.
    Files,
    /// The log of the commands, at the end of the low band.
    Log,
    /// The generation by AI, in turn with the palette.
    Generation,
    /// The templates of the library, in turn with the files.
    Library,
    /// The quality of the rendering, in turn with the tree.
    Quality,
    /// The game setup of the scene, in turn with the tree.
    GameSetup,
    /// The problems of the scripts and the files, in turn with the log.
    Problems,
    /// The steps of undo, in turn with the log.
    History,
    /// The debugging of the engine, in turn with the properties.
    Debug,
}

/// Fixed (structure): the count of the panels.
pub(crate) const PANEL_COUNT: usize = PanelId::ALL.len();

/// Fixed (structure): the branches of the column of folders of the file browser that fold: the collections (0),
/// the project (1).
pub(crate) const FOLDER_BRANCHES: usize = 2;

t3dd_base::define_choice_table!(pub(crate) PanelId {
    Palette,
    SceneTree,
    Properties,
    Files,
    Log,
    Generation,
    Library,
    Quality,
    GameSetup,
    Problems,
    History,
    Debug
} read);

impl PanelId {
    /// The names of the panels on the command line, in the order of [`Self::ALL`].
    pub(crate) const NAMES: [&'static str; PANEL_COUNT] = [
        "palette",
        "scene_tree",
        "properties",
        "files",
        "log",
        "generation",
        "library",
        "quality",
        "game_setup",
        "problems",
        "history",
        "debug",
    ];

    /// The panel named `name` on the command line.
    pub(crate) fn named(name: &str) -> Option<Self> {
        by_name(&Self::NAMES, &Self::ALL, name)
    }

    /// The zone it takes at the opening, which the panels of one zone take in turn: the top of
    /// the left column, the top and the bottom of the right column, the start and the end of the
    /// low band. Where it lies now is the layout's ([`crate::layout::Layout::zone`]).
    pub(crate) const fn home(self) -> PanelZone {
        match self {
            Self::Palette | Self::Generation => PanelZone::Left,
            Self::SceneTree => PanelZone::RightTop,
            Self::Properties | Self::Quality | Self::GameSetup | Self::Debug => {
                PanelZone::RightBottom
            }
            Self::Files | Self::Library => PanelZone::LowStart,
            Self::Log | Self::Problems | Self::History => PanelZone::LowEnd,
        }
    }
}

/// The one of `all` named `name`, `names` naming each in the same order: the lookup of a
/// panel, a zone, by the name the command line gives.
fn by_name<T: Copy>(names: &[&str], all: &[T], name: &str) -> Option<T> {
    names
        .iter()
        .position(|known| *known == name)
        .and_then(|place| all.get(place).copied())
}

/// The one of place `index`, as a command or a saved layout numbers it, read back by
/// `from_rank`.
pub(crate) fn by_place<T>(from_rank: fn(usize) -> Option<T>, index: u32) -> Option<T> {
    usize::try_from(index).ok().and_then(from_rank)
}

/// The windows of the editor besides the main one and the settings, by their places in
/// [`Editor::windows`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowKind {
    /// The modules of the engine, each on or off for the project.
    Modules,
    /// What to make: a project, a scene, a material…
    NewDocument,
    /// The licences of the programs shipped with the editor.
    Licences,
    /// What the program is: its mark, its name, its version, its rights.
    About,
    /// The projects opened, those to make and to open: what shows when none is open.
    Projects,
}

/// Fixed (structure): how many windows of the editor there are besides the main one and the
/// settings.
pub(crate) const WINDOW_KINDS: usize = WindowKind::ALL.len();

t3dd_base::define_choice_table!(pub(crate) WindowKind {
    Modules,
    NewDocument,
    Licences,
    About,
    Projects
} read);

/// A zone of the frame the panels take in turn: a half of a column, or of the low band. Declared
/// in the order of [`Self::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelZone {
    /// The top of the left column.
    Left,
    /// The bottom of the left column.
    LeftBottom,
    /// The first half of the start of the low band (under the left column), nearest its left
    /// edge.
    LowStart,
    /// The second half of the start of the low band, to the right of its first.
    LowStartSecond,
    RightTop,
    RightBottom,
    /// The first half of the end of the low band (its right part), nearest its left edge.
    LowEnd,
    /// The second half of the end of the low band, to the right of its first.
    LowEndSecond,
}

/// Fixed (structure): the count of the zones.
pub(crate) const ZONE_COUNT: usize = PanelZone::ALL.len();

t3dd_base::define_choice_table!(pub(crate) PanelZone {
    Left,
    LeftBottom,
    LowStart,
    LowStartSecond,
    RightTop,
    RightBottom,
    LowEnd,
    LowEndSecond
} read);

impl PanelZone {
    /// The names of the zones in the file of the layout, in the order of [`Self::ALL`].
    pub(crate) const NAMES: [&'static str; ZONE_COUNT] = [
        "left-top",
        "left-bottom",
        "low-start",
        "low-start-second",
        "right-top",
        "right-bottom",
        "low-end",
        "low-end-second",
    ];

    /// The zone named `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        by_name(&Self::NAMES, &Self::ALL, name)
    }

    /// The part of the frame it lies in, that takes the focus as one: the left column, the right
    /// column, the low band.
    pub(crate) const fn part(self) -> u8 {
        match self {
            Self::Left | Self::LeftBottom => 0,
            Self::RightTop | Self::RightBottom => 1,
            Self::LowStart | Self::LowStartSecond | Self::LowEnd | Self::LowEndSecond => LOW_PLACE,
        }
    }

    /// Whether the right rail carries its icons (else the left one).
    pub(crate) const fn on_right(self) -> bool {
        matches!(
            self,
            Self::RightTop | Self::RightBottom | Self::LowEnd | Self::LowEndSecond
        )
    }

    /// Whether its icons lie at the foot of their rail (the low band), else at its top.
    pub(crate) const fn at_foot(self) -> bool {
        matches!(
            self,
            Self::LowStart | Self::LowStartSecond | Self::LowEnd | Self::LowEndSecond
        )
    }

    /// Whether it is the second half of its zone (below in a column, to the right in the low
    /// band).
    pub(crate) const fn second(self) -> bool {
        matches!(
            self,
            Self::LeftBottom | Self::RightBottom | Self::LowStartSecond | Self::LowEndSecond
        )
    }

    /// The other half of its zone: the two halves of a column, and of each end of the low band.
    pub(crate) const fn other_half(self) -> Self {
        match self {
            Self::Left => Self::LeftBottom,
            Self::LeftBottom => Self::Left,
            Self::RightTop => Self::RightBottom,
            Self::RightBottom => Self::RightTop,
            Self::LowStart => Self::LowStartSecond,
            Self::LowStartSecond => Self::LowStart,
            Self::LowEnd => Self::LowEndSecond,
            Self::LowEndSecond => Self::LowEnd,
        }
    }
}

/// The state of the editor, which the commands change and the window reads: what it keeps for the
/// person ([`Kept`], written in the application of a command alone), and what the loop of the
/// window follows by itself (the camera's lens and speed, the depth of the history, a world asked
/// or being made, the focus, the asks the loop takes).
#[derive(Debug)]
pub(crate) struct Editor {
    /// What the editor keeps: read by [`Self::kept`], written by [`Self::kept_mut`] alone.
    kept: Kept,
    /// Why the engine does not draw the 3D view, as the window noted it; empty while it does.
    pub(crate) view_undrawn: String,
    /// The writings no font has letters of, as the window noted them; empty while none lacks.
    pub(crate) letters_lacking: String,
    /// The camera of the view: moved by the commands; its lens follows the window and its speed
    /// the setting.
    pub(crate) camera: Camera,
    /// Whether the person walks the pointer held (`editor.camera_walk.set`): the window holds it.
    pub(crate) walking: bool,
    /// The edits that can be undone and redone.
    pub(crate) history: History,
    /// The angles last asked of an entity, in degrees, and the rotation they made: the next call of
    /// the same gesture reads there those it leaves out, which the rotation alone does not tell (120
    /// degrees about y are told as 60, with half a turn about x and z).
    pub(crate) turned: Option<(EntityHandle, t3dd_math::Quat, t3dd_math::Vec3)>,
    /// The boxes made by a command so far: the number of the next one.
    pub(crate) made: u32,
    /// The part of the frame that has the focus ([`PanelZone::part`]), if one: a panel opened
    /// gives it its part, a press in a panel too, a press in the document takes it away. The
    /// buttons of the rails of its panels open show in the accent. The focus is no action.
    pub(crate) focused: Option<u8>,
    /// The call that asked the window to close, none while it stays open.
    pub(crate) close: Option<CloseCall>,
    /// The close asked is given up (`editor.app.cancel_close`): the window forgets what it held for it.
    pub(crate) close_given_up: bool,
    /// A world of this many boxes in its swarm, asked of the window (which makes it on a thread
    /// of its own), and the one being made, if any.
    pub(crate) asked_world: Option<u64>,
    pub(crate) making: Option<u64>,
    /// The window of settings was asked again while open: it is brought to the front.
    pub(crate) settings_front: bool,
    /// The technical name of a setting `editor.setting.copy_name` copied: put on the clipboard of
    /// the system by the editor once the command is played.
    pub(crate) copied: Option<String>,
    /// The other windows asked again while open, brought to the front.
    pub(crate) windows_front: [bool; WINDOW_KINDS],
    /// What every window other than the main one shows, as last drawn, and the parts of them
    /// commands ask to play (`editor.window.get`, `editor.window.part.run`).
    pub(crate) windows_said: crate::window_said::WindowsSaid,
    /// The log is asked to be cleared: the window clears it once the answers of the boundary are
    /// written.
    pub(crate) log_cleared: bool,
    /// The most lines each place that scrolls ([`SCROLL_PLACES`]) scrolls down to, as its content
    /// was last laid (its last line at the foot of its view); no end while none is known. What
    /// the window follows, never a choice of the person: `editor.scroll.move` keeps a place
    /// within it ([`scrolled`]).
    pub(crate) scroll_ends: [f32; SCROLL_PLACES],
    /// The folders of the projects opened that the window of the projects no longer found, the last
    /// time it looked.
    pub(crate) projects_gone: Vec<String>,
    /// How the project shown runs.
    pub(crate) runs: Runs,
    /// The folder the system is asked to show in its program of the files.
    pub(crate) files_asked: Option<String>,
    /// The file of a scene out of the project a call asked to open: the person says how.
    pub(crate) outside_asked: Option<std::path::PathBuf>,
    /// The folder of the project another editor is asked to open.
    pub(crate) apart_asked: Option<String>,
    /// The project to make before its folder is read, asked with the change under way.
    pub(crate) make_asked: Option<crate::project_change::ToMake>,
    /// The folders of projects the window read, each until `editor.project.open` with `opened`
    /// takes it: the only folders that call admits. Several when a read ends before the boundary
    /// applied the call of the one before ([`Self::note_project_read`]). Noted by the window alone,
    /// never by a command.
    pub(crate) project_read: Vec<String>,
    /// What the program of each view of the calibrator does, as the window last heard it: noted
    /// by the window alone, read by `editor.calibrator.status`.
    pub(crate) calibrator_states: Vec<(u32, crate::calibrator::ViewState)>,
    /// The document of the scene the view shows: its file, what its commands asked of the window
    /// (`009-editeur`).
    pub(crate) scene: SceneDocument,
    /// The change of project asked last, where the window is in it.
    pub(crate) change: crate::project_change::ProjectChange,
    /// The rescue copies of the scenes (`009-editeur`).
    pub(crate) rescue: crate::rescue::Rescue,
    /// The projects open in the tabs of the window.
    pub(crate) tabs: crate::tabs::ProjectTabs,
    /// How many times what is kept was written (a command, a world carried over): none, nothing
    /// was written and a file may give it back ([`Self::restore_kept`]); what follows it
    /// compares this count, never what is kept ([`Self::kept_version`]).
    version: u64,
}

/// Where the editor stands in a project, beside its world and the names of its entities: what goes
/// and comes with its tab ([`crate::tabs`]).
pub(crate) struct EditorPlace {
    kept: Kept,
    camera: Camera,
    pub(crate) history: History,
    made: u32,
    pub(crate) scene: SceneDocument,
    offered: Option<crate::rescue::Offer>,
    pub(crate) restored: Option<crate::rescue::Offer>,
    pub(crate) keeping: crate::rescue::keeping::Keeping,
}

impl EditorPlace {
    /// The rescue copies it holds, taken: the one offered, and the one its scene was restored from.
    pub(crate) fn take_offers(
        &mut self,
    ) -> (Option<crate::rescue::Offer>, Option<crate::rescue::Offer>) {
        (self.offered.take(), self.restored.take())
    }
}

/// The document of the scene the view shows (`009-editeur`): the file it
/// was opened from or last saved to, and what its commands asked of the window, which reads and
/// writes the files off the images. Written by the commands, and by the window once a file is
/// read or written.
#[derive(Debug)]
pub(crate) struct SceneDocument {
    /// The file of the scene, none for the scene of example (it has none until saved).
    pub(crate) file: Option<std::path::PathBuf>,
    /// The name the scene shows: its file's, without the end of a scene; the example's without one.
    pub(crate) name: String,
    /// Its file in words, as the status bar, its properties and a bubble write it: its path in the
    /// project when it lies there, else whole; the example's file without one. Written when the
    /// file or the project changes, never at an image.
    pub(crate) file_words: String,
    /// The folder of the project, as the window last read it: a path a command gives that is not
    /// absolute is read in it.
    pub(crate) project: std::path::PathBuf,
    /// A file out of the project the person agreed to open alone: it alone is read and saved there.
    pub(crate) alone: Option<std::path::PathBuf>,
    /// The opening asked of the window and not yet given to it: the file (none: the scene of
    /// example again), by `editor.scene.open`, or by a close that forgets the changes.
    pub(crate) open_asked: Option<Option<std::path::PathBuf>>,
    /// Whether the opening asked forgets the changes of the scene (a close that forgets them):
    /// its file not read again, the scene of example comes back in its place.
    pub(crate) forgetting: bool,
    /// The savings asked of the window, in their order, each with the image of the scene taken at
    /// its call.
    pub(crate) save_asked: Vec<SaveAsk>,
    /// The savings given to the thread of the files and not yet answered.
    pub(crate) saving: u32,
    /// The last saving asked, by its number, and the file it writes: the one whose writing makes
    /// that file the scene's; a saving asked before it, written later, changes no file. Its file
    /// is the one `editor.scene.save` writes into while it waits.
    pub(crate) last_save: Option<(u64, std::path::PathBuf)>,
    /// The file each saving asked wrote or is to write, by its number, oldest first: what
    /// `editor.scene_file.restore` puts back. Once answered, as many of a file as its copies kept
    /// ([`Self::copy_known`]).
    pub(crate) written: Vec<(u64, std::path::PathBuf)>,
    /// The number the next saving asked is given: never twice, whatever was answered meanwhile.
    pub(crate) next_save: u64,
    /// The state of the scene the last saving asked holds: what a close that waited too long for
    /// the disk may leave, every change after it asked about.
    pub(crate) asked_at: Option<crate::history::Point>,
    /// What writes the savings while the editor closes and nothing can keep it open, none before;
    /// in a cell that lets the session be shared, taken out whole, never waited for.
    pub(crate) at_close: Option<std::sync::Mutex<crate::scene_thread::ClosingFiles>>,
}

/// A saving asked by `editor.scene.save` or `editor.scene.save_as`, by its number: where, the
/// entities of the scene that stay still as they stood at the call and the names given then (the
/// thread of the files writes their names in words), and the point of the history they stood at.
#[derive(Debug)]
pub(crate) struct SaveAsk {
    pub(crate) id: u64,
    pub(crate) path: std::path::PathBuf,
    pub(crate) values: Vec<crate::swarm::EntityValues>,
    pub(crate) given: Vec<String>,
    pub(crate) point: crate::history::Point,
    /// The saving whose version replaced is put back at `path`, by `editor.scene_file.restore`: no
    /// entity nor name then; none, a saving of the scene.
    pub(crate) back: Option<u64>,
}

/// What the commands asked of the files of the scenes ([`Editor::take_files_asked`]).
#[derive(Debug)]
pub(crate) enum FilesAsk {
    Save(SaveAsk),
    /// What is asked of the rescue copies ([`crate::rescue::Rescue`]).
    Rescue,
    /// The scene of `path` opened (none: the example), the changes of the one shown forgotten or not.
    Open {
        path: Option<std::path::PathBuf>,
        forgetting: bool,
    },
}

impl SceneDocument {
    /// Whether the savings asked and not answered take the place of the copy the saving `id` of the
    /// file at `path` left, `copies` kept of each file.
    pub(crate) fn copy_goes(&self, id: u64, path: &std::path::Path, copies: u32) -> bool {
        let given = u64::from(self.saving);
        let asked = given.saturating_add(u64::try_from(self.save_asked.len()).unwrap_or(u64::MAX));
        let answered = self.next_save.saturating_sub(asked);
        let since = |from: u64| {
            let later = |(by, of): &&(u64, std::path::PathBuf)| *by >= from && of == path;
            u32::try_from(self.written.iter().filter(later).count()).unwrap_or(u32::MAX)
        };
        since(answered) > 0 && id < answered && since(id.saturating_add(1)) >= copies.max(1)
    }

    /// The saving `id` of the file at `path` is answered: `kept` of that file are known, this one
    /// among them; none, it replaced nothing that can be put back.
    pub(crate) fn copy_known(&mut self, id: u64, path: &std::path::Path, kept: Option<usize>) {
        match kept {
            // A saving asked since is not answered: it takes the place of none yet.
            Some(most) => crate::scene_file::keep_last(&mut self.written, most, |(by, of)| {
                *by <= id && of == path
            }),
            None => self.written.retain(|(by, _)| *by != id),
        }
    }

    /// The scene of example, no file, the project not read yet.
    fn example() -> Self {
        Self {
            file: None,
            name: crate::panels::SCENE_NAME.to_owned(),
            file_words: crate::panels::SCENE_FILE.to_owned(),
            project: std::path::PathBuf::new(),
            alone: None,
            open_asked: None,
            forgetting: false,
            save_asked: Vec::new(),
            saving: 0,
            last_save: None,
            written: Vec::new(),
            next_save: 0,
            asked_at: None,
            at_close: None,
        }
    }

    /// Whether a saving is asked or given, and not answered yet.
    pub(crate) fn writing(&self) -> bool {
        self.saving > 0 || !self.save_asked.is_empty()
    }

    /// The file `editor.scene.save` writes into: that of the last saving asked while it waits,
    /// else the scene's.
    pub(crate) fn save_file(&self) -> Option<&std::path::Path> {
        self.last_save
            .as_ref()
            .map(|(_, path)| path.as_path())
            .or(self.file.as_deref())
    }

    /// The scene now shows the file `file` (none: the example), named after it.
    pub(crate) fn shows(&mut self, file: Option<std::path::PathBuf>) {
        self.name = file.as_deref().map_or_else(
            || crate::panels::SCENE_NAME.to_owned(),
            crate::scene_file::scene_name,
        );
        self.file = file;
        self.write_file_words();
    }

    /// The folder of the project the files of the scene must lie in; none without a project, where
    /// any path is admitted.
    pub(crate) fn in_a_project(&self) -> Option<std::path::PathBuf> {
        (!self.project.as_os_str().is_empty()).then(|| self.project.clone())
    }

    /// The folder `file` must lie in ([`Self::in_a_project`]); none for a file the person agreed to
    /// open out of the project ([`Self::alone`]).
    pub(crate) fn bounds_of(&self, file: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
        if file.is_some() && file == self.alone.as_deref() {
            return None;
        }
        self.in_a_project()
    }

    /// The project now lies in `folder`: the paths of the commands are read in it.
    pub(crate) fn in_project(&mut self, folder: std::path::PathBuf) {
        self.project = folder;
        self.write_file_words();
    }

    /// Writes the file of the scene in words ([`Self::file_words`]).
    fn write_file_words(&mut self) {
        self.file_words = match &self.file {
            Some(file) => self.words_of(file),
            None => crate::panels::SCENE_FILE.to_owned(),
        };
    }

    /// The file `file` in words: its path in the project, or whole when it lies out of it.
    pub(crate) fn words_of(&self, file: &std::path::Path) -> String {
        file.strip_prefix(&self.project)
            .unwrap_or(file)
            .display()
            .to_string()
    }
}

/// What the editor keeps for the person beyond a gesture
/// (`014-editeur-gestes-commandes-et-menus.md`, « Le pas 2 », point 2): **written in the
/// application of a command alone**, through
/// [`Editor::kept_mut`], which wants a [`crate::command::Writ`] that only the handlers of the
/// commands make. The compiler keeps the rule: a write anywhere else does not build.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kept {
    /// The entities chosen; the last one chosen leads.
    pub(crate) selection: crate::selection::Selection,
    /// What the tool of the mouse changes of the entities chosen (none: it chooses): it moves them
    /// at the opening, as in the editor of the style.
    pub(crate) tool: Option<PoseWay>,
    /// Whether what the mouse moves, turns or scales goes by the steps chosen in the bar of the
    /// view.
    pub(crate) snapping: bool,
    /// The panels open, by [`PanelId::rank`].
    pub(crate) panels: [bool; PANEL_COUNT],
    /// Where each panel lies, and the sizes of the zones.
    pub(crate) layout: crate::layout::Layout,
    /// While every panel of the main window is hidden for the view to take the room: the panels
    /// that were open in their zones, by [`PanelId::rank`], which come back when it ends.
    hidden: Option<[bool; PANEL_COUNT]>,
    /// The first row the tree of the scene shows, and whether its root is open (its entities
    /// shown under it): open at the opening, a way of looking kept for the session, taken back by
    /// no undo.
    pub(crate) tree_first: usize,
    pub(crate) scene_open: bool,
    /// The branches of the column of folders of the file browser open, by their number
    /// ([`FOLDER_BRANCHES`]): open at the opening, a way of looking kept for the session.
    pub(crate) folders_open: [bool; FOLDER_BRANCHES],
    /// The folder chosen in the files, by its row, and whether its list is sorted from Z to A.
    pub(crate) folder: Option<u32>,
    pub(crate) descending: bool,
    /// How the readout of the header counts: image by image, or over a window of time; kept
    /// with the layout.
    pub(crate) readout: crate::readout::ReadoutMode,
    /// Whether the window fills the screen.
    pub(crate) fullscreen: bool,
    /// The words each search keeps, by the place of its panel among the searches.
    pub(crate) filters: [String; SEARCH_COUNT],
    /// The words of each search set so far, counted at each setting: what changed is told by the
    /// count, not by reading the words again.
    pub(crate) filters_set: [u64; SEARCH_COUNT],
    /// Whether the window of settings is open.
    pub(crate) settings_open: bool,
    /// The other windows open, by [`WindowKind::rank`].
    pub(crate) windows: [bool; WINDOW_KINDS],
    /// Whether each module of the engine is on, by its place in the modules of example.
    pub(crate) modules: Vec<bool>,
    /// The parts of the scene on (its atmosphere, its sun…): a bit per section of the properties
    /// of the scene that has a switch.
    pub(crate) parts: u32,
    /// The levels and the subjects the log shows, a bit each (`command::LogLevel::ALL`,
    /// `command::LogTopic::ALL`); none set shows them all.
    pub(crate) log_levels: u32,
    pub(crate) log_topics: u32,
    /// The documents open, the one in front, those opened last.
    pub(crate) documents: crate::documents::DocumentsKept,
    /// The views of the calibrator of the test scenes, its layout, the view chosen.
    pub(crate) calibrator: crate::calibrator::CalibratorKept,
    /// The sections folded of each panel, and of the welcome.
    pub(crate) folds: crate::panels::Folds,
    /// What the lists of the bar over the view keep.
    pub(crate) view_tools: crate::view_tools::ViewChoices,
    /// Whether the file browser shows its files in a grid of tiles (else a list), and the side
    /// of its tiles, in points (0: the chart's).
    pub(crate) files_grid: bool,
    pub(crate) files_tile: f64,
    /// The collections made, by their names, which the engine does not keep yet.
    pub(crate) collections: Vec<String>,
    /// The values of the fields of the panels that carry no setting of the engine.
    pub(crate) fields: crate::panels::FieldValues,
    /// The folder of the project `editor.project.open` asked last, if one, how many times one
    /// was asked (each read once, off the images), and the projects opened, the most recent
    /// first.
    pub(crate) project: Option<String>,
    pub(crate) project_asked: u64,
    pub(crate) recent_projects: Vec<String>,
    /// What the window of settings is asked to show: a page, a search, a line.
    pub(crate) settings_view: SettingsView,
    /// How far each place that scrolls ([`SCROLL_PLACES`]) is scrolled down, in lines of the
    /// wheel (a line, a control high); the tree of the scene by its first row (`tree_first`).
    pub(crate) scrolls: [f32; SCROLL_PLACES],
}

/// What `editor.settings.open` asked the window of settings to show last (EX-25): a page, the
/// words of its search, a line to go to (its page, scrolled to it, the focus on it); and how many
/// times it asked, so that the window shows each ask once.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SettingsView {
    pub(crate) page: Option<crate::sample_data::PageId>,
    pub(crate) search: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) asked: u64,
}

/// Fixed (structure): the folders read by the window whose call of `editor.project.open` may wait
/// at once ([`Editor::project_read`]). The window reads one folder at a time and sends its call at
/// once, applied at the next boundary: two wait only when a read ends before that boundary, and
/// more only when boundaries stop while reads go on. The bound guards the memory against a call
/// never applied; it is no choice of the person.
pub(crate) const PROJECTS_READ_MOST: usize = 8;

/// Fixed (structure): the file the projects opened are kept in from one opening of the editor to
/// the next, where the person's preferences lie, beside the layout and the shortcuts.
pub(crate) const RECENT_PROJECTS_FILE: &str = "recent-projects.txt";

/// Fixed (structure): the first line of the file of the projects opened: what it is and its
/// version.
const RECENT_PROJECTS_HEAD: &str = "trillion3d-editor-recent-projects 1";

/// Whether `folder` can be kept a line of the file of the projects opened: not empty, and no
/// sign of control in it (a line break would cut it in two).
fn keeps_on_a_line(folder: &str) -> bool {
    !folder.trim().is_empty() && !folder.chars().any(char::is_control)
}

/// The words of the file of the projects opened `projects`, the most recent first: its head, then
/// a folder a line; a folder that no line can hold ([`keeps_on_a_line`]) is not kept.
pub(crate) fn recent_projects_written(projects: &[String]) -> String {
    let mut out = String::from(RECENT_PROJECTS_HEAD);
    for folder in projects.iter().filter(|folder| keeps_on_a_line(folder)) {
        out.push('\n');
        out.push_str(folder);
    }
    out.push('\n');
    out
}

/// How the project shown runs, among those open in the windows of the editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Runs {
    /// At the whole rate.
    #[default]
    Whole,
    /// Seen without the focus: fewer images a second, its world at its own step.
    Limited,
    /// Paused, its window seen by nobody.
    PausedUnseen,
    /// Paused, another editor chosen since.
    PausedElsewhere,
}

impl Runs {
    /// Its name for a program.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Limited => "limited",
            Self::PausedUnseen => "paused_unseen",
            Self::PausedElsewhere => "paused_elsewhere",
        }
    }

    /// What the title of the window says of a project paused.
    pub(crate) const fn said(self) -> Option<crate::labels::Label> {
        match self {
            Self::Whole | Self::Limited => None,
            Self::PausedUnseen | Self::PausedElsewhere => {
                Some(crate::labels::Label::ProjectPausedUnseen)
            }
        }
    }
}

/// The projects opened the file `text` keeps, the most recent first, the first `most`
/// (`editor.recent_projects_most`); a line that names no folder is passed over, the others kept.
/// Or what is wrong with it: another head.
pub(crate) fn recent_projects_read(text: &str, most: usize) -> Result<Vec<String>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(RECENT_PROJECTS_HEAD) {
        return Err(format!("its first line is not « {RECENT_PROJECTS_HEAD} »"));
    }
    Ok(lines
        .filter(|line| keeps_on_a_line(line))
        .take(most)
        .map(str::to_owned)
        .collect())
}

/// Fixed (structure): the places that scroll, kept: each panel, then the column of the folders of
/// the file browser, then the library of the welcome.
pub(crate) const SCROLL_PLACES: usize = PANEL_COUNT + 2;

/// A place kept `at` lines down, scrolled by `lines` lines of the wheel (up for a positive count)
/// from where it is shown ([`scroll_shown`]: at its end when kept past it), kept within its top and
/// `end` ([`Editor::scroll_ends`]), or `unknown_most` while its end is not known
/// (`editor.scroll_unknown_most`): **the one rule** the command and the window that shows it at
/// once read, both from the place shown, so that a notch is never lost nor the view jumps.
pub(crate) fn scrolled(at: f32, lines: f32, (end, unknown_most): (f32, f32)) -> f32 {
    let end = if end.is_finite() { end } else { unknown_most };
    (scroll_shown(at, end) - lines).clamp(0.0, end.max(0.0))
}

/// `pixels` scrolled, in lines of the wheel (a line, a `control` high), never above the top: the
/// one conversion from what is laid to what is kept ([`lines_to_pixels`] is its inverse).
pub(crate) fn pixels_to_lines(pixels: i64, control: i64) -> f32 {
    pixels_moved_to_lines(pixels.max(0), control)
}

/// A move of `pixels` (down for a positive count), in lines of the wheel, signed: what a gesture
/// moved a place by.
pub(crate) fn pixels_moved_to_lines(pixels: i64, control: i64) -> f32 {
    pixels as f32 / control.max(1) as f32
}

/// Where a place kept `at` lines down is shown: within its `end` when it is known, a place kept
/// past it (its content shrank: a section folded) shown at its end until a scroll brings what is
/// kept back there ([`scrolled`]).
pub(crate) fn scroll_shown(at: f32, end: f32) -> f32 {
    at.min(end.max(0.0))
}

/// `lines` of the wheel kept, in pixels scrolled (a line, a `control` high), to the nearest.
pub(crate) fn lines_to_pixels(lines: f32, control: i64) -> i64 {
    (f64::from(lines) * control as f64).round() as i64
}

/// Fixed (structure): the place of the column of the folders of the file browser among the places
/// that scroll.
pub(crate) const FOLDERS_SCROLL: usize = PANEL_COUNT;

/// Fixed (structure): the place of the library of the welcome (the centre with no document open)
/// among the places that scroll.
pub(crate) const WELCOME_SCROLL: usize = PANEL_COUNT + 1;

/// The panels open at the opening, by [`PanelId::rank`]: the palette, the tree, the properties
/// and the files; not the log.
pub(crate) const OPENING_PANELS: [bool; PANEL_COUNT] = [
    true, true, true, true, false, false, false, false, false, false, false, false,
];

/// Fixed (structure): the first room of the words of a search, in bytes: it grows past it.
const FILTER_BYTES: usize = 64;

/// Fixed (structure): the count of the panels that have a search.
pub(crate) const SEARCH_COUNT: usize = 7;

impl Editor {
    /// Why what edits the world is refused for now, if it is: a world being made, or one asked
    /// earlier in the same image (made at its end), which the commands that edit it refuse. The
    /// one rule what greys their controls reads.
    pub(crate) fn edits_refused(&self) -> Option<crate::labels::Label> {
        (self.making.is_some()
            || self.asked_world.is_some()
            || self.scene.open_asked.is_some()
            || matches!(
                self.rescue.asked,
                Some(crate::rescue::Asked::Restore { .. })
            ))
        .then_some(crate::labels::Label::RefusedMaking)
    }

    /// The rescue copy offered is restored: the file of its scene, and the copy. The file is read in
    /// the copy: its `..` are taken back as those of any path. Out of the project, it is saved in its
    /// place again only when the person restores it herself (`by_person`): she agreed to open it
    /// alone before the editor ended. Else the saving asks her ([`Self::asks_to_save_outside`]).
    pub(crate) fn restoring(
        &mut self,
        by_person: bool,
    ) -> Option<(Option<std::path::PathBuf>, std::path::PathBuf)> {
        let offer = self.rescue.offered.as_ref()?;
        let copy = offer.copy.clone();
        let file = offer
            .file
            .as_deref()
            .map(crate::command::commands::resolved);
        if by_person
            && let Some(file) = &file
            && self.may_lie_alone(file)
        {
            self.scene.alone = Some(file.clone());
        }
        Some((file, copy))
    }

    /// Whether `file` is a scene the person may agree to open alone: out of the project by its words,
    /// and of no project open in another tab. One that a link of the project leads out is not.
    fn may_lie_alone(&self, file: &std::path::Path) -> bool {
        let project = self.scene.in_a_project();
        file.is_absolute()
            && crate::scene_file::is_scene(file)
            && self.tabs.holding(file).is_none()
            && project.is_some_and(|project| {
                !file.starts_with(crate::command::commands::resolved(&project))
            })
    }

    /// Whether the person is asked about the file `path`, whose saving was refused for `why`: that of
    /// the scene shown, out of the project, which she did not agree to.
    pub(crate) fn asks_to_save_outside(&self, path: &std::path::Path, why: &str) -> bool {
        crate::scene_file::refused_outside(why)
            && self.scene.file.as_deref() == Some(path)
            && self.may_lie_alone(path)
    }

    /// The thread of the files is gone with the rescue copies it was given: each is written again when
    /// due.
    pub(crate) fn rescues_lost(&mut self) {
        self.rescue.keeping.lost();
        for place in self.tabs.parked_mut() {
            place.editor.keeping.lost();
        }
    }

    /// What the commands asked of the files of the scenes, taken, in the order it is given to their
    /// thread: the savings first, of the scene as it stood, before another takes its place.
    pub(crate) fn take_files_asked(&mut self) -> Vec<FilesAsk> {
        let saves = std::mem::take(&mut self.scene.save_asked);
        let mut asked: Vec<FilesAsk> = saves.into_iter().map(FilesAsk::Save).collect();
        if self.rescue.asked.is_some() || self.rescue.search {
            asked.push(FilesAsk::Rescue);
        }
        if let Some(path) = self.scene.open_asked.take() {
            let forgetting = std::mem::take(&mut self.scene.forgetting);
            asked.push(FilesAsk::Open { path, forgetting });
        }
        asked
    }

    /// The editor at the opening, its history keeping `depth` edits.
    pub(crate) fn new(depth: usize) -> Self {
        Self {
            kept: Kept {
                selection: crate::selection::Selection::default(),
                tool: Some(PoseWay::Move),
                snapping: false,
                panels: OPENING_PANELS,
                layout: crate::layout::Layout::opening(),
                hidden: None,
                tree_first: 0,
                scene_open: true,
                folders_open: [true; FOLDER_BRANCHES],
                folder: None,
                descending: false,
                readout: crate::readout::ReadoutMode::Image,
                fullscreen: false,
                filters: std::array::from_fn(|_| String::with_capacity(FILTER_BYTES)),
                filters_set: [0; SEARCH_COUNT],
                settings_open: false,
                windows: [false; WINDOW_KINDS],
                modules: crate::sample_data::MODULES
                    .iter()
                    .map(|module| module.on)
                    .collect(),
                parts: crate::panels::PARTS_ON,
                log_levels: 0,
                log_topics: 0,
                documents: crate::documents::DocumentsKept::new(),
                calibrator: crate::calibrator::CalibratorKept::new(),
                folds: crate::panels::Folds::OPENING,
                view_tools: crate::view_tools::ViewChoices::default(),
                files_grid: false,
                files_tile: 0.0,
                collections: Vec::new(),
                fields: crate::panels::FieldValues::opening(),
                scrolls: [0.0; SCROLL_PLACES],
                settings_view: SettingsView::default(),
                project: None,
                project_asked: 0,
                recent_projects: Vec::new(),
            },
            view_undrawn: String::new(),
            letters_lacking: String::new(),
            camera: Camera::start(),
            walking: false,
            history: History::new(depth),
            turned: None,
            made: 0,
            focused: None,
            close: None,
            close_given_up: false,
            asked_world: None,
            making: None,
            settings_front: false,
            copied: None,
            windows_front: [false; WINDOW_KINDS],
            windows_said: crate::window_said::WindowsSaid::default(),
            log_cleared: false,
            scroll_ends: [f32::INFINITY; SCROLL_PLACES],
            project_read: Vec::new(),
            projects_gone: Vec::new(),
            runs: Runs::Whole,
            files_asked: None,
            outside_asked: None,
            apart_asked: None,
            make_asked: None,
            calibrator_states: Vec::new(),
            scene: SceneDocument::example(),
            change: crate::project_change::ProjectChange::default(),
            rescue: crate::rescue::Rescue::default(),
            tabs: crate::tabs::ProjectTabs::default(),
            version: 0,
        }
    }

    /// What the editor keeps, to read.
    pub(crate) fn kept(&self) -> &Kept {
        &self.kept
    }

    /// What the editor keeps, to write: only in the application of a command, which alone makes
    /// a [`crate::command::Writ`].
    pub(crate) fn kept_mut(&mut self, _writ: crate::command::Writ) -> &mut Kept {
        self.write()
    }

    /// What the program of the view `id` of the calibrator does, as the window last noted it.
    pub(crate) fn calibrator_state(&self, id: u32) -> Option<&crate::calibrator::ViewState> {
        self.calibrator_states
            .iter()
            .find(|(view, _)| *view == id)
            .map(|(_, state)| state)
    }

    /// What is kept, to write, the write counted: **the one way** every write after the opening
    /// passes through; no method writes `self.kept` but by it.
    fn write(&mut self) -> &mut Kept {
        self.version = self.version.wrapping_add(1);
        &mut self.kept
    }

    /// Where the editor stands in a project just opened in a tab: the scene of example, nothing
    /// chosen, no document but the scene; the panels as they are.
    pub(crate) fn fresh_place(&self) -> EditorPlace {
        let mut kept = self.kept.clone();
        kept.selection = crate::selection::Selection::default();
        crate::panels::carry_axes(&mut kept.fields.held_axes, |_| None);
        kept.documents = crate::documents::DocumentsKept::new();
        kept.tree_first = 0;
        EditorPlace {
            kept,
            camera: Camera::start(),
            history: self.history.fresh(),
            made: 0,
            scene: SceneDocument::example(),
            offered: None,
            restored: None,
            keeping: crate::rescue::keeping::Keeping::default(),
        }
    }

    /// Stands where `place` says, `place` then where the editor stood: what is of the project
    /// goes, what is of the person and of the editor stays (the windows open, the settings shown,
    /// the projects opened, the readout).
    pub(crate) fn swap_place(&mut self, place: &mut EditorPlace) {
        self.write();
        std::mem::swap(&mut self.kept, &mut place.kept);
        std::mem::swap(&mut self.camera, &mut place.camera);
        std::mem::swap(&mut self.history, &mut place.history);
        std::mem::swap(&mut self.made, &mut place.made);
        std::mem::swap(&mut self.scene, &mut place.scene);
        std::mem::swap(&mut self.rescue.offered, &mut place.offered);
        std::mem::swap(&mut self.rescue.restored, &mut place.restored);
        std::mem::swap(&mut self.rescue.keeping, &mut place.keeping);
        self.history.keep_as(&place.history);
        self.camera.set_speed(place.camera.speed());
        // Never the number of a saving asked in the other project.
        self.scene.next_save = self.scene.next_save.max(place.scene.next_save);
        // The pointer is let go of: the person walked in the other project.
        self.walking = false;
        let (kept, before) = (&mut self.kept, &place.kept);
        kept.selection.shown_after(&before.selection);
        kept.readout = before.readout;
        kept.fullscreen = before.fullscreen;
        kept.settings_open = before.settings_open;
        kept.windows = before.windows;
        kept.modules.clone_from(&before.modules);
        (kept.log_levels, kept.log_topics) = (before.log_levels, before.log_topics);
        (kept.files_grid, kept.files_tile) = (before.files_grid, before.files_tile);
        kept.project.clone_from(&before.project);
        kept.project_asked = before.project_asked;
        kept.recent_projects.clone_from(&before.recent_projects);
        kept.settings_view.clone_from(&before.settings_view);
        // Each search set again: what shows them reads their words anew.
        for (set, before) in kept.filters_set.iter_mut().zip(before.filters_set) {
            *set = (*set).max(before) + 1;
        }
    }

    /// Notes `folder`, read by the window, for `editor.project.open` with `opened` to take: it
    /// stays until that call is applied (refused, it was never there), the oldest not taken
    /// forgotten only past [`PROJECTS_READ_MOST`].
    pub(crate) fn note_project_read(&mut self, folder: String) {
        self.project_read.push(folder);
        let past = self.project_read.len().saturating_sub(PROJECTS_READ_MOST);
        self.project_read.drain(..past);
    }

    /// How many times what is kept was written: what follows it reads it again only when this
    /// count moved.
    pub(crate) fn kept_version(&self) -> u64 {
        self.version
    }

    /// What the files of the person give back at the opening (the layout, the panels open, the
    /// way the readout counts), before any command wrote: **the one write of what is kept outside
    /// a command**, a reading of what the person kept, never a gesture. Once a command wrote, a
    /// fault of the caller (said while debugging).
    pub(crate) fn restore_kept(&mut self) -> &mut Kept {
        debug_assert!(
            self.version == 0,
            "what is kept is given back at the opening only"
        );
        &mut self.kept
    }

    /// What the writing `id` of a file of a scene leaves: a saving, [`Self::saved`]; a version put
    /// back (`note`), the scene that shows that file held by none as it stands. Whether the scene
    /// shows another file.
    pub(crate) fn written(
        &mut self,
        id: u64,
        (path, point): (&std::path::Path, crate::history::Point),
        note: Option<&crate::scene_file::SavedNote>,
    ) -> bool {
        if !matches!(note, Some(crate::scene_file::SavedNote::PutBack)) {
            return self.saved(id, path, point);
        }
        if self.scene.file.as_deref() == Some(path) {
            self.history.mark_unsaved();
        }
        false
    }

    /// The saving `id` is written at `path`, as the scene stood at `point`: the last saving asked
    /// alone makes the scene saved and `path` its file. Whether the scene shows another file.
    pub(crate) fn saved(
        &mut self,
        id: u64,
        path: &std::path::Path,
        point: crate::history::Point,
    ) -> bool {
        let scene = &mut self.scene;
        if scene.last_save.take_if(|(last, _)| *last == id).is_none() {
            return false;
        }
        self.history.mark_saved(point);
        let other = scene.file.as_deref() != Some(path);
        if other {
            scene.shows(Some(path.to_path_buf()));
        }
        other
    }

    /// A saving is refused or lost: the window asked to close stays open, with what it shows.
    pub(crate) fn save_refused(&mut self) {
        self.close = None;
    }

    /// The disk did not answer in time (`editor.scene_file.close_wait_most_ms`): the editor closes
    /// without waiting for it, whatever asked it to close, the changes the last saving asked holds
    /// left to the disk. A change made since is none of them: [`Self::close_step`] asks first.
    pub(crate) fn close_late(&mut self) {
        let late = crate::closing::late(self.close, self.history.point(), self.scene.asked_at);
        self.close = Some(late);
    }

    /// What the window asked to close does now ([`crate::closing::close_step`]).
    pub(crate) fn close_step(&mut self) -> CloseStep {
        let unsaved = self.history.unsaved_point();
        crate::closing::close_step(&mut self.close, self.scene.writing(), unsaved)
    }

    /// The entities chosen follow their new handles when a world made again carries its entities
    /// over (`renamed`, none for one no longer there): the same entities stay chosen, nothing the
    /// person kept changes, so no command plays it.
    pub(crate) fn carry_chosen(&mut self, renamed: impl Fn(EntityHandle) -> Option<EntityHandle>) {
        let kept = self.write();
        kept.selection.carry(&renamed);
        // The axes held by entity follow them too; one no longer there is forgotten.
        crate::panels::carry_axes(&mut kept.fields.held_axes, renamed);
    }

    /// Whether `panel` is open.
    pub(crate) fn open(&self, panel: PanelId) -> bool {
        self.kept.open(panel)
    }

    /// Whether every panel of the main window is hidden for the view to take the room.
    pub(crate) fn maximized(&self) -> bool {
        self.kept.hidden.is_some()
    }

    /// Hides every panel open in a zone of the main window, the view taking the room (the rails,
    /// the header and the status bar stay; a panel in a window of its own stays open there); or,
    /// hidden, gives back those it hid, as they were: one opened meanwhile closes. In the
    /// application of a command alone (`writ`).
    pub(crate) fn toggle_maximized(&mut self, writ: crate::command::Writ) {
        let in_zone = |editor: &Self, panel: PanelId| {
            editor.open(panel) && editor.kept.layout.window(panel).is_none()
        };
        match self.write().hidden.take() {
            Some(hidden) => {
                for panel in PanelId::ALL {
                    if in_zone(self, panel) {
                        self.set_open(writ, panel, false);
                    }
                }
                for panel in PanelId::ALL {
                    if hidden[panel.rank()] && self.kept.layout.railed(panel) {
                        self.set_open(writ, panel, true);
                    }
                }
            }
            None => {
                let hidden = PanelId::ALL.map(|panel| in_zone(self, panel));
                for panel in PanelId::ALL {
                    if hidden[panel.rank()] {
                        self.set_open(writ, panel, false);
                    }
                }
                self.write().hidden = Some(hidden);
            }
        }
    }

    /// The panels open as the file of the layout keeps them: hidden for the view, those that
    /// would come back, one a zone, and those in windows of their own.
    pub(crate) fn panels_kept(&self) -> [bool; PANEL_COUNT] {
        let kept = &self.kept;
        let Some(hidden) = kept.hidden else {
            return kept.panels;
        };
        let apart = |panel: PanelId| kept.layout.window(panel).is_some();
        let mut open = PanelId::ALL.map(|panel| kept.open(panel) && apart(panel));
        for panel in PanelId::ALL {
            if !hidden[panel.rank()] || !kept.layout.railed(panel) || apart(panel) {
                continue;
            }
            // The panels of one zone take it in turn: the last given back keeps it.
            for other in PanelId::ALL {
                if kept.layout.zone(other) == kept.layout.zone(panel) && !apart(other) {
                    open[other.rank()] = false;
                }
            }
            open[panel.rank()] = true;
        }
        open
    }

    /// Every panel back where it lay at the opening, open as it was then; none hidden. In the
    /// application of a command alone (`writ`).
    pub(crate) fn reset_layout(&mut self, _writ: crate::command::Writ) {
        let kept = self.write();
        kept.layout = crate::layout::Layout::opening();
        kept.panels = OPENING_PANELS;
        kept.hidden = None;
        self.focused = None;
    }

    /// Whether `panel` is open in the part of the frame that has the focus.
    pub(crate) fn focused_open(&self, panel: PanelId) -> bool {
        self.open(panel) && self.focused == Some(self.kept.layout.zone(panel).part())
    }

    /// The panel open in `zone`, if one is (one in a window of its own is in none).
    pub(crate) fn open_in(&self, zone: PanelZone) -> Option<PanelId> {
        let kept = &self.kept;
        PanelId::ALL.into_iter().find(|panel| {
            kept.layout.zone(*panel) == zone
                && kept.open(*panel)
                && kept.layout.window(*panel).is_none()
        })
    }

    /// Opens `panel` in its zone, or closes it: the panels of one zone take it in turn, one
    /// opened closes the others; a panel opened takes the focus, the last of a part closed lets
    /// it go. A panel in a window of its own stays open there; closed, it comes back to its
    /// place on its rail, closed. In the application of a command alone (`writ`).
    pub(crate) fn set_open(&mut self, _writ: crate::command::Writ, panel: PanelId, open: bool) {
        let kept = self.write();
        if kept.layout.window(panel).is_some() {
            if open {
                kept.panels[panel.rank()] = true;
                return;
            }
            kept.layout.attach(panel);
        }
        let zone = kept.layout.zone(panel);
        if open {
            for other in PanelId::ALL {
                if kept.layout.zone(other) == zone && kept.layout.window(other).is_none() {
                    kept.panels[other.rank()] = false;
                }
            }
        }
        kept.panels[panel.rank()] = open;
        let part = zone.part();
        if open {
            self.focused = Some(part);
        } else if !PanelId::ALL
            .into_iter()
            .any(|other| kept.layout.zone(other).part() == part && kept.open(other))
        {
            self.focused = self.focused.filter(|focused| *focused != part);
        }
    }
}

impl Kept {
    /// Whether `panel` is open.
    pub(crate) fn open(&self, panel: PanelId) -> bool {
        self.panels[panel.rank()]
    }
}

/// What every command reads and writes: the world of the scene, the state of the editor, and
/// the tables the boundary of the registry keeps in the world of its track.
pub(crate) struct Session {
    pub(crate) swarm: Swarm,
    /// The names given to its entities by a rename: kept across a world made again, which
    /// carries its entities with their names.
    pub(crate) names: crate::swarm::GivenNames,
    pub(crate) editor: Editor,
    /// The source of the identities of the objects made in the scene, its seed drawn at the
    /// launch (`009-editeur`).
    pub(crate) ids: t3dd_base::IdSource,
    pub(crate) settings: EngineSettings,
    /// The values of the lines of example of the window of settings.
    pub(crate) samples: Samples,
    /// The keys of each action a key plays, as the person set them.
    pub(crate) shortcuts: command::Shortcuts,
    /// What the debugging read of the engine, and how it shows.
    pub(crate) debug: crate::debug::Debug,
    /// The reads of the main track of the registry the editor made without a host; none on the
    /// host, whose track owns its reads and lends them at its boundary.
    reads: Option<BoundaryReads>,
    players: PlayerTable,
    documents: OpenDocuments,
}

/// Fixed (structure): the rank of the first identity a session hands out.
const FIRST_RANK: u64 = 1;

/// A source of identities whose seed is drawn now, as the facade draws its own
/// (`t3dd_collections::drawn_bits`): two launches never hand out the same identities.
fn drawn_ids() -> Result<t3dd_base::IdSource, String> {
    let seed = SessionSeed::from_drawn_bits(t3dd_collections::drawn_bits());
    t3dd_base::IdSource::new(seed, FIRST_RANK).map_err(|error| format!("the identities: {error}"))
}

impl Session {
    /// How those a gesture not over, which changes `way`, carries with `entity`, which leads, stand
    /// once it is back as `back`; along an axis held for one, it stays.
    pub(crate) fn carried_back(
        &self,
        (entity, way, back): (EntityHandle, PoseWay, Pose),
    ) -> Vec<(EntityHandle, Pose)> {
        let Some(edits) = self.editor.history.carried_with(way, entity) else {
            return Vec::new();
        };
        // Begun again under way (one of them removed), the gesture found them on their way.
        let mut from = edits.lead.before(back);
        if way != PoseWay::Move {
            from.at = back.at;
        }
        let gone = (way, from, back);
        let held = &self.editor.kept().fields.held_axes;
        let others = edits.others.iter().filter_map(|edit| {
            let other = edit.entity();
            let stood = edit.before(self.swarm.look(other)?.pose());
            Some((other, crate::panels::gone_with(held, (other, stood), gone)))
        });
        others.collect()
    }

    /// What a gesture under way showed of the entities `put_back` was put back on the world, not by
    /// a command: the history reads them again, and forgets the gesture that is back where it began.
    pub(crate) fn gesture_put_back(&mut self, put_back: &[EntityHandle]) {
        for entity in put_back.iter().copied() {
            if let Some(values) = self.swarm.read(entity) {
                let (pose, tint) = (values.pose(), values.tint);
                let history = &mut self.editor.history;
                for way in PoseWay::ALL {
                    history.put_back(Edit::posed(way, entity, pose, pose));
                }
                history.put_back(Edit::Recoloured(entity, tint, tint));
            }
        }
    }

    /// The size the debugging of the engine shows at: its panel open, else its pill while the
    /// switch of the measures is on.
    pub(crate) fn debug_shown(&self) -> crate::debug::Shown {
        crate::debug::Shown::of(
            self.settings.measures_shown(),
            self.editor.open(PanelId::Debug),
        )
    }

    /// How many projects opened are kept (`editor.recent_projects_most`), as a count: the one
    /// reading of it.
    pub(crate) fn recent_projects_most(&self) -> usize {
        usize::try_from(self.settings.editor().recent_projects_most).unwrap_or(usize::MAX)
    }

    /// The projects opened before, and the folder of the one open.
    pub(crate) fn projects_known(&self) -> (&[String], &std::path::Path) {
        (self.recent_projects_shown(), &self.editor.scene.project)
    }

    /// The projects opened, the most recent first, within `editor.recent_projects_most` as it
    /// stands now: what File › Recent projects lists and the file of the projects keeps. The
    /// setting takes effect at once, lowered or not, before the next project opened cuts what is
    /// kept to it.
    pub(crate) fn recent_projects_shown(&self) -> &[String] {
        let projects = &self.editor.kept().recent_projects;
        &projects[..projects.len().min(self.recent_projects_most())]
    }

    /// The folder a new project goes in unless another is named: the one set
    /// (`editor.project.new_folder`); else the folder of the project opened last, the sample and
    /// those no longer found left out; else the folder of the person, on no disk read.
    pub(crate) fn new_project_folder(&self) -> std::path::PathBuf {
        let set = &self.settings.followed().project.now().new_folder;
        let home = || std::env::home_dir().unwrap_or_default();
        if !set.is_empty() {
            return home().join(set);
        }
        let known = |folder: &&String| {
            **folder != crate::args::SAMPLE_PROJECT && !self.editor.projects_gone.contains(*folder)
        };
        let last = self.recent_projects_shown().iter().find(known);
        last.and_then(|folder| std::path::Path::new(folder).parent())
            .map_or_else(home, std::path::Path::to_path_buf)
    }

    /// The action of the key `logical` (its meaning under the layout of the keyboard),
    /// `physical` (its place on the keyboard), pressed with `modifiers`, if one has that key in
    /// the shortcuts of the session; a step of the camera as its settings make it.
    pub(crate) fn key_action(
        &self,
        logical: &t3dd_platform::LogicalKey<'_>,
        physical: Option<t3dd_platform::KeyPlace>,
        modifiers: t3dd_platform::KeyModifiers,
    ) -> Option<command::Action> {
        let action = self.shortcuts.action_of(logical, physical, modifiers)?;
        Some(action.stepped(self.settings.editor()))
    }

    /// Gives the setting `name` the value `words`: a line of example, at once, or a setting of the
    /// engine, sent to its host (`setting.set`), its answer read at a wake
    /// ([`Self::serve_settings`]). A line that shows a setting of the engine is refused, naming the
    /// setting (one name, never two).
    #[cfg(test)]
    pub(crate) fn set_setting(&mut self, name: &str, words: &str) -> Result<(), Refusal> {
        if Samples::rank(name).is_some() {
            return self.set_sample(name, words);
        }
        self.settings.set(name, words)
    }

    /// Puts the setting `name` back: a line of example to its default, at once; a setting of the
    /// engine by `setting.clear` of the session of its host.
    #[cfg(test)]
    pub(crate) fn reset_setting(&mut self, name: &str) -> Result<(), Refusal> {
        if Samples::rank(name).is_some() {
            return self.reset_sample(name);
        }
        self.settings.reset(name)
    }

    /// Gives the line of example `name` the value `words`; refused for a name of no line of
    /// example, and for a line that shows a setting of the engine (written by its own name).
    pub(crate) fn set_sample(&mut self, name: &str, words: &str) -> Result<(), Refusal> {
        let rank = written_sample(name)?;
        self.samples.set(rank, words).map_err(|_| Refusal::Unfit)
    }

    /// Puts the line of example `name` back to its default; refused as [`Self::set_sample`].
    pub(crate) fn reset_sample(&mut self, name: &str) -> Result<(), Refusal> {
        let rank = written_sample(name)?;
        self.samples.reset(rank);
        Ok(())
    }

    /// Reads what the host of the engine gave since the last wake ([`EngineSettings::serve`]);
    /// whether anything moved. The lines of example that show a setting show it, and « Text size »
    /// the scale of the text the host holds, once it moved: the host is the one source.
    pub(crate) fn serve_settings(&mut self, link: &mut crate::engine_host::EngineHostLink) -> bool {
        let moved = self.settings.serve(link);
        // The scale shown again even for a write that left it where it was: a comparison, and a
        // write of the line only when it says another value.
        let realigned = self.text_size_follows();
        if moved {
            self.samples.mirror(&self.settings);
        }
        moved || realigned
    }

    /// The line « Text size » shows the scale of the text the host holds, after any answer or
    /// change read: written by its name alone (the window sends it, as a command does), the scale
    /// is the host's alone, and the two lines never say two values.
    fn text_size_follows(&mut self) -> bool {
        let scale = self.settings.text().scale;
        let Some(rank) = Samples::text_size() else {
            return false;
        };
        let shown = crate::sample_data::Value::Number(f64::from(scale));
        if self.samples.value(rank) == Some(&shown) {
            return false;
        }
        // The scale as the line holds its bounds, widened from the host's: the shortest words
        // that give that number back.
        let set = self.samples.set(rank, &f64::from(scale).to_string());
        debug_assert!(set.is_ok(), "the line has the bounds of the setting");
        true
    }
}

/// The rank of the line of example `name` a command writes: refused for a name of no line of
/// example, and for a line that shows a setting of the engine (written by its own name).
fn written_sample(name: &str) -> Result<usize, Refusal> {
    let rank = Samples::rank(name).ok_or(Refusal::Unknown)?;
    match Samples::setting_of(rank) {
        Some(setting) => Err(Refusal::Shown(setting)),
        None => Ok(rank),
    }
}

impl WorldRead for Session {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let resource: &dyn Any = if id == TypeId::of::<BoundaryReads>() {
            match &self.reads {
                Some(reads) => reads,
                None => return false,
            }
        } else if id == TypeId::of::<PlayerTable>() {
            &self.players
        } else if id == TypeId::of::<OpenDocuments>() {
            &self.documents
        } else if id == TypeId::of::<Editor>() {
            &self.editor
        } else {
            return false;
        };
        f(resource);
        true
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for Session {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        let resource: &mut dyn Any = if id == TypeId::of::<BoundaryReads>() {
            match &mut self.reads {
                Some(reads) => reads,
                None => return false,
            }
        } else if id == TypeId::of::<PlayerTable>() {
            &mut self.players
        } else if id == TypeId::of::<OpenDocuments>() {
            &mut self.documents
        } else if id == TypeId::of::<Editor>() {
            &mut self.editor
        } else {
            return false;
        };
        f(resource);
        true
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The rate the steps of the world and of the boundary are numbered at, in steps a second, and
/// whether it is `editor.present.assumed_rate_hz` (the screen gave none), which it then follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StepRate {
    pub(crate) hz: u32,
    pub(crate) follows_assumed: bool,
}

/// The engine's registry of commands, and what the boundary of its main track keeps: the window
/// calls through it. **One registry in the process** (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 3; docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md):
/// the registry of the host of the engine, which inscribed the commands of the
/// editor, its main track held by the window; without a host (D11), the editor's own, made here
/// with the commands of the editor and the engine's own, and no entry point: a terminal reaches it
/// only through a host.
pub(crate) struct Host {
    registry: Arc<Registry>,
    /// The source of the calls of the window, a local source: its answers come to it apart, and it
    /// gives back every envelope it reads, which its reserve keeps for the next call of the same
    /// command (`command.local.envelope_reserve`).
    source: LocalSource,
    track: MainTrack,
    limits: PlayLimits,
    budget: BoundaryBudget,
    rate: StepRate,
    steps: NoDocuments,
    tick: u64,
    /// A read was left by the deadline of the last boundary, or the boundary left calls to play
    /// again: the next image plays them.
    reads_left: bool,
}

/// The editor's own registry, made as its engine stopped ([`Host::leave_engine`]), and the source
/// and the reads of the window on it.
pub(crate) struct Alone {
    registry: Arc<Registry>,
    source: LocalSource,
    reads: BoundaryReads,
}

/// The main track the window plays.
enum MainTrack {
    /// The main track of the host of the engine, held by the window: its guard owns its reads
    /// (each form boxed: the two are large, and the host moves only a pointer).
    Held(Box<HeldTrack>),
    /// The main track of the registry the editor made, without a host: its reads in the session.
    Own(Box<TrackCommands>),
}

/// The limits the main track is opened with: those of `rate`, its tables sized for every rate
/// the steps may take while it lives (each of the bounds of `editor.present.assumed_rate_hz` when
/// the rate follows it), so that a rate written later changes the quota, the lead and the budget
/// at the next boundary and never opens the track again. At the opening: a walk of the rates of
/// the range.
fn track_limits(rate: StepRate) -> Result<PlayLimits, String> {
    let at = |hz: u32| {
        NonZeroU32::new(hz)
            .map(PlayLimits::with_rules)
            .ok_or("a rate of zero steps a second")
    };
    let mut sized = at(rate.hz)?;
    if rate.follows_assumed {
        for hz in crate::settings::PresentSettings::ASSUMED_RATE_HZ_RANGE {
            let limits = at(hz)?;
            sized.max_per_tick = sized.max_per_tick.max(limits.max_per_tick);
            sized.pending_capacity = sized.pending_capacity.max(limits.pending_capacity);
        }
    }
    Ok(sized)
}

/// The limits the main track of the host is opened with by the window, before the rate of its
/// screen is known: its tables sized for every rate of the range of
/// `editor.present.assumed_rate_hz` ([`track_limits`]), so that the rate the screen gives, or the
/// one assumed, never opens it again. At the opening: a walk of the rates of the range.
pub(crate) fn track_limits_of_any_rate() -> Result<PlayLimits, String> {
    track_limits(StepRate {
        hz: crate::settings::PresentSettings::ASSUMED_RATE_HZ_DEFAULT,
        follows_assumed: true,
    })
}

impl Host {
    /// The registry of the commands of the editor and of the engine, its main track played at
    /// `rate`, its tables sized once for every rate of the range of
    /// `editor.present.assumed_rate_hz` when the rate follows it (`track_limits`), and the session
    /// its commands play on: the world of `swarm`, an editor keeping the edits
    /// `editor.history.depth` of `engine_settings` says, and those settings. On the host of the
    /// engine (`on_host`, what opens its main track), the window opens the track on this thread,
    /// which plays it, and the entry point of the host opens; without one, the editor makes its
    /// own registry. The answers of the window, and the calls that reach its track from another
    /// thread, wake its loop by `wake`. At the opening: it allocates.
    pub(crate) fn open(
        swarm: Swarm,
        (rate, engine_settings): (StepRate, EngineSettings),
        on_host: Option<crate::engine_host::TrackOpener>,
        wake: &Arc<crate::engine_host::HostWake>,
    ) -> Result<(Self, Session), String> {
        let rate_hz = rate.hz;
        let steps = NonZeroU32::new(rate_hz).ok_or("a rate of zero steps a second")?;
        let limits = PlayLimits::with_rules(steps);
        let sized = track_limits(rate)?;
        let (registry, track, reads) = match on_host {
            Some(opener) => {
                let (registry, held) = opener.open(&sized, wake)?;
                (registry, MainTrack::Held(Box::new(held)), None)
            }
            None => {
                let (registry, track, reads) = own_track(rate_hz, &sized)?;
                (registry, track, Some(reads))
            }
        };
        let players = PlayerTable::new(&sized).map_err(|error| failed("the players", &error))?;
        let followed = engine_settings.followed();
        let mut editor =
            Editor::new(usize::try_from(followed.history.now().depth).unwrap_or(usize::MAX));
        // The readout starts as `editor.readout.per_image` says; the layout kept says better.
        editor.restore_kept().readout = if followed.readout.now().per_image {
            crate::readout::ReadoutMode::Image
        } else {
            crate::readout::ReadoutMode::Period
        };
        // The lines that write a setting show what it holds from the opening.
        let mut samples = Samples::new();
        samples.mirror(&engine_settings);
        let debug = {
            let settings = engine_settings.followed().debug.now();
            crate::debug::Debug::new(settings.images, settings.readings)
        };
        let session = Session {
            swarm,
            names: crate::swarm::GivenNames::default(),
            editor,
            ids: drawn_ids()?,
            settings: engine_settings,
            samples,
            shortcuts: command::Shortcuts::new(),
            debug,
            reads,
            players,
            documents: OpenDocuments::default(),
        };
        let source = window_source(&registry, wake)?;
        let mut host = Self {
            registry,
            source,
            track,
            budget: step_budget(rate_hz),
            limits,
            rate,
            steps: NoDocuments,
            tick: 0,
            reads_left: false,
        };
        // The session holds the track: the entry point of the host opens, and a terminal or an
        // agent reaches the commands of the editor.
        if let MainTrack::Held(held) = &mut host.track {
            held.open_link();
        }
        Ok((host, session))
    }

    /// Calls the command of `action`, its arguments lent (`paused`, as
    /// [`command::Action::with_args`] reads it): applied at the next boundary. Its name, and its
    /// envelope if it is refused at once (an unknown name, arguments out of their bounds), to give
    /// back once read ([`Self::give_back`]). Once its command has its envelope kept, a step of a
    /// continuous gesture allocates nothing (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 1b).
    pub(crate) fn play(
        &mut self,
        action: command::Action,
        paused: bool,
    ) -> (&'static str, Option<Box<Envelope>>) {
        action.with_args(paused, |name, args| (name, self.lend(name, args)))
    }

    /// Calls the command `name` with `args`, lent: applied at the next boundary. A call refused at
    /// once gives its envelope at once, to give back once read ([`Self::give_back`]).
    pub(crate) fn lend(&mut self, name: &str, args: &dyn Reflect) -> Option<Box<Envelope>> {
        self.request(CallRequest::lent(name, args)).err()
    }

    /// Calls the command `name` with arguments written in JSON, as a terminal or MCP sends them:
    /// the registry reads them against their bounds.
    #[cfg(test)]
    pub(crate) fn call_json(&mut self, name: &str, args: &str) -> Option<Box<Envelope>> {
        self.request(CallRequest::json(name, args)).err()
    }

    /// Plans the command `name` with arguments written in JSON, as a terminal asks a dry run: the
    /// plan answered at the next boundary, nothing applied.
    #[cfg(test)]
    pub(crate) fn dry_json(&mut self, name: &str, args: &str) -> Option<Box<Envelope>> {
        self.request(CallRequest::json(name, args).dry_run()).err()
    }

    /// Whether the registry resolves the reference `name` to a command it holds, as the interface
    /// resolves its bindings (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.10).
    #[cfg(test)]
    pub(crate) fn resolves(&self, name: &'static str) -> bool {
        self.registry
            .resolve(&t3dd_command::CommandRef::new(name))
            .is_ok()
    }

    /// The registry the window calls: the host's, or the editor's own without one.
    #[cfg(test)]
    pub(crate) fn registry(&self) -> &Registry {
        &self.registry
    }

    /// Calls the command `name`, its arguments `args` lent: the invocation of the call that waits
    /// for the boundary, whose answer bears it; or its envelope if it is refused at once.
    pub(crate) fn lend_queued(
        &mut self,
        name: &str,
        args: &dyn Reflect,
    ) -> Result<t3dd_command::InvocationId, Box<Envelope>> {
        self.request(CallRequest::lent(name, args))
    }

    /// Sends `request`: the invocation of a call that waits for the boundary, or its envelope if
    /// it is refused at once.
    fn request(
        &mut self,
        request: CallRequest<'_>,
    ) -> Result<t3dd_command::InvocationId, Box<Envelope>> {
        match self.source.call(&self.registry, request) {
            CallTicket::Ready(envelope) => Err(envelope),
            CallTicket::Queued(invocation) => Ok(invocation),
        }
    }

    /// Gives back `envelope`, read: the reserve of the source of the window keeps it, with its
    /// boxes, for the next call of its command (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).
    pub(crate) fn give_back(&mut self, envelope: Box<Envelope>) {
        self.source.give_back(envelope);
    }

    /// What the reserve of the envelopes of the window counted.
    #[cfg(test)]
    pub(crate) fn reserve_counts(&self) -> t3dd_command::ReserveCounts {
        self.source.reserve_counts()
    }

    /// The rate the steps are numbered at, in steps a second.
    pub(crate) fn rate_hz(&self) -> u32 {
        self.rate.hz
    }

    /// Follows `editor.present.assumed_rate_hz` when the rate is it (the screen gave none): the
    /// steps of the world of `session` not played yet, the quota and the lead of the actions and
    /// the budget of the boundary take the rate written from the next image on; the track is not
    /// opened again (its tables were sized for every rate of the range), so no call without a
    /// stamp is refused, no player forgotten, no step numbered again (an action stamped past the
    /// lead at the new rate is refused, as it now lies further ahead in time). The rate is
    /// followed when the screen of the opening gave none. Whether the rate changed. Between two
    /// images; nothing allocated, and nothing done when the rate is the same.
    pub(crate) fn follow_rate(&mut self, session: &mut Session) -> Result<bool, String> {
        if !self.rate.follows_assumed {
            return Ok(false);
        }
        let hz = session.settings.followed().present.now().assumed_rate_hz;
        if hz == self.rate.hz {
            return Ok(false);
        }
        let steps = NonZeroU32::new(hz).ok_or("a rate of zero steps a second")?;
        session.swarm.follow_rate(hz)?;
        self.rate.hz = hz;
        self.limits = PlayLimits::with_rules(steps);
        self.budget = step_budget(hz);
        Ok(true)
    }

    /// The budget of the boundary the next image is given.
    #[cfg(test)]
    pub(crate) fn budget(&self) -> BoundaryBudget {
        self.budget
    }

    /// Gives the next boundaries `budget` in place of the one of the rate.
    #[cfg(test)]
    pub(crate) fn set_budget(&mut self, budget: BoundaryBudget) {
        self.budget = budget;
    }

    /// The boundary of the main track: the calls waiting are applied on `session` (those of the
    /// window, of a terminal, of an agent alike), then the reads they ranged are played; how many
    /// calls were applied.
    pub(crate) fn boundary(&mut self, session: &mut Session) -> u32 {
        let applied = self.apply_boundary(session);
        self.say_unsaved_work(session);
        applied
    }

    /// Tells the gate whether the scene has changes not saved, and their state: a call that forgets
    /// them then asks a person, whatever way it comes by.
    pub(crate) fn say_unsaved_work(&self, session: &Session) {
        self.registry
            .say_unsaved_work(crate::tabs::unsaved_state(&session.editor));
    }

    /// The calls of a boundary applied: how many.
    fn apply_boundary(&mut self, session: &mut Session) -> u32 {
        let tick = TickIndex(self.tick);
        self.tick += 1;
        match &mut self.track {
            MainTrack::Held(held) => {
                let report = held.track.play(
                    session,
                    ProgramStep {
                        steps: &mut self.steps,
                        tick,
                        budget: self.budget,
                        limits: self.limits,
                    },
                );
                // What the boundary left (calls cut by its budget or played again, reads not
                // begun) is played at the next turn: the holder never wakes itself.
                self.reads_left = report.goes_on;
                // A page of the settings refused `busy` counts its delay from here.
                session.settings.boundary_played();
                report.applied
            }
            MainTrack::Own(track) => {
                let report = t3dd_command::apply_surface_writes(
                    &self.registry,
                    BoundaryInput {
                        world: session,
                        steps: &mut self.steps,
                        tick,
                        opens_step: true,
                        track: TrackId::MAIN,
                        budget: self.budget,
                        play_limits: self.limits,
                        commands: track,
                        hook: None,
                        owner_state: None,
                    },
                );
                // Every read waiting (the commands that observe the session, answered at the
                // boundary), ranged now or left by an earlier deadline, each seeing what the writes
                // left: the first begun whatever the deadline (the range starts the table), the
                // others within what the budget of the boundary leaves; one left asks an image
                // more, the editor having no service lot to wake.
                let waiting = t3dd_command::boundary_read_count(&*session);
                self.reads_left = waiting > 0
                    && t3dd_command::play_boundary_reads(
                        &self.registry,
                        &*session,
                        0..waiting,
                        report.reads_deadline,
                    )
                    .left
                        > 0;
                report.applied
            }
        }
    }

    /// Plays one boundary of the main track of the host on no world: what the window does while it
    /// waits for the host outside of its loop (the budget of its stop read at the close), so that
    /// what it asked crosses the track to the service; a command of the editor that comes then is
    /// refused, the session being apart. Nothing without a host.
    pub(crate) fn play_alone(&mut self) {
        if let MainTrack::Held(held) = &mut self.track {
            held.play_alone(self.limits, self.budget, self.tick);
            self.tick += 1;
        }
    }

    /// The last boundaries of the main track at the close of the editor, played on `session` before
    /// anything of the session is written: one, then again while calls wait on the track or reads
    /// are left, `turns` at most (`editor.engine_host.close_boundaries`), each held by its budget;
    /// so a call of a terminal or an agent still waiting (`editor.*` among them, a burst too) is
    /// played, not refused. Whether work is left past the bound, calls waiting on the track or left
    /// by the budget of the last boundary, or reads not begun: the closing of the track answers
    /// them.
    pub(crate) fn play_waiting(&mut self, session: &mut Session, turns: u32) -> bool {
        self.boundary(session);
        for _ in 1..turns {
            if !self.calls_waiting() && !self.reads_left {
                break;
            }
            self.boundary(session);
        }
        self.calls_waiting() || self.reads_left
    }

    /// Lets go of the main track at the close of the editor, in order, once its last boundaries are
    /// played ([`Self::play_waiting`]): `wait`, while the host is still served (the settings of its
    /// stop read, the track played alone); then the track closed for good, every call it holds
    /// answered. The host is told to stop only after: what `wait` gave is returned for it. Without
    /// a host, `wait` alone.
    pub(crate) fn close_after<T>(
        mut self,
        session: &mut Session,
        wait: impl FnOnce(&mut Session, &mut Self) -> T,
    ) -> T {
        let waited = wait(session, &mut self);
        if let MainTrack::Held(held) = self.track {
            held.close();
        }
        waited
    }

    /// Whether the track of the commands of the editor is one its engine closed as it stops: every
    /// call is refused from then on, before the engine is done stopping. One atomic read.
    pub(crate) fn left_by_engine(&self) -> bool {
        matches!(self.track, MainTrack::Held(_))
            && self
                .registry
                .program_track()
                .is_some_and(|track| !self.registry.track_ready(track))
    }

    /// Lets go of the track of an engine that stopped, which refuses every call from then on (a
    /// saving and the closing among them): the calls it still held are answered. What the window
    /// goes on with ([`Self::go_on_alone`]), once those answers are read; nothing when the registry
    /// is the editor's own already. Off the image: it allocates.
    pub(crate) fn leave_engine(
        &mut self,
        wake: &Arc<crate::engine_host::HostWake>,
    ) -> Result<Option<Alone>, String> {
        if matches!(self.track, MainTrack::Own(_)) {
            return Ok(None);
        }
        let (registry, track, reads) = own_track(self.rate.hz, &track_limits(self.rate)?)?;
        let source = window_source(&registry, wake)?;
        if let MainTrack::Held(held) = std::mem::replace(&mut self.track, track) {
            held.close();
        }
        Ok(Some(Alone {
            registry,
            source,
            reads,
        }))
    }

    /// Goes on with the editor's own registry `alone`, as without a host: the session, its world and
    /// what is not saved stay as they are.
    pub(crate) fn go_on_alone(&mut self, session: &mut Session, alone: Alone) {
        let left = std::mem::replace(&mut self.registry, alone.registry);
        let source = std::mem::replace(&mut self.source, alone.source);
        let _closed = source.close(&left);
        session.reads = Some(alone.reads);
        self.reads_left = false;
    }

    /// Goes on with the registry of another engine, whose track `opener` opens, in place of the
    /// editor's own ([`Self::go_on_alone`]): the session stays as it is, its answers read before.
    /// The entry point of that host opens then. Off the image: it allocates.
    pub(crate) fn join_engine(
        &mut self,
        session: &mut Session,
        opener: crate::engine_host::TrackOpener,
        wake: &Arc<crate::engine_host::HostWake>,
    ) -> Result<(), String> {
        let (registry, mut held) = opener.open(&track_limits(self.rate)?, wake)?;
        let source = match window_source(&registry, wake) {
            Ok(source) => source,
            Err(why) => {
                held.close();
                return Err(why);
            }
        };
        let left = std::mem::replace(&mut self.registry, registry);
        let before = std::mem::replace(&mut self.source, source);
        let _closed = before.close(&left);
        held.open_link();
        self.track = MainTrack::Held(Box::new(held));
        session.reads = None;
        self.reads_left = false;
        Ok(())
    }

    /// The registry the window calls, shared.
    pub(crate) fn shared_registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    /// Whether a read was left by the deadline of the last boundary, to be played at the next.
    pub(crate) fn reads_left(&self) -> bool {
        self.reads_left
    }

    /// Whether calls wait on the main track: deposited by the window without an image, or come
    /// from a terminal, an agent or the service, which woke the loop. One atomic read.
    pub(crate) fn calls_waiting(&self) -> bool {
        self.registry
            .calls_waiting(self.registry.program_track().unwrap_or(TrackId::MAIN))
    }

    /// The next answer of a command the window called, if any: given back once read
    /// ([`Self::give_back`]).
    pub(crate) fn answer(&mut self) -> Option<Box<Envelope>> {
        self.source.next_answer(&self.registry)
    }

    /// The name of the command an envelope answers.
    pub(crate) fn name_of(&self, envelope: &Envelope) -> &'static str {
        envelope
            .command
            .and_then(|id| self.registry.decl(id))
            .map_or("", |decl| decl.name)
    }

    /// Whether the command an envelope answers loses something for good, as its class says
    /// (`destroy`): done, it cannot be undone, and its answer says so (DEC-270).
    pub(crate) fn loses_for_good(&self, envelope: &Envelope) -> bool {
        envelope
            .command
            .and_then(|id| self.registry.decl(id))
            .is_some_and(t3dd_command::CommandDecl::loses_for_good)
    }
}

/// `what` that failed, and why.
fn failed(what: &str, error: &dyn std::fmt::Display) -> String {
    format!("{what}: {error}")
}

/// The budget of a boundary whose steps are numbered at `hz` (above zero): a step of the second
/// divided by it, the other bounds by their defaults.
pub(crate) fn step_budget(hz: u32) -> BoundaryBudget {
    BoundaryBudget::with_defaults(t3dd_base::NS_PER_SECOND / u64::from(hz))
}

/// The registry the editor makes without a host, its main track opened with `limits`, and the reads
/// of its boundary.
fn own_track(
    rate_hz: u32,
    limits: &PlayLimits,
) -> Result<(Arc<Registry>, MainTrack, BoundaryReads), String> {
    let registry = own_registry(rate_hz)?;
    let track = registry
        .open_track(TrackId::MAIN, limits)
        .map_err(|error| failed("the main track", &error))?;
    let reads = BoundaryReads::new(&track);
    Ok((registry, MainTrack::Own(Box::new(track)), reads))
}

/// The source of the calls of the window on `registry`, whose answers wake its loop by `wake`.
fn window_source(
    registry: &Registry,
    wake: &Arc<crate::engine_host::HostWake>,
) -> Result<LocalSource, String> {
    let mut source = crate::engine_host::local_source(registry, Grants::NONE.grant_all(), wake)?;
    // The window gives back what it reads: its reserve and its journal of arguments made now,
    // before any call (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).
    source
        .reserve_envelopes(registry)
        .map_err(|error| failed("the reserve of the window", &error))?;
    Ok(source)
}

/// The registry the editor makes without a host (D11): the engine's own commands and the editor's,
/// its codes, frozen; the window alone calls it.
pub(crate) fn own_registry(rate_hz: u32) -> Result<Arc<Registry>, String> {
    let settings = CommandSettingsValues::with_rules(None, SETTINGS_MEMORY_BYTES);
    let mut builder = RegistryBuilder::new(
        DIRECTORY,
        &settings,
        HostFacts {
            kind: HostKind::Editor,
            profile: HostProfile::Development,
            output: ShippedOutput::Development,
            capabilities: Capabilities::NONE,
            caller_may_wait: false,
            session_seed: SessionSeed(SESSION_SEED),
            steps_per_second: rate_hz,
            project_fingerprint: PROJECT_FINGERPRINT,
        },
    );
    builder
        .add_set(&t3dd_command::CORE_SET)
        .map_err(|error| failed("the commands of the engine", &error))?;
    builder
        .add_set(&command::commands::SET)
        .map_err(|error| failed("the commands of the editor", &error))?;
    builder
        .freeze()
        .map(Arc::new)
        .map_err(|error| failed("the registry of commands", &error))
}

#[cfg(test)]
mod tests {
    /// Each synonym of the command search written as held by the catalogue of the editor finds a
    /// command there: the tests of the tooling, whose catalogue lacks it, take this file at its
    /// word.
    #[test]
    fn every_right_word_of_the_synonyms_of_the_editor_is_in_its_catalogue() -> Result<(), String> {
        use t3dd_command::test_support::{SYNONYMS_OF_THE_EDITOR, synonyms_without_command};
        let host = t3dd_command::HostFacts {
            kind: t3dd_base::HostKind::Editor,
            ..t3dd_command::HostFacts::for_tests()
        };
        assert_eq!(
            synonyms_without_command(
                super::DIRECTORY,
                host,
                &[&super::command::commands::SET],
                SYNONYMS_OF_THE_EDITOR
            )?,
            Vec::new()
        );
        Ok(())
    }

    /// The projects opened are kept from one opening to the next: written, they read back in their
    /// order, the first `editor.recent_projects_most` of them; a file of another head is refused.
    #[test]
    fn the_recent_projects_read_back_as_they_were_written() {
        let projects = ["/work/Castle".to_owned(), "/work/Forest Hut".to_owned()];
        let words = super::recent_projects_written(&projects);
        assert_eq!(
            super::recent_projects_read(&words, 16),
            Ok(projects.to_vec())
        );
        assert_eq!(
            super::recent_projects_read(&words, 1),
            Ok(vec![projects[0].clone()]),
            "the most kept"
        );
        assert_eq!(
            super::recent_projects_read(&super::recent_projects_written(&[]), 4),
            Ok(Vec::new())
        );
        assert!(super::recent_projects_read("another file\n/work/Castle\n", 16).is_err());
        // A folder with a sign of control is not kept; an empty line is passed over, the rest
        // read.
        let broken = ["/work/Ca\nstle".to_owned(), "/work/Forest".to_owned()];
        let words = super::recent_projects_written(&broken);
        assert_eq!(
            super::recent_projects_read(&words, 16),
            Ok(vec![broken[1].clone()])
        );
        let gap = "trillion3d-editor-recent-projects 1\n\n/work/Forest\n";
        assert_eq!(
            super::recent_projects_read(gap, 16),
            Ok(vec![broken[1].clone()])
        );
    }

    /// On a screen that gives no rate, `editor.present.assumed_rate_hz` written between two images
    /// numbers the steps of the next one at its rate: the world's step and the budget of the
    /// boundary follow, the track is not opened again (a call sent before is applied, not
    /// refused), and the world plays its next step.
    #[test]
    fn a_rate_assumed_written_between_two_images_takes_the_next_one() -> Result<(), String> {
        use super::{Host, StepRate};
        use crate::settings::PresentSettings;
        use t3dd_base::{NS_PER_SECOND, Rate};
        let opening = PresentSettings::ASSUMED_RATE_HZ_DEFAULT;
        let swarm = crate::swarm::Swarm::new(crate::swarm::BASE_ENTITIES, Some(opening))?;
        let rate = StepRate {
            hz: opening,
            follows_assumed: true,
        };
        let mut turn = crate::test_kit::host_turn();
        let (settings, mut link) = turn.settings();
        let wake = crate::engine_host::HostWake::new();
        let (mut host, mut session) = Host::open(swarm, (rate, settings), None, &wake)?;
        let step_at = |hz: u32| NS_PER_SECOND / u64::from(hz);
        assert_eq!(host.budget().step_ns, step_at(opening));
        assert_eq!(
            host.follow_rate(&mut session),
            Ok(false),
            "the same rate: nothing"
        );
        // An image: a call waits for the boundary; then the rate is written.
        assert!(
            host.call_json("editor.camera_speed.set", r#"{"speed": 8.0}"#)
                .is_none()
        );
        let written = opening * 2;
        let words = written.to_string();
        assert_eq!(
            crate::test_kit::write_setting(
                &mut session,
                &mut link,
                crate::settings::PresentSettings::ASSUMED_RATE_HZ_NAME,
                Some(&words)
            ),
            Ok(())
        );
        assert_eq!(host.follow_rate(&mut session), Ok(true));
        // The next image: its step and its budget at the rate written.
        assert_eq!(host.budget().step_ns, step_at(written));
        assert_eq!(host.rate_hz(), written);
        assert_eq!(
            session.swarm.step_rate(),
            (step_at(written), Rate::whole(written))
        );
        assert_eq!(host.boundary(&mut session), 1, "the call waiting applied");
        assert_eq!(session.editor.camera.speed(), 8.0);
        let steps = session.swarm.steps();
        session.swarm.step_and_draw(|_| Ok(()))?;
        assert_eq!(session.swarm.steps(), steps + 1, "the world steps on");
        Ok(())
    }

    /// The line « Text size » takes the registry's scale at each write or put back of the scale,
    /// even one that leaves it where it was: the two lines never say two values.
    #[test]
    fn the_line_of_the_text_size_takes_the_scale_written_even_unmoved() {
        use crate::sample_data::{Samples, Value};
        let (_turn, _host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        let mut write = |session: &mut super::Session, words: Option<&str>| {
            crate::test_kit::write_setting(
                session,
                &mut link,
                t3dd_controls::settings::TextValues::SCALE_NAME,
                words,
            )
        };
        let Some(line) = Samples::text_size() else {
            panic!("the line of the size of the text");
        };
        let scale = session.settings.text().scale;
        // The line set apart from the registry, the scale left where it is.
        assert_eq!(session.samples.set(line, "1.3"), Ok(()));
        let written = scale.to_string();
        let shown = Some(Value::Number(f64::from(scale)));
        assert_eq!(write(&mut session, Some(&written)), Ok(()));
        assert_eq!(session.settings.text().scale, scale, "the scale unmoved");
        assert_eq!(
            session.samples.value(line),
            shown.as_ref(),
            "written unmoved: the line follows"
        );
        assert_eq!(session.samples.set(line, "1.3"), Ok(()));
        assert_eq!(write(&mut session, None), Ok(()));
        assert_eq!(
            session.samples.value(line),
            shown.as_ref(),
            "put back unmoved: the line follows"
        );
        // A refused write leaves both.
        assert_eq!(session.samples.set(line, "1.3"), Ok(()));
        assert!(write(&mut session, Some("9")).is_err());
        assert_eq!(session.samples.value(line), Some(&Value::Number(1.3)));
    }
}

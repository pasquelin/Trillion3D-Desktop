//! Where the window of settings keeps a value it writes (docs/design/editeur-reglages.md §3.3,
//! §3.4, §3.4bis): the hierarchy Default < Global < Project, the target chosen at the head of the
//! window (`editor.settings.save_target`), and the gesture of a line, the session while it lasts
//! and one write of its file at its end.
//!
//! - **The levels** the person sets from the window, from the weakest: Global (`all_projects`,
//!   for the person in all their projects, on this machine), the project (`settings/project.toml`,
//!   for the whole team), the player's file of this project (a preference of the editor changed for
//!   this project alone, out of the versioned project, T-EDI-6), the trial (the session, lost at
//!   the close). Platform, scene and level of quality show on a line only when they give its value.
//! - **The target** chosen is placed on each line by what the line admits (`x-t3dd-sources` of its
//!   schema): never another level in silence, the nearest admitted one, said on the line
//!   ([`place`]). Global shows only where the host has its source (`reglages.md` amendment 26):
//!   until then a preference of the editor goes to the player's file of this project, and its line
//!   says so; nothing here changes when the source comes (the schema says which lines admit it).
//! - **The gesture** ([`LineGesture`]): one call in flight per line, the last value waiting in its
//!   place; at its end, one `setting.save` moves the value of the session to its file: one write,
//!   one previous version kept, however many values the gesture gave.

use t3dd_settings::SettingValue;

use crate::settings::SaveTarget;

/// The setting that holds the target chosen at the head of the window (§9, « Réglages »).
pub(crate) const SAVE_TARGET: &str = "editor.settings.save_target";

/// Fixed (structure): the targets, in the order of their choices: « auto », then the levels from
/// the weakest (§9, « Constantes gardées en dur »; « This scene » comes with lot L7).
pub(crate) const TARGETS: [SaveTarget; 4] = [
    SaveTarget::Auto,
    SaveTarget::AllProjects,
    SaveTarget::Project,
    SaveTarget::Trial,
];

/// A level the window writes a value at, from the weakest (§3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    /// Global: the person's own file, out of every project, on this machine.
    AllProjects,
    /// `settings/project.toml` of the project.
    Project,
    /// The file of the player of this project, out of the project.
    Player,
    /// The session: lost at the close.
    Trial,
}

/// Fixed (structure): the levels the window writes at, from the weakest, in the order of the
/// sources of the registry (`reglages.md` §3.4, amendment 26): what « the nearest level » walks.
const LEVELS: [Level; 4] = [
    Level::AllProjects,
    Level::Project,
    Level::Player,
    Level::Trial,
];

impl Level {
    /// The name of its source in the registry, as `x-t3dd-sources` and a position say it.
    pub(crate) const fn source(self) -> &'static str {
        match self {
            Self::AllProjects => "all_projects",
            Self::Project => "project",
            Self::Player => "user",
            Self::Trial => "session",
        }
    }

    /// The level of the source a position names (`project`, `user, its own entry`…), if the
    /// window writes at it; none for the default, a platform, a scene, a profile, a value imposed.
    pub(crate) fn of_position(position: &str) -> Option<Self> {
        let source = first_word(position);
        LEVELS.into_iter().find(|level| level.source() == source)
    }

    /// The file `setting.save` moves a value of the session to (`to`); none for the trial, which
    /// is the session.
    pub(crate) const fn save_to(self) -> Option<&'static str> {
        match self {
            Self::AllProjects => Some("all_projects"),
            Self::Project => Some("project"),
            Self::Player => Some("user"),
            Self::Trial => None,
        }
    }

    /// The command that writes a value straight at this level.
    pub(crate) const fn set_command(self) -> &'static str {
        match self {
            Self::AllProjects => "setting.all_projects.set",
            Self::Project => "setting.project.set",
            Self::Player => "setting.user.set",
            Self::Trial => "setting.set",
        }
    }

    /// The command that takes a value back from this level: what is under shows again.
    pub(crate) const fn clear_command(self) -> &'static str {
        match self {
            Self::AllProjects => "setting.all_projects.clear",
            Self::Project => "setting.project.clear",
            Self::Player => "setting.user.clear",
            Self::Trial => "setting.clear",
        }
    }
}

/// The source a position names, its first word: `platform small` is `platform`, `user, its own
/// entry` is `user`.
pub(crate) fn first_word(position: &str) -> &str {
    position.split([' ', ',']).next().unwrap_or_default()
}

/// The levels a setting admits, read once from `x-t3dd-sources` of its schema.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Admits {
    all_projects: bool,
    project: bool,
    player: bool,
    trial: bool,
}

impl Admits {
    /// The levels the sources `sources` name.
    pub(crate) fn of<'a>(sources: impl IntoIterator<Item = &'a str>) -> Self {
        let mut admits = Self::default();
        for source in sources {
            match LEVELS.into_iter().find(|level| level.source() == source) {
                Some(Level::AllProjects) => admits.all_projects = true,
                Some(Level::Project) => admits.project = true,
                Some(Level::Player) => admits.player = true,
                Some(Level::Trial) => admits.trial = true,
                None => {}
            }
        }
        admits
    }

    /// Whether it admits `level`.
    pub(crate) const fn level(self, level: Level) -> bool {
        match level {
            Level::AllProjects => self.all_projects,
            Level::Project => self.project,
            Level::Player => self.player,
            Level::Trial => self.trial,
        }
    }

    /// Whether the window writes it at any level.
    pub(crate) const fn any(self) -> bool {
        self.all_projects || self.project || self.player || self.trial
    }

    /// Whether it is a preference of the editor: what the player's file admits and the project
    /// does not (`editor.*`, `controls.look.*`, §3.4): « this project » keeps it out of the
    /// versioned project, and « auto » puts it in Global.
    pub(crate) const fn preference(self) -> bool {
        !self.project && (self.player || self.all_projects)
    }
}

/// Where a value of a line goes for the target chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    /// The level written.
    pub(crate) level: Level,
    /// Whether it is the level the target means for this line; else the nearest one it admits,
    /// which the line says.
    pub(crate) as_chosen: bool,
}

/// The level `chosen` means for a line that admits `admits`: « auto », a setting of the engine in
/// this project and a preference of the editor in Global (the choice of the maintainer); « this
/// project », a preference in the player's file of this project; then the nearest level the line
/// admits, the stronger ones first (the value takes effect, and the line says where), the weaker
/// ones next. None for a line the window writes at no level.
pub(crate) fn place(chosen: SaveTarget, admits: Admits) -> Option<Placed> {
    let meant = match chosen {
        SaveTarget::Auto if admits.preference() => Level::AllProjects,
        SaveTarget::Auto => Level::Project,
        SaveTarget::AllProjects => Level::AllProjects,
        SaveTarget::Project if admits.preference() => Level::Player,
        SaveTarget::Project => Level::Project,
        SaveTarget::Trial => Level::Trial,
    };
    let rank = LEVELS.iter().position(|level| *level == meant)?;
    let stronger = LEVELS.get(rank..).unwrap_or_default().iter();
    let weaker = LEVELS.get(..rank).unwrap_or_default().iter().rev();
    let level = stronger
        .chain(weaker)
        .copied()
        .find(|level| admits.level(*level))?;
    Some(Placed {
        level,
        as_chosen: level == meant,
    })
}

/// One call of a line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    /// A value written at a level: the trial during a gesture, or a file straight for a setting the
    /// session does not admit.
    Write(Level, SettingValue),
    /// The value of a level taken back.
    Clear(Level),
    /// The value of the session moved to the file of a level, leaving the session: the end of a
    /// gesture.
    Save(Level),
}

/// The gesture of a line (§3.3): one call in flight, the last value given waiting in its place
/// (the values between replaced, never queued), and the move of the value to its file once the
/// last one is answered. A scalar waits with no allocation.
#[derive(Debug, Default)]
pub(crate) struct LineGesture {
    in_flight: bool,
    waiting: Option<Step>,
    keep: Option<Level>,
}

impl LineGesture {
    /// `step` given: what to send now, or none while a call of the line is in flight (it waits,
    /// replacing what waited). A value taken back, or written straight in a file, ends what the
    /// gesture was to keep.
    pub(crate) fn give(&mut self, step: Step) -> Option<Step> {
        if !matches!(step, Step::Write(Level::Trial, _)) {
            self.keep = None;
        }
        if self.in_flight {
            self.waiting = Some(step);
            return None;
        }
        self.in_flight = true;
        Some(step)
    }

    /// The gesture ends: its value moves from the session to `level` once its last value is
    /// answered; what to send now, if nothing is in flight.
    pub(crate) fn end(&mut self, level: Level) -> Option<Step> {
        if self.in_flight {
            self.keep = Some(level);
            return None;
        }
        self.in_flight = true;
        Some(Step::Save(level))
    }

    /// The call in flight is answered: what to send next, the value waiting before the keeping.
    pub(crate) fn answered(&mut self) -> Option<Step> {
        self.in_flight = false;
        let next = self
            .waiting
            .take()
            .or_else(|| self.keep.take().map(Step::Save))?;
        self.in_flight = true;
        Some(next)
    }
}

/// The words of the choice `target` as the setting names it (`all_projects`…): what the window
/// writes in the session when the person chooses it.
pub(crate) const fn target_words(target: SaveTarget) -> &'static str {
    match target {
        SaveTarget::Auto => "auto",
        SaveTarget::AllProjects => "all_projects",
        SaveTarget::Project => "project",
        SaveTarget::Trial => "trial",
    }
}

#[cfg(test)]
mod tests;

//! Where the window of settings keeps a value it writes (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.3,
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
//!   ([`place`]). Global shows only where the host has its source (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`):
//!   until then a preference of the editor goes to the player's file of this project, and its line
//!   says so; nothing here changes when the source comes (the schema says which lines admit it).
//! - **The gesture** ([`LineGesture`]): one call in flight per line, the last value waiting in its
//!   place; at its end (Apply, OK), one `setting.save` a level moves the values of the session of
//!   every line applied to its file: one write, one previous version kept, however many values and
//!   lines the gesture gave.

use t3dd_settings::SettingValue;

use crate::settings::WindowTarget;

/// Fixed (structure): the targets, in the order of their choices: « auto », then the levels from
/// the weakest (§9, « Constantes gardées en dur »; « This scene » comes with lot L7).
pub(crate) const TARGETS: [WindowTarget; 4] = [
    WindowTarget::Auto,
    WindowTarget::AllProjects,
    WindowTarget::Project,
    WindowTarget::Trial,
];

/// A level the window writes a value at, from the weakest (§3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

// The levels the window writes at (`Level::ALL`), from the weakest, in the order of the sources
// of the registry (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.4, `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`): what « the nearest level » walks.
t3dd_base::define_choice_table!(pub(crate) Level { AllProjects, Project, Player, Trial });

// Every level is a bit of the byte of `Admits`.
const _: () = assert!(Level::ALL.len() <= u8::BITS as usize);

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
        Self::of_source(first_word(position))
    }

    /// The level of the source named `source`, if the window writes at it.
    fn of_source(source: &str) -> Option<Self> {
        Level::ALL
            .into_iter()
            .find(|level| level.source() == source)
    }

    /// Its bit in [`Admits`].
    const fn bit(self) -> u8 {
        1 << self.rank()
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

/// The levels a setting admits, read once from `x-t3dd-sources` of its schema: one bit a level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Admits(u8);

impl Admits {
    /// The levels the sources `sources` name.
    pub(crate) fn of<'a>(sources: impl IntoIterator<Item = &'a str>) -> Self {
        Self(
            sources
                .into_iter()
                .filter_map(Level::of_source)
                .fold(0, |bits, level| bits | level.bit()),
        )
    }

    /// Whether it admits `level`.
    pub(crate) const fn level(self, level: Level) -> bool {
        self.0 & level.bit() != 0
    }

    /// Whether the window writes it at any level.
    pub(crate) const fn any(self) -> bool {
        self.0 != 0
    }

    /// Whether it is a preference of the editor: what the player's file admits and the project
    /// does not (`editor.*`, `controls.look.*`, §3.4): « this project » keeps it out of the
    /// versioned project, and « auto » puts it in Global.
    pub(crate) const fn preference(self) -> bool {
        !self.level(Level::Project) && (self.level(Level::Player) || self.level(Level::AllProjects))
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

/// The level `chosen` means for a line that admits `admits` (the trial alone for « trial », never
/// a file in its place): « auto », a setting of the engine in
/// this project and a preference of the editor in Global (the choice of the maintainer); « this
/// project », a preference in the player's file of this project; then the nearest level the line
/// admits, the stronger ones first (the value takes effect, and the line says where), the weaker
/// ones next. None for a line the window writes at no level.
pub(crate) fn place(chosen: WindowTarget, admits: Admits) -> Option<Placed> {
    // A trial never falls back to a file: a line the session does not hold is greyed for it.
    if chosen == WindowTarget::Trial {
        return admits.level(Level::Trial).then_some(Placed {
            level: Level::Trial,
            as_chosen: true,
        });
    }
    let meant = match chosen {
        WindowTarget::Auto if admits.preference() => Level::AllProjects,
        WindowTarget::Auto => Level::Project,
        WindowTarget::AllProjects => Level::AllProjects,
        WindowTarget::Project if admits.preference() => Level::Player,
        WindowTarget::Project => Level::Project,
        WindowTarget::Trial => Level::Trial,
    };
    let rank = meant.rank();
    let stronger = Level::ALL.get(rank..).unwrap_or_default().iter();
    let weaker = Level::ALL.get(..rank).unwrap_or_default().iter().rev();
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
}

/// The gesture of a line (§3.3): one call in flight, the last value given waiting in its place
/// (the values between replaced, never queued), a step that follows only the success of the one
/// before (the removal from a level once the value is written in another), and the level its
/// value is to be kept at once its last value is answered: the window moves the values of every
/// line ready to the file of their level in one `setting.save`. A scalar waits with no
/// allocation.
#[derive(Debug, Default)]
pub(crate) struct LineGesture {
    in_flight: bool,
    waiting: Option<(Step, Option<Step>)>,
    then: Option<Step>,
    keep: Option<Level>,
}

impl LineGesture {
    /// `step` given: what to send now, or none while a call of the line is in flight (it waits,
    /// replacing what waited). A value taken back, or written straight in a file, ends what the
    /// gesture was to keep.
    pub(crate) fn give(&mut self, step: Step) -> Option<Step> {
        self.give_then(step, None)
    }

    /// `step` given, and `then` to follow it only once it succeeded: what to send now.
    pub(crate) fn give_then(&mut self, step: Step, then: Option<Step>) -> Option<Step> {
        if !matches!(step, Step::Write(Level::Trial, _)) {
            self.keep = None;
        }
        if self.in_flight {
            self.waiting = Some((step, then));
            return None;
        }
        self.in_flight = true;
        self.then = then;
        Some(step)
    }

    /// A new gesture begins on the line: what the gesture before was to keep is forgotten, so that
    /// a value of a trial never goes to the file the gesture before chose.
    pub(crate) fn restart(&mut self) {
        self.keep = None;
    }

    /// The gesture ends: its value is to be kept at `level`, once its last value is answered.
    pub(crate) fn end(&mut self, level: Level) {
        self.keep = Some(level);
    }

    /// The call in flight was refused: nothing that followed it goes; nor the keeping, unless a
    /// value the person gave since waits, whose gesture it is.
    pub(crate) fn refused(&mut self) {
        self.then = None;
        if self.waiting.is_none() {
            self.keep = None;
        }
    }

    /// The call in flight is answered: what to send next, the step that follows it before the
    /// value waiting.
    pub(crate) fn answered(&mut self) -> Option<Step> {
        self.in_flight = false;
        let next = match self.then.take() {
            Some(then) => then,
            None => {
                let (step, then) = self.waiting.take()?;
                self.then = then;
                step
            }
        };
        self.in_flight = true;
        Some(next)
    }

    /// The level its value is to be kept at, if it is to be kept, whether every call of the line
    /// is answered or not.
    pub(crate) const fn keeping(&self) -> Option<Level> {
        self.keep
    }

    /// Whether a step waits behind the call in flight: a value given since, or what follows it.
    pub(crate) const fn waits(&self) -> bool {
        self.waiting.is_some() || self.then.is_some()
    }

    /// Whether a call of the line is in flight or waits.
    pub(crate) const fn busy(&self) -> bool {
        self.in_flight || self.waits()
    }

    /// Its value goes to the file of its level, in a save of several lines: in flight until the
    /// save answers ([`Self::answered`]).
    pub(crate) fn saving(&mut self) {
        self.keep = None;
        self.in_flight = true;
    }
}

/// Whether a value of version `incoming` is newer than the one a line holds at `line`. The host
/// gives one number to a whole pass (every change of it), not to each change: two calls of a pass
/// share it. An event is taken only when newer: an older one is left (the events of a lot are
/// sorted after the answers of the next one may have gone out); one of the same version is the
/// change the line holds already when it comes from the call that gave it, and is read again
/// (`setting.get`) when it comes from another call of the same pass. An answer of the window is
/// taken unless the line holds a newer one (`!newer(incoming, line)`): the answers of a line come
/// in the order of its calls, one in flight, and two calls may go out in one pass.
pub(crate) const fn newer(line: u64, incoming: u64) -> bool {
    incoming > line
}

/// The words of the choice `target` as the declaration of the setting names it (`all_projects`…):
/// its variant, of the rank of `target` in [`TARGETS`], the order of the declaration.
pub(crate) fn target_words(target: WindowTarget) -> &'static str {
    let rank = TARGETS
        .iter()
        .position(|chosen| *chosen == target)
        .unwrap_or_default();
    <WindowTarget as t3dd_reflect::Reflected>::TYPE_DESC
        .variants
        .get(rank)
        .map_or("", |variant| variant.name)
}

#[cfg(test)]
mod tests;

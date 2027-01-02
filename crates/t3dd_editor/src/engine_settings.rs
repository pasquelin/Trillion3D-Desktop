//! The engine's settings, as the editor reads them from the host of the engine it opens
//! (`engine_host.rs`; docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.2, §3.3, §6): the window of
//! settings is a client of the host's commands, never of the memory of its registry.
//!
//! - **The lines of the window** are made at the opening from two readings: the schema
//!   (`setting.get_schema`, read once, JSON Schema 2020-12, by `serde_json`)
//!   gives each setting its kind, its bounds, its choices and its sentence; the pages of
//!   `setting.list` give the values and their sources, as they come. A value moves by the
//!   answer of a write of the window, or by `setting.changed` for every other writer (an agent, a
//!   terminal, a file read again): a line is updated in place, a scalar with no allocation. An
//!   origin that moves while the value stays (a value written equal to its default, a source
//!   cleared that held it) comes by `setting.origin.changed`: the line is read again.
//! - **A write** of the window is kept at the level its target places it at
//!   (`settings_target.rs`, §3.4, lot L2): the session at once (`setting.set`), then one
//!   `setting.save` to its file at the end of the gesture; its return takes the value back from the
//!   level that gives it. Never a command of the editor's own. One value in flight per line: the
//!   last value waits for the answer and replaces the one that waited (§3.3). An event of the
//!   window's own call is left to its answer, which holds the state.
//! - **The sets of the editor and of the controls** (`editor.*`, `controls.*`) the editor reads
//!   while it runs are passed to the host and followed by the facade (`ServedBy::follow`): their
//!   copies come by a box of the latest values ([`FollowBox`]), lock-free, read at a wake.
//! - **Without a host** (its start refused or past `editor.engine_host.start_wait_ms`), the editor
//!   runs on the declared defaults of its sets; the window says why and has no line of the engine
//!   (D11).

use std::any::Any;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use arc_swap::ArcSwapOption;
use t3dd_command::{CallTicket, Envelope, InvocationId, Plan, Status};
use t3dd_controls::settings::{LookValues, TextValues};
use t3dd_engine::settings::foundation::StopSettings;
use t3dd_reflect::{Reflect, Reflected, TypeDesc, value_as};
// The start of the line of the plan of a dry run that says a stronger position masks the value
// written: the registry's own, never written again here (demand K of docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/004-editeur-reglages-ecarts-risques-et-questions.md §13.5).
use t3dd_settings::commands::forms::{
    FileWritten, GetResult, ListResult, NamesArgs, PendingResult, ProjectSetArgs, ProvenanceResult,
    SchemaResult, SetArgs, SettingState, Written,
};
use t3dd_settings::commands::{MASKED_PLAN, SettingChangedEvent, invocation_word};
use t3dd_settings::file::json_string;
use t3dd_settings::{SettingKey, SettingSetDecl, SettingSetValue, SettingValue};

use crate::engine_host::{Copier, EngineHostLink};
use crate::settings::{
    CalibratorSettings, CameraSettings, ChartCompactValues, ChartLightValues, ChartValues,
    ClickSettings, Density, EditorSettings, EngineHostSettings, FontSettings, HistorySettings,
    LookSettings, MeasureSettings, NavigationSettings, PreferencesSettings, PresentSettings,
    ProjectSettings, ReadoutSettings, SceneFileSettings, SettingsWindowSettings, TooltipSettings,
    ViewSettings, WheelSettings, WindowSettings, WindowSizeSettings, WindowTarget,
};
use crate::settings_origin::{Declared, Effect, Limit, Live, Origin, StateAct, StateNote};
use crate::settings_target::{
    Admits, Level, LineGesture, Placed, Step, TARGETS, newer, target_words,
};
use crate::value_shape::Shape;

/// The sets of settings the crates of the engine declare that the host of the editor does not
/// carry, each by its stable name, with its reason: every other set is carried (`linked_sets`),
/// which the guard of the sets holds to (`guard.rs`, its third guard, with its half of the
/// tooling).
#[cfg(test)]
pub(crate) const LEFT_OUT: [(&str, &str); 12] = [
    ("cx.settings", TEST_SET_LEFT_OUT),
    ("command.provider_settings", FEDERATION_LEFT_OUT),
    ("cli.settings", TOOL_LEFT_OUT),
    ("cli.provider_settings", TOOL_LEFT_OUT),
    ("http.settings", TOOL_LEFT_OUT),
    ("utcp.settings", TOOL_LEFT_OUT),
    ("ecs.rollback_settings", ROLLBACK_LEFT_OUT),
    ("frame.effects_settings", ROLLBACK_LEFT_OUT),
    ("frame.resim_settings", ROLLBACK_LEFT_OUT),
    ("frame.rewind_settings", ROLLBACK_LEFT_OUT),
    ("frame.rollback_settings", ROLLBACK_LEFT_OUT),
    ("frame.pairing_settings", PAIRING_LEFT_OUT),
];

/// Why the sets of the terminal tool `t3dd` are left out: its own settings (`t3dd_cli`, and the
/// manual of `t3dd_utcp` it serves), read by the tool, which no host links (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md
/// §3.12.1).
#[cfg(test)]
const TOOL_LEFT_OUT: &str = "declared by the tool t3dd_cli, which no host links: the tool reads \
                             them itself (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.1)";

/// Why the settings of the federation of the providers outside the host are left out: the facade
/// declares them under its option `federation`, which the editor does not take yet (lot L3c,
/// docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1). The guard stays strict: the day the host carries them,
/// this line is "left out for nothing" and goes.
#[cfg(test)]
pub(crate) const FEDERATION_LEFT_OUT: &str =
    "the editor does not take the option federation of the facade yet; lot L3c";

/// Why the settings of the going back of a world and of its loop are left out: the world and the loop
/// declare them under their option `rollback`, which the editor does not take (`004-monde-entites-et-composants` 82.1). As for the
/// federation, the guard stays strict: the day the manifest of the editor asks for the option,
/// this line is "left out for nothing" and goes.
#[cfg(test)]
pub(crate) const ROLLBACK_LEFT_OUT: &str = "the editor does not take the option rollback of the world; \
     docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md, point 82.22";

/// Why the settings of a pair of tracks are left out: the loop declares them under its option
/// `paired-tracks`, which the editor does not take. The guard stays strict, as for the going back.
#[cfg(test)]
pub(crate) const PAIRING_LEFT_OUT: &str = "the editor does not take the option paired-tracks of the \
     loop; docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md";

/// Whether a set left out for `why` is one a build of several crates carries when it lights an option
/// the editor does not take.
#[cfg(test)]
pub(crate) fn left_out_by_option(why: &str) -> bool {
    [FEDERATION_LEFT_OUT, ROLLBACK_LEFT_OUT, PAIRING_LEFT_OUT].contains(&why)
}

/// Why a set of the tests is left out: an aid of the tests of `t3dd_settings`, behind its option
/// `test-support`, which no host carries.
#[cfg(test)]
const TEST_SET_LEFT_OUT: &str = "a set of the tests of t3dd_settings, behind test-support";

/// Every set the editor links and its host carries, as its facade inscribes them: the registry's
/// own, the scheduler's, the engine's, the world's, the conductor's (`start`), those of the modules
/// the editor declares and of their host (`start_declaring`), then the sets the editor passes. What
/// the names of the choices of the window are read from ([`static_choices`]) and what the guard of
/// the sets reads; the values and the lines themselves are the host's schema.
pub(crate) fn linked_sets() -> Result<Vec<&'static SettingSetDecl>, String> {
    let mut sets: Vec<&'static SettingSetDecl> = [t3dd_settings::RegistrySettings::DECL]
        .into_iter()
        .chain(t3dd_settings::SETTING_SETS.iter().copied())
        .chain(t3dd_tasks::TASK_SETS.iter().copied())
        .chain(t3dd_engine::settings::memory::MEMORY_SETS.iter().copied())
        .chain(
            t3dd_engine::settings::foundation::FOUNDATION_SETS
                .iter()
                .copied(),
        )
        .chain(t3dd_engine::settings::build::BUILD_SETS.iter().copied())
        .chain(t3dd_engine::settings::command::COMMAND_SETS.iter().copied())
        .chain(t3dd_ecs::settings::inscribed_sets())
        .chain(t3dd_ecs::settings::RELATION_SETS.iter().copied())
        .chain(t3dd_frame::SETTING_SETS.iter().copied())
        .chain([t3dd_module::ModuleStateSettings::DECL])
        .collect();
    for module in crate::engine_host::MODULES {
        let declared = module.module.declare().map_err(|error| error.to_string())?;
        sets.extend(declared.setting_sets().iter().copied());
    }
    sets.extend(crate::engine_host::passed_sets().iter().copied());
    Ok(sets)
}

/// Fixed (format): the setting that shows the panel of measures over the view.
pub(crate) const MEASURES: &str = t3dd_debug_panel::DebugPanelSettings::VISIBLE_NAME;

/// Fixed (structure): the modules whose settings the host of the editor puts in force: the
/// registry's own, the scheduler's, the engine's (its foundation, its memory, its commands), the
/// editor's and the controls', `system_ui`, which serves the header of the window of the editor, and
/// `link`, whose entry point the editor opens itself: both on the values the host resolves and
/// follows; and `gpu`, `render_graph`, `present`, `shader`, `screen_pass`, `render` and
/// `debug_panel`, which draw and show the main window ([`crate::display`]). Each on its switch too (`module.<name>.initial_state`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). The settings of every other
/// module are carried for their declarations alone (the world, the conductor, the scene, the
/// modules declared and never run): a value written changes nothing yet, and their lines say so
/// (the decision of the conductor of 2026-12-06, lot E2).
const APPLIED_MODULES: &[&str] = &[
    t3dd_settings::commands::SETTING_MODULE.0,
    t3dd_tasks::TASK_MODULE.0,
    t3dd_engine::settings::FACADE_MODULE.0,
    t3dd_command::grammar::EDITOR_MODULE.0,
    t3dd_controls::MODULE_NAME.0,
    t3dd_system_ui::MODULE_NAME.0,
    t3dd_link::MODULE_NAME.0,
    t3dd_gpu::MODULE_NAME.0,
    t3dd_render_graph::MODULE_NAME.0,
    t3dd_present::MODULE_NAME.0,
    t3dd_shader::MODULE_NAME.0,
    t3dd_screen_pass::MODULE_NAME.0,
    t3dd_renderer::MODULE_NAME.0,
    t3dd_debug_panel::MODULE_NAME.0,
];

/// Whether the host of the editor puts the line `name` of the module `module` in force: a line of a
/// module of [`APPLIED_MODULES`], or the switch of one of them (`module.<name>.initial_state`, filed
/// under the host of the modules), which the start reads.
fn applied(name: &str, module: &str) -> bool {
    let (head, tail) =
        t3dd_settings::key_template_parts(t3dd_module::ModuleStateSettings::INITIAL_STATE_NAME);
    APPLIED_MODULES.contains(&module)
        || name
            .strip_prefix(head)
            .and_then(|rest| rest.strip_suffix(tail))
            .is_some_and(|switched| APPLIED_MODULES.contains(&switched))
}

/// The source of a value at its default, as the host writes it in a list or a state.
const DEFAULT_SOURCE: &str = "default";

/// Why a setting refused a value: what the command that writes it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// No setting has this name.
    Unknown,
    /// Only the files of the project, or the build, set it: not the window.
    Fixed,
    /// The value does not fit it.
    Unfit,
    /// The name is a line of the window that shows this setting: the setting is written by its
    /// own name, never by two.
    Shown(&'static str),
    /// No host of the engine: nothing is written.
    NoHost,
}

/// What a line of the engine holds, read from its schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineKind {
    /// A switch.
    Bool,
    /// One of its choices, by rank.
    Choice,
    /// A whole number, signed or not.
    Whole {
        /// Whether it may be below zero.
        signed: bool,
    },
    /// A whole number of 64 bits no bound keeps where a decimal is exact: read and written as its
    /// digits, a text, none lost.
    WideWhole {
        /// Whether it may be below zero.
        signed: bool,
    },
    /// A decimal number.
    Decimal,
    /// A text.
    Text,
    /// One of its choices or a switch, by rank, that may be absent: `null` is its first choice.
    MaybeChoice,
    /// A value of a [`Shape`]: a list, a rate, a color, a value that may be absent; held as the
    /// JSON the host writes.
    Shaped,
    /// Read, not set by the window: a schema it does not know. No setting has one (a test says it).
    Other,
}

/// What gives the value of a line, as its position says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Given {
    /// Its default, in the code.
    Default,
    /// A level the window writes at.
    Level(Level),
    /// The file of a platform, its whole position (its name, an entry of its own, the rule of a
    /// default): its name read from it ([`Self::platform`]).
    Platform(Box<str>),
    /// The table of settings of a scene.
    Scene,
    /// A level of quality: the profile a selector chose, its whole position (the selector, the
    /// source it is set in): its selector read from it ([`Self::selector`]).
    Profile(Box<str>),
    /// Another position, in the host's words: a value imposed by a world.
    Other(Box<str>),
}

/// Fixed (format): the rank of the word that names the selector in the position of a profile
/// chosen, as the host writes it (`profile chosen by <selector> in the <source>`).
const PROFILE_SELECTOR_WORD: usize = 3;

impl Given {
    /// What `position` names; allocates only for a platform, a profile, a value imposed.
    pub(crate) fn of(position: &str) -> Self {
        match GivenWords::of(position) {
            GivenWords::Default => Self::Default,
            GivenWords::Level(level) => Self::Level(level),
            GivenWords::Platform(_) => Self::Platform(Box::from(position)),
            GivenWords::Scene => Self::Scene,
            GivenWords::Profile(_) => Self::Profile(Box::from(position)),
            GivenWords::Other(words) => Self::Other(Box::from(words)),
        }
    }

    /// Whether `position` names it: compared in place, nothing allocated; a platform, a profile
    /// and a value imposed by their whole position.
    fn is(&self, position: &str) -> bool {
        match (self, GivenWords::of(position)) {
            (Self::Default, GivenWords::Default) | (Self::Scene, GivenWords::Scene) => true,
            (Self::Level(level), GivenWords::Level(now)) => *level == now,
            (Self::Platform(was), GivenWords::Platform(_))
            | (Self::Profile(was), GivenWords::Profile(_))
            | (Self::Other(was), GivenWords::Other(_)) => **was == *position,
            _ => false,
        }
    }

    /// The name of the platform that gives the value, if a platform does.
    pub(crate) fn platform(&self) -> Option<&str> {
        match self {
            Self::Platform(position) => match GivenWords::of(position) {
                GivenWords::Platform(name) => Some(name),
                _ => None,
            },
            _ => None,
        }
    }

    /// The selector whose profile gives the value, if a profile does.
    pub(crate) fn selector(&self) -> Option<&str> {
        match self {
            Self::Profile(position) => match GivenWords::of(position) {
                GivenWords::Profile(selector) => Some(selector),
                _ => None,
            },
            _ => None,
        }
    }
}

/// What a position names, its words borrowed from it: what [`Given`] keeps, read with no
/// allocation.
enum GivenWords<'a> {
    Default,
    Level(Level),
    Platform(&'a str),
    Scene,
    Profile(&'a str),
    Other(&'a str),
}

impl<'a> GivenWords<'a> {
    /// What `position` names.
    fn of(position: &'a str) -> Self {
        match crate::settings_target::first_word(position) {
            DEFAULT_SOURCE => Self::Default,
            "platform" => Self::Platform(
                position
                    .split(',')
                    .next()
                    .unwrap_or_default()
                    .trim_start_matches("platform")
                    .trim(),
            ),
            "scene" => Self::Scene,
            "profile" => Self::Profile(
                position
                    .split(' ')
                    .nth(PROFILE_SELECTOR_WORD)
                    .unwrap_or(position),
            ),
            _ => Level::of_position(position).map_or(Self::Other(position), Self::Level),
        }
    }
}

/// What a line says under its sentence after a write of the window: a value a stronger level
/// masks, a write refused, a file changed on the disk (REG-14: never without effect in silence).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LineNote {
    /// The value written at `written` does not apply here: the position `by` gives `value`.
    Masked {
        /// The level the value is written at.
        written: Level,
        /// The value written, in words: what « Write for this project » writes there.
        words: Box<str>,
        /// Whether the value was kept (applied); a value foreseen and never kept is forgotten
        /// with what waited for Apply.
        kept: bool,
        /// The position that wins over it, as the host says it.
        by: Box<str>,
        /// Its value.
        value: Box<str>,
    },
    /// The write was refused: why, as the host says it.
    Refused(Box<str>),
    /// The file had changed on the disk since the host read it: the value is written over it, its
    /// changes kept.
    ChangedOnDisk,
    /// Another writer changed the value of the session before the window kept it: the window's
    /// value is written straight at this level, the other's left in the session.
    SessionChanged(Level),
}

/// A line of the engine, made at the opening from the schema.
#[derive(Debug)]
struct Line {
    name: Box<str>,
    kind: LineKind,
    /// The shape of its value, of a line of [`LineKind::Shaped`].
    shape: Option<Shape>,
    range: Option<(f64, f64)>,
    /// The bounds of a whole number, read whole from the schema: what a value written is checked
    /// against, exactly.
    whole_range: Option<(i128, i128)>,
    choices: Box<[&'static str]>,
    help: Arc<str>,
    category: Option<&'static str>,
    /// The levels the window writes it at (`x-t3dd-sources`).
    admits: Admits,
    /// What it declares beyond its kind: its title, its unit, its lock, when it takes effect (the
    /// build fixing it, the window writes it at no level), its module.
    declared: Declared,
    /// What the host says of it now beyond its value: its module on or off, a value waiting for a
    /// reload, the limit of the device, its whole provenance once asked.
    live: Live,
    /// Whether the editor's host puts it in force ([`APPLIED_MODULES`]).
    applied: bool,
    value: Option<SettingValue>,
    /// Whether a source other than its default gives its value.
    changed: bool,
    /// What gives its value.
    given: Given,
    /// The version of the value it holds: an older event or answer is left
    /// ([`crate::settings_target::newer`]); and the call that gave it (`invocation_word`), whose
    /// own events of that version say what the line holds.
    version: u64,
    answered_by: u64,
    /// The version of the window's last write of the trial (its answer's, else the one the line held
    /// when it was sent, kept in `sent_at`): a change of the line newer than it, before the value is
    /// kept, is another writer's.
    trial_version: Option<u64>,
    sent_at: u64,
    /// Another call changed the line in the pass of the window's write of the trial (one number
    /// a pass): another writer's, said at the keeping.
    other_wrote: bool,
    /// The generation of its dry runs, moved by a new gesture and by what forgets the value that
    /// waited: the answer of a dry run of a generation gone is left.
    foresee_generation: u32,
    /// The value the window gave the session to keep at the end of its gesture: what the session
    /// must still hold when the window keeps it.
    kept: Option<SettingValue>,
    /// The words of the value a dry run is in flight for, and the dry run asked meanwhile: one in
    /// flight a line, the last asked next.
    foreseen: Option<Box<str>>,
    foresee_next: Option<(Box<str>, Level)>,
    /// Whether its note is the refusal of a value foreseen, never written: it goes with that value.
    refusal_foreseen: bool,
    /// Its gesture: the call in flight, the value waiting, the keeping at its end.
    gesture: LineGesture,
    /// What it says after a write of the window.
    note: Option<LineNote>,
}

impl Line {
    /// Whether the build fixes it: the window writes it at no level.
    fn build(&self) -> bool {
        matches!(self.declared.effect, Effect::Build(_))
    }

    /// What the line `old`, of the schema before, holds and does carried over to this line of
    /// the same setting in a new schema: its value, its version, its gesture, its note, what
    /// waited; the declaration is the new one's.
    fn carry_from(&mut self, old: Line) {
        self.value = old.value;
        self.changed = old.changed;
        self.given = old.given;
        self.version = old.version;
        self.answered_by = old.answered_by;
        self.trial_version = old.trial_version;
        self.sent_at = old.sent_at;
        self.other_wrote = old.other_wrote;
        self.kept = old.kept;
        self.foreseen = old.foreseen;
        self.foresee_next = old.foresee_next;
        self.foresee_generation = old.foresee_generation;
        self.gesture = old.gesture;
        self.note = old.note;
        self.live = old.live;
        // What the line says of the state of its value, made again for its new declaration (its
        // effect, its module).
        self.live.settle(&self.declared);
    }

    /// What its dry runs were for is gone: the one asked next goes, and a dry run in flight
    /// answers for a generation gone.
    fn forget_foresee(&mut self) {
        self.foresee_next = None;
        self.foresee_generation = self.foresee_generation.wrapping_add(1);
    }
}

/// What the call under way of a switch does ([`Switching`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SwitchStep {
    /// `module.disable` in a dry run: which modules a reload turns off.
    Foresee,
    /// `module.disable`.
    Off,
    /// `module.enable`.
    On,
    /// `module.enable` in a dry run, its module not on yet: whether it waits for something missing,
    /// which its outcome does not say.
    Waits,
}

/// A module the window turns off to reload it, or one it turns on, until it is or is said not to
/// be: a reload makes one for each module it turns on again.
#[derive(Debug)]
struct Switching {
    number: u64,
    /// The line it was asked from, and the module of that line.
    line: Box<str>,
    module: Box<str>,
    step: SwitchStep,
    /// The module turned on; for a reload, those it turns off, in their order.
    names: Vec<String>,
    /// The invocation of the switch under way, none before the host took it, and when its outcome
    /// is read next; none while a call is in flight.
    invocation: Option<u64>,
    outcome_due: Option<std::time::Instant>,
}

/// What a call of the window in flight is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// A page of `setting.list`.
    Page,
    /// A write or a return of the line, and whether it is a write of the trial.
    Write(SettingKey, bool),
    /// The session read again before the values of the lines to keep at a level go to its file.
    Recheck(Level),
    /// The `setting.save` of the lines kept at a level.
    Saved(Level),
    /// The dry run of a write at a level of a file, of a generation of the dry runs of the line:
    /// whether a stronger level masks it.
    Foresee(SettingKey, Level, u32),
    /// The provenance of a line: what masks the value foreseen at a level (in a generation), or
    /// what would come back.
    Origin(SettingKey, Option<(Level, u32)>),
    /// A call for a line a new schema no longer has: its answer is left.
    Dropped,
    /// `setting.get` of the lines named, after events that carried no value.
    Read,
    /// A write of the line out of its gesture (the file of a platform): its answer read, the
    /// gesture left as it is.
    Settled(SettingKey),
    /// `setting.pending.list`: the values that wait for a reload.
    Pending,
    /// A call of the switch of this number ([`SwitchStep`]), or `module.get_switch_outcome`, which
    /// says what came of one not answered at once. By number, never by line: a module turned off
    /// may take its lines with it.
    Module(u64),
    /// `module.describe` of the module of the line: whether it may be reloaded.
    Describe(SettingKey),
    /// A reading a test waits on, its answer dropped ([`EngineSettings::fence`]).
    #[cfg(test)]
    Fence,
}

/// The latest copy of each set the editor follows, posted by the followers of the facade on the
/// thread of the host and read by the editor at a wake: lock-free, the latest only (a copy
/// replaced before it is read was never needed), several readers alike.
pub(crate) struct FollowBox {
    slots: Box<[ArcSwapOption<Box<dyn Any + Send + Sync>>]>,
    generation: AtomicU64,
}

impl FollowBox {
    /// A box for every set of `FOLLOWED`, empty: the followers post the resolved values.
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            slots: FOLLOWED.iter().map(|_| ArcSwapOption::empty()).collect(),
            generation: AtomicU64::new(0),
        })
    }

    /// The slot of the set `set`, none for a set not followed.
    fn slot(
        &self,
        set: &'static SettingSetDecl,
    ) -> Option<&ArcSwapOption<Box<dyn Any + Send + Sync>>> {
        FOLLOWED
            .iter()
            .position(|(held, ..)| core::ptr::eq(*held, set))
            .and_then(|rank| self.slots.get(rank))
    }

    /// Posts `values`, the copy of the set `set`.
    pub(crate) fn post(&self, set: &'static SettingSetDecl, values: Box<dyn Any + Send + Sync>) {
        if let Some(slot) = self.slot(set) {
            slot.store(Some(Arc::new(values)));
            self.generation.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Posts `values`, the copy of the set `set` the start resolved, only while no copy is posted:
    /// a newer copy a follower posted meanwhile is kept (one compare-and-swap on an empty slot).
    pub(crate) fn post_first(
        &self,
        set: &'static SettingSetDecl,
        values: Box<dyn Any + Send + Sync>,
    ) {
        let Some(slot) = self.slot(set) else {
            return;
        };
        let first = Arc::new(values);
        let mut posted = false;
        slot.rcu(|now| {
            posted = now.is_none();
            match now {
                Some(newer) => Some(Arc::clone(newer)),
                None => Some(Arc::clone(&first)),
            }
        });
        if posted {
            self.generation.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// How many copies were posted.
    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
}

/// How long the follower of a set waits before it copies, in milliseconds: a host that answers
/// slowly, for the tests that prove the window never waits for it (0: none).
#[cfg(test)]
pub(crate) static FOLLOW_DELAY_MS: AtomicU64 = AtomicU64::new(0);

/// The copy of the values of a set of type `T`, as the follower of the facade gives them.
fn copy<T: Reflect + Clone + Send + Sync + 'static>(
    values: &dyn Reflect,
) -> Option<Box<dyn Any + Send + Sync>> {
    #[cfg(test)]
    {
        let delay = FOLLOW_DELAY_MS.load(Ordering::Relaxed);
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay));
        }
    }
    value_as::<T>(values)
        .cloned()
        .map(|values| Box::new(values) as Box<dyn Any + Send + Sync>)
}

/// The entry of a followed set: its declaration, its type (for the categories of its fields), its
/// copier.
macro_rules! followed {
    ($ty:ty) => {
        (
            <$ty>::DECL,
            <$ty as Reflected>::TYPE_DESC,
            copy::<$ty> as Copier,
        )
    };
}

/// Fixed (structure): the count of the sets the editor follows, the editor's own, the controls' and
/// those of the module `system_ui`.
const FOLLOWED_SETS: usize = 38;

/// Fixed (structure): every set the editor follows, the editor's own, the controls' and those of the
/// module `system_ui`, in the order of [`FollowedSets`]: what it passes to the host and what the
/// host follows for it.
pub(crate) static FOLLOWED: [(&SettingSetDecl, &TypeDesc, Copier); FOLLOWED_SETS] = {
    use crate::settings as own;
    [
        followed!(own::EditorSettings),
        followed!(own::HistorySettings),
        followed!(own::ReadoutSettings),
        followed!(own::TooltipSettings),
        followed!(own::ClickSettings),
        followed!(own::WheelSettings),
        followed!(own::WindowSettings),
        followed!(own::WindowSizeSettings),
        followed!(own::ProjectSettings),
        followed!(own::FontSettings),
        followed!(own::PresentSettings),
        followed!(own::ViewSettings),
        followed!(own::MeasureSettings),
        followed!(crate::debug::settings::DebugSettings),
        followed!(own::NavigationSettings),
        followed!(own::CameraSettings),
        followed!(t3dd_system_ui::OsDialogSettings),
        followed!(t3dd_system_ui::NotificationSettings),
        followed!(t3dd_system_ui::PopupSettings),
        followed!(t3dd_system_ui::SystemUiSettings),
        followed!(t3dd_system_ui::ButtonsSettings),
        followed!(t3dd_system_ui::HeaderSettings),
        followed!(t3dd_system_ui::FullScreenSettings),
        followed!(t3dd_system_ui::MenuSettings),
        followed!(t3dd_system_ui::AppMenuSettings),
        followed!(own::ChartValues),
        followed!(own::ChartLightValues),
        followed!(own::ChartCompactValues),
        followed!(own::LookSettings),
        followed!(LookValues),
        followed!(t3dd_controls::variants::LightValues),
        followed!(t3dd_controls::variants::CompactValues),
        followed!(TextValues),
        followed!(own::EngineHostSettings),
        followed!(own::CalibratorSettings),
        followed!(own::SceneFileSettings),
        followed!(own::PreferencesSettings),
        followed!(t3dd_project_settings::VcsSettings),
    ]
};

/// Whether and when a page of `setting.list` refused by the main track of the host is asked again
/// from the first, at a look of the link ([`EngineSettings::serve`]); an asking that cannot be
/// played is not repeated before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageAgain {
    /// None waits: no page refused, or one refused by `setting.list` itself.
    No,
    /// Refused while the track was not open, or closed before it played the call: asked again once
    /// the track is open.
    TrackOpen,
    /// Refused `busy` (the queue of the track full, a burst of calls from a terminal or an agent):
    /// waits for a boundary of the track played, from which its delay counts
    /// ([`EngineSettings::boundary_played`]), never from the refusal, so that a delay of nothing
    /// never turns the loop while the queue stays full.
    Busy,
    /// Asked again once this instant has passed, the delay the track advises after a boundary
    /// played; the loop of the window wakes for it ([`EngineSettings::page_due`]).
    At(std::time::Instant),
}

/// The engine's settings as the editor reads them: the sets it follows, the lines of the window,
/// the link to the host, and what moved.
pub(crate) struct EngineSettings {
    followed: FollowedSets,
    follows: Arc<FollowBox>,
    /// The generation of the box last read.
    seen: u64,
    lines: Vec<Line>,
    /// The ranks of the lines, sorted by their names.
    by_name: Vec<u32>,
    /// The calls of the window not sent yet, each a dry run or not: sent at the next look of the
    /// link ([`Self::serve`]), in the same turn of the loop.
    outbox: VecDeque<(&'static str, Carried, Asked, bool)>,
    /// The arguments the steps of the lines are lent in, kept from one sending to the next.
    kept_steps: KeptSteps,
    /// The calls of the window in flight, by their invocation.
    asked: Vec<(InvocationId, Asked)>,
    /// Whether and when a page refused by the main track of the host, not by `setting.list`, is
    /// asked again from the first ([`PageAgain`]).
    page_again: PageAgain,
    /// Whether the main track of the host was open when the answers being read were taken: a
    /// refusal read while it was not came from the track.
    main_open: bool,
    /// The delay the main track advised when the answers being read were taken.
    busy_retry: std::time::Duration,
    /// Why there is no host, when there is none: none when a host serves the editor (its link is
    /// the window's, `EngineHostLink`, kept beside these settings by the loop of the editor, never
    /// in the session, which threads read).
    absent: Option<String>,
    /// Whether the module `system_ui` is on (`module.system_ui.initial_state`), as the host
    /// resolved it at its start; as its manifest says without a host.
    pub(crate) system_ui_on: bool,
    /// How many times a value of a line moved: what reads the lines reads them again only then.
    version: u64,
    /// The lines whose events carried no value, read again by one `setting.get` once the events
    /// are read: one call for a burst, each line once.
    reread: Vec<SettingKey>,
    /// Why the lines of the engine could not be made from the schema, when they could not.
    unreadable: Option<String>,
    /// The writes the host refused since they were last taken, each with its setting and why:
    /// said in the log of the window ([`Self::take_refused`]).
    refused: Vec<(Box<str>, Box<str>)>,
    /// How many times the schema came ([`Self::schema_version`]).
    schema_version: u64,
    /// Whether the schema of the host that serves now came.
    schema_came: bool,
    /// Whether a line admits Global (`all_projects`): the host has its source, and the window
    /// offers it.
    all_projects: bool,
    /// The target the window chose, as soon as it chose it: what it writes by, before the host
    /// answers, until a newer value of the host's comes; and whether the window chose one, which
    /// its close takes back from the session.
    chosen: Option<WindowTarget>,
    chose_here: bool,
    /// The lines whose values go to the file of a level, in one save a level at a time.
    saving: Vec<(Level, Vec<SettingKey>)>,
    /// The lines whose gesture is to be kept at a level: what [`Self::keep_ready`] walks, never
    /// every line (DEC-080).
    keeping: Vec<SettingKey>,
    /// The line of `editor.settings.save_target`.
    target_key: Option<SettingKey>,
    /// How many readings of `setting.pending.list` were taken: the mark of the last.
    pending_reads: u64,
    /// The modules a value waits for, each whether it may be reloaded once its description is
    /// read (none while it is asked).
    reloadable: Vec<(Box<str>, Option<bool>)>,
    /// The modules the window turns on or off, and how many it has: the number of the last.
    switching: Vec<Switching>,
    switches: u64,
}

/// The lines of the window made from the schema of the host, sorted by their names: made on the
/// thread of the host, off the way to the first image.
pub(crate) struct Schema {
    lines: Vec<Line>,
    by_name: Vec<u32>,
}

/// The lines of the schema `text` (`setting.get_schema`, JSON Schema 2020-12, its full form), in the
/// order of the registry of the host: the rank of a line is the key of its setting there.
pub(crate) fn schema_of(text: &str) -> Result<Schema, String> {
    let document: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| format!("the schema of the settings: {error}"))?;
    let defs = document
        .get("$defs")
        .and_then(serde_json::Value::as_object)
        .ok_or("the schema of the settings defines no setting")?;
    let choices = declared_fields()?;
    let lines: Vec<Line> = defs
        .iter()
        .map(|(name, entry)| line_of(name, entry, choices))
        .collect();
    let mut by_name: Vec<u32> = (0..lines.len())
        .filter_map(|rank| u32::try_from(rank).ok())
        .collect();
    by_name.sort_by(|a, b| {
        let name = |rank: &u32| lines.get(*rank as usize).map_or("", |line| &*line.name);
        name(a).cmp(name(b))
    });
    Ok(Schema { lines, by_name })
}

/// Reads the schema of the host `commands` serves by a source of calls of its own, on the thread
/// of the host, and makes its lines.
pub(crate) fn read_schema(
    commands: &t3dd_command::Registry,
    source: &mut t3dd_command::LocalSource,
) -> Result<Schema, String> {
    let envelope = source
        .call(
            commands,
            t3dd_command::CallRequest::json(SCHEMA_CALL.0, SCHEMA_CALL.1),
        )
        .ready()
        .ok_or("the schema of the settings did not come at once")?;
    let schema = envelope.result_as::<SchemaResult>().ok_or_else(|| {
        let why = envelope.error.as_ref().map(ToString::to_string);
        format!(
            "the schema of the settings has no text: {}",
            why.as_deref().unwrap_or("no error said")
        )
    })?;
    schema_of(&schema.schema)
}

/// The call that reads the schema, and its arguments: every sentence of every setting.
const SCHEMA_CALL: (&str, &str) = ("setting.get_schema", r#"{"format":"full"}"#);

impl std::fmt::Debug for EngineSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineSettings")
            .field("lines", &self.lines.len())
            .field("absent", &self.absent)
            .finish_non_exhaustive()
    }
}

impl EngineSettings {
    /// The settings of an editor with no host, the values the command line gives (`given`) written
    /// in the sets it follows: what it runs on (D11).
    pub(crate) fn without_host_given(absent: String, given: &[(&str, String)]) -> Self {
        let mut settings = Self::without_host(absent);
        for (name, words) in given {
            settings.followed.give(name, words);
        }
        settings
    }

    /// The settings of an editor with no host: its sets at their declared defaults, no line of the
    /// engine, and why (`absent`), which the window says.
    pub(crate) fn without_host(absent: String) -> Self {
        Self {
            followed: FollowedSets::default(),
            follows: FollowBox::new(),
            seen: 0,
            lines: Vec::new(),
            by_name: Vec::new(),
            outbox: VecDeque::new(),
            kept_steps: KeptSteps::default(),
            asked: Vec::new(),
            page_again: PageAgain::No,
            main_open: false,
            busy_retry: std::time::Duration::ZERO,
            absent: Some(absent),
            system_ui_on: crate::engine_host::SYSTEM_UI.initial_state.development,
            version: 0,
            reread: Vec::new(),
            unreadable: None,
            refused: Vec::new(),
            schema_version: 0,
            schema_came: false,
            all_projects: false,
            chosen: None,
            chose_here: false,
            saving: Vec::new(),
            keeping: Vec::new(),
            target_key: None,
            pending_reads: 0,
            reloadable: Vec::new(),
            switching: Vec::new(),
            switches: 0,
        }
    }

    /// The settings read from the host `link` serves: the sets the editor follows as the start
    /// resolved them, the lines of the window from the schema, the first page of the values asked.
    /// At the opening: it allocates.
    pub(crate) fn of_host(follows: Arc<FollowBox>) -> Self {
        let mut settings = Self::without_host(String::new());
        settings.follows = follows;
        settings.take_follows();
        settings.absent = None;
        settings
    }

    /// The host stops, for `why`, which the window says: no line of the engine any more, a write
    /// refused. The sets the editor follows keep what they hold.
    pub(crate) fn leave_host(&mut self, why: String) {
        let next = Self {
            followed: std::mem::take(&mut self.followed),
            // They go on: what reads the settings again when one moved sees that it did.
            version: self.version + 1,
            schema_version: self.schema_version + 1,
            pending_reads: self.pending_reads,
            switches: self.switches,
            ..Self::without_host(why)
        };
        *self = next;
    }

    /// Another host serves the editor, on `follows`, in place of the one it left
    /// ([`Self::leave_host`]): its values taken, its schema and its first page to come;
    /// `system_ui_on`, whether its module `system_ui` is on.
    pub(crate) fn serve_on(&mut self, follows: Arc<FollowBox>, system_ui_on: bool) {
        self.leave_host(String::new());
        self.absent = None;
        self.follows = follows;
        self.system_ui_on = system_ui_on;
        self.take_follows();
    }

    /// Why the window has no line of the engine because the editor has no host, if it has none.
    pub(crate) fn absent(&self) -> Option<&str> {
        self.absent.as_deref()
    }

    /// Why the lines of the engine could not be made from the schema of the host, if they could
    /// not: the host runs, the window says it cannot show its settings.
    pub(crate) fn unreadable(&self) -> Option<&str> {
        self.unreadable.as_deref()
    }

    /// Takes the schema the thread of the host read, once it came: the lines made, the values
    /// asked.
    fn take_schema(&mut self, link: &mut EngineHostLink) {
        if let Some(read) = link.take_schema() {
            self.took_schema(read);
        }
    }

    /// The lines of the schema read installed, or why they could not be made.
    fn took_schema(&mut self, read: Result<Schema, String>) {
        self.schema_version += 1;
        self.schema_came = true;
        match read {
            Ok(schema) => self.install(schema),
            Err(why) => {
                self.unreadable = Some(why);
                self.version += 1;
            }
        }
    }

    /// How long the editor waits for the end of its host: the budget the host holds for the files
    /// of the person (`engine.stop.user_files_budget_ms`, a budget the project or the session sets
    /// comprised) and the margin of the editor (`editor.engine_host.stop_margin_ms`, the command
    /// line before the person's file), both as the host resolves them now. The margin is read from
    /// the set the editor follows; the budget, from its line as the window keeps it (its page, its
    /// events). When the window has not read it yet (a host started again at once, a close before
    /// the first page), its schema and its page are waited for through `link`, asleep, at most
    /// `wait`; past it, or without a host, the declared defaults.
    pub(crate) fn stop_wait(
        &mut self,
        link: Option<&mut EngineHostLink>,
        wait: std::time::Duration,
        turn: &mut dyn FnMut(),
    ) -> std::time::Duration {
        self.take_follows();
        if let Some(link) = link
            && self.stop_budget().is_none()
        {
            let until = std::time::Instant::now() + wait;
            if self.schema_pending()
                && let Some(read) = link.wait_schema(wait)
            {
                self.took_schema(read);
            }
            // Its line known, its value asked with the first page: the answer waited for.
            while self.key(StopSettings::USER_FILES_BUDGET_MS_NAME).is_some()
                && self.stop_budget().is_none()
            {
                if std::time::Instant::now() >= until {
                    break;
                }
                // What the window asks is asked first, then the main track the window holds, if
                // it holds one, played: the call crosses it to the host before the wait for its
                // answer.
                self.serve(link);
                turn();
                // The boundary `turn` played: a page refused `busy` counts its delay from it, and
                // the wait ends at its due, when that comes first.
                self.boundary_played();
                if self.stop_budget().is_some() {
                    break;
                }
                let wake_at = self.page_due().map_or(until, |due| due.min(until));
                if !link.wait_wake(wake_at) && wake_at == until {
                    break;
                }
            }
        }
        self.stop_bound_now()
    }

    /// The budget of the stop of the host for the files of the person, as the window read it.
    fn stop_budget(&self) -> Option<u32> {
        match self.value(self.key(StopSettings::USER_FILES_BUDGET_MS_NAME)?)? {
            SettingValue::Unsigned(budget) => u32::try_from(*budget).ok(),
            _ => None,
        }
    }

    /// [`Self::stop_wait`] from the values as the window holds them.
    pub(crate) fn stop_bound_now(&self) -> std::time::Duration {
        crate::engine_host::stop_bound((
            self.stop_budget(),
            Some(self.followed.engine_host.now().stop_margin_ms),
        ))
    }

    /// Whether a host serves the editor and its schema has not come yet: the lines of the engine
    /// are still to come.
    pub(crate) fn schema_pending(&self) -> bool {
        self.absent.is_none() && !self.schema_came
    }

    /// How many times the schema came (its lines, or why it could not be read): a window opened
    /// before it makes its lines again when it moved.
    pub(crate) fn schema_version(&self) -> u64 {
        self.schema_version
    }

    /// The lines of `schema` installed, the first page of their values asked.
    fn install(&mut self, schema: Schema) {
        self.all_projects = schema
            .lines
            .iter()
            .any(|line| line.admits.level(Level::AllProjects));
        let old = std::mem::replace(&mut self.lines, schema.lines);
        self.by_name = schema.by_name;
        self.target_key = self.key(SettingsWindowSettings::SAVE_TARGET_NAME);
        // A schema come after the window opened: what each line still declared held and did goes
        // on, under its new key.
        if !old.is_empty() {
            let mut moved: Vec<Option<SettingKey>> = Vec::with_capacity(old.len());
            for line in old {
                let key = self.key(&line.name);
                if let Some(new) = key.and_then(|key| self.lines.get_mut(key.index())) {
                    new.carry_from(line);
                }
                moved.push(key);
            }
            self.rekey(&moved);
        }
        self.version += 1;
        self.ask_page(None);
    }

    /// The keys the window holds, of the schema before, given their keys in the new one
    /// (`moved`, by the rank before): a line gone leaves its keeping, its reading, its save, and
    /// the answers of its calls.
    fn rekey(&mut self, moved: &[Option<SettingKey>]) {
        let to = |key: SettingKey| moved.get(key.index()).copied().flatten();
        let asked = |asked: Asked| match asked {
            Asked::Write(key, trial) => {
                to(key).map_or(Asked::Dropped, |key| Asked::Write(key, trial))
            }
            Asked::Settled(key) => to(key).map_or(Asked::Dropped, Asked::Settled),
            Asked::Foresee(key, level, generation) => {
                to(key).map_or(Asked::Dropped, |key| Asked::Foresee(key, level, generation))
            }
            Asked::Origin(key, masked) => {
                to(key).map_or(Asked::Dropped, |key| Asked::Origin(key, masked))
            }
            Asked::Describe(key) => to(key).map_or(Asked::Dropped, Asked::Describe),
            other => other,
        };
        for (_, waiting) in &mut self.asked {
            *waiting = asked(*waiting);
        }
        for (_, _, waiting, _) in &mut self.outbox {
            *waiting = asked(*waiting);
        }
        // The step of a line gone is not sent: its arguments are written from its line.
        self.outbox.retain_mut(|(_, carried, _, _)| match carried {
            Carried::Step(key, _) => to(*key).map(|new| *key = new).is_some(),
            Carried::Json(_) => true,
        });
        // In place: a key gone leaves, the others take their new keys.
        let remap = |keys: &mut Vec<SettingKey>| {
            keys.retain_mut(|key| to(*key).map(|new| *key = new).is_some());
        };
        remap(&mut self.keeping);
        remap(&mut self.reread);
        for (_, keys) in &mut self.saving {
            remap(keys);
        }
    }

    /// Takes `schema` as the host's, at once: what a test does of a schema come after the window
    /// opened.
    #[cfg(test)]
    pub(crate) fn take_schema_now(&mut self, schema: Schema) {
        self.took_schema(Ok(schema));
    }

    /// Reads the schema now, on the calling thread: what a test does, on the host of its program.
    #[cfg(test)]
    pub(crate) fn read_schema_now(&mut self, link: &mut EngineHostLink) {
        let read = link.read_schema_now();
        self.took_schema(read);
        self.flush(link);
    }

    /// The settings of the editor of the domain `editor` as they stand: what the commands and the
    /// keys read when they play.
    pub(crate) fn editor(&self) -> &EditorSettings {
        self.followed.editor.now()
    }

    /// Every set of the editor and of the controls as it stands, and how many times it changed.
    pub(crate) fn followed(&self) -> &FollowedSets {
        &self.followed
    }

    /// The settings of the text of the controls as they stand.
    pub(crate) fn text(&self) -> &TextValues {
        self.followed.text.now()
    }

    /// How many times the settings of the text of the controls changed since the opening: the
    /// text of the editor takes them again only when it moved.
    pub(crate) fn text_version(&self) -> u64 {
        self.followed.text.version()
    }

    /// How many times a value of a line of the engine moved: what reads them reads them again only
    /// when it moved.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The count of the lines of the engine.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.lines.len()
    }

    /// The names of every setting, in the order of the host's registry.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> + '_ {
        self.lines.iter().map(|line| &*line.name)
    }

    /// The key of `name`, if the host declares it: the rank of its line.
    pub(crate) fn key(&self, name: &str) -> Option<SettingKey> {
        let found = self
            .by_name
            .binary_search_by(|rank| self.line_name(*rank).cmp(name))
            .ok()?;
        self.by_name.get(found).copied().map(SettingKey)
    }

    /// The name of the line of rank `rank`.
    fn line_name(&self, rank: u32) -> &str {
        self.lines.get(rank as usize).map_or("", |line| &*line.name)
    }

    /// The key of every line, in the order of their ranks.
    fn keys(&self) -> impl Iterator<Item = SettingKey> + use<> {
        (0..self.lines.len()).filter_map(|rank| u32::try_from(rank).ok().map(SettingKey))
    }

    /// The names of the lines `keys`, as the arguments of a command list them (`names`).
    fn names_json(&self, keys: &[SettingKey]) -> serde_json::Value {
        keys.iter().map(|key| self.line_name(key.0)).collect()
    }

    fn line(&self, key: SettingKey) -> Option<&Line> {
        self.lines.get(key.index())
    }

    /// What `key` holds.
    pub(crate) fn kind(&self, key: SettingKey) -> Option<LineKind> {
        self.line(key).map(|line| line.kind)
    }

    /// The bounds of the number `key` holds, if it has some.
    pub(crate) fn range(&self, key: SettingKey) -> Option<(f64, f64)> {
        self.line(key)?.range
    }

    /// The value of `key` now, common to every world, once the host gave it.
    pub(crate) fn value(&self, key: SettingKey) -> Option<&SettingValue> {
        self.line(key)?.value.as_ref()
    }

    /// Whether a source other than its default gives `key` its value: the line is « modified ».
    pub(crate) fn changed(&self, key: SettingKey) -> bool {
        self.line(key).is_some_and(|line| line.changed)
    }

    /// The sentence of its declaration (in English: the engine's own), or none.
    pub(crate) fn help(&self, key: SettingKey) -> Arc<str> {
        self.line(key)
            .map_or_else(|| Arc::from(""), |line| Arc::clone(&line.help))
    }

    /// The title the set of the domain `domain` the editor declares or follows gives
    /// (`editor(title = …)`), or none for a domain of neither: read from their types, never from
    /// the registry.
    pub(crate) fn set_title(domain: &str) -> Option<&'static str> {
        described_sets()
            .find(|(set, _)| set.domain == domain)
            .and_then(|(_, desc)| desc.texts.title())
    }

    /// The category the declaration of `key` gives (`appearance`, `text_memory`…), for a setting
    /// of the editor or of the controls; none otherwise (demand B of §13.5 brings them to the
    /// schema).
    pub(crate) fn category(&self, key: SettingKey) -> Option<&'static str> {
        self.line(key)?.category
    }

    /// Why the window greys the line of `key`, if it does: the build fixes it, or no level the
    /// window writes takes it (a platform or a scene alone); else the host does not put it in
    /// force, and a value written would change nothing yet. Said on the line and by
    /// `editor.unbuilt.list`, never in silence.
    pub(crate) fn greyed(&self, key: SettingKey) -> Option<crate::labels::Label> {
        let line = self.line(key)?;
        if line.build() {
            Some(crate::labels::Label::SetFixedByBuild)
        } else if !line.admits.any() {
            Some(crate::labels::Label::SetByPlatformOrScene)
        } else {
            (!line.applied).then_some(crate::labels::Label::SetNotAppliedYet)
        }
    }

    /// Every setting the window greys, by its name, and why ([`Self::greyed`]).
    pub(crate) fn all_greyed(&self) -> impl Iterator<Item = (&str, crate::labels::Label)> + '_ {
        self.keys()
            .filter_map(|key| Some((self.line_name(key.0), self.greyed(key)?)))
    }

    /// The shape of the value `key` holds, of a line of [`LineKind::Shaped`].
    pub(crate) fn shape(&self, key: SettingKey) -> Option<&Shape> {
        self.line(key)?.shape.as_ref()
    }

    /// The names of the choices `key` holds, in the order of their ranks.
    pub(crate) fn choices(&self, key: SettingKey) -> &[&'static str] {
        self.line(key).map_or(&[], |line| &line.choices)
    }

    /// The writes the host refused since the last take, each with its setting and why.
    pub(crate) fn take_refused(&mut self) -> std::vec::Drain<'_, (Box<str>, Box<str>)> {
        self.refused.drain(..)
    }

    /// Whether the window writes `key`: at some level, the build not fixing it.
    pub(crate) fn settable(&self, key: SettingKey) -> bool {
        self.line(key)
            .is_some_and(|line| !line.build() && line.admits.any())
    }

    /// The level a command, a terminal or a test writes `key` at by [`Self::set`]: the session,
    /// else the file of the player of this project; none for a setting neither admits.
    fn direct_level(line: &Line) -> Option<Level> {
        if line.build() {
            return None;
        }
        [Level::Trial, Level::Player]
            .into_iter()
            .find(|level| line.admits.level(*level))
    }

    /// The line of `name` and the level [`Self::set`] writes it at; refused for a name no setting
    /// has, or one written at neither.
    fn direct_line(&self, name: &str) -> Result<(SettingKey, Level), Refusal> {
        if self.absent.is_some() {
            return Err(Refusal::NoHost);
        }
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        let level = self
            .line(key)
            .and_then(Self::direct_level)
            .ok_or(Refusal::Fixed)?;
        Ok((key, level))
    }

    /// The value the words `words` give `key` (`true`, a number, the rank of a choice, a text), as
    /// its line holds it; refused if they do not fit its kind or its bounds. A whole number is
    /// checked against bounds read whole from the schema, never through a decimal. Allocates
    /// nothing but for a text.
    fn value_of_words(&self, key: SettingKey, words: &str) -> Result<SettingValue, Refusal> {
        /// Words that do not read as the kind of the setting.
        fn unfit<E>(_: E) -> Refusal {
            Refusal::Unfit
        }
        let line = self.line(key).ok_or(Refusal::Unknown)?;
        let within_whole = |number: i128| {
            line.whole_range
                .is_none_or(|(least, most)| (least..=most).contains(&number))
        };
        let value = match line.kind {
            LineKind::Bool => SettingValue::Bool(words.parse().map_err(unfit)?),
            LineKind::Choice | LineKind::MaybeChoice => {
                let rank: usize = words.parse().map_err(unfit)?;
                if rank >= line.choices.len() {
                    return Err(Refusal::Unfit);
                }
                SettingValue::Choice(u16::try_from(rank).map_err(unfit)?)
            }
            LineKind::Whole { signed: true } => {
                let number: i64 = words.parse().map_err(unfit)?;
                within_whole(i128::from(number))
                    .then_some(SettingValue::Signed(number))
                    .ok_or(Refusal::Unfit)?
            }
            LineKind::Whole { signed: false } => {
                let number: u64 = words.parse().map_err(unfit)?;
                within_whole(i128::from(number))
                    .then_some(SettingValue::Unsigned(number))
                    .ok_or(Refusal::Unfit)?
            }
            LineKind::Decimal => {
                let number: f64 = words.parse().map_err(unfit)?;
                let within = line
                    .range
                    .is_none_or(|(least, most)| (least..=most).contains(&number));
                (number.is_finite() && within)
                    .then_some(SettingValue::Float(number))
                    .ok_or(Refusal::Unfit)?
            }
            LineKind::WideWhole { signed } => wide_digits(signed, words).ok_or(Refusal::Unfit)?,
            LineKind::Text => SettingValue::Text(Box::from(words)),
            // Its JSON; or its bare words, for a value written as a text (a rate, a folder).
            LineKind::Shaped => {
                let shape = line.shape.as_ref().ok_or(Refusal::Unfit)?;
                let quoted = || serde_json::Value::from(words).to_string();
                let json = [Cow::Borrowed(words), Cow::Owned(quoted())]
                    .into_iter()
                    .find(|json| shape.admits(json))
                    .ok_or(Refusal::Unfit)?;
                SettingValue::Text(Box::from(json))
            }
            LineKind::Other => return Err(Refusal::Unfit),
        };
        Ok(value)
    }

    /// Gives `name` the value the words `words` say, in the session of the host, at once (in the
    /// file of the player of this project for a setting the session does not admit): what a
    /// command, a terminal or a test writes. The answer comes later and updates its line. Refused
    /// now when the name, the line or the words do not fit; never waits. A value given while
    /// another of its line is in flight waits in the place of its line, the last one replacing the
    /// one before, with no allocation (a scalar): the call is written only when it is sent.
    pub(crate) fn set(&mut self, name: &str, words: &str) -> Result<(), Refusal> {
        let (key, level) = self.direct_line(name)?;
        let value = self.value_of_words(key, words)?;
        self.restart(key);
        self.give(key, Step::Write(level, value));
        Ok(())
    }

    /// A new gesture on the line `key`: what the one before was to keep is forgotten.
    fn restart(&mut self, key: SettingKey) {
        self.gesture(key, |line| {
            line.gesture.restart();
            line.kept = None;
            line.trial_version = None;
            line.other_wrote = false;
        });
    }

    /// Does `act` to the line `key` and its gesture; the lines to keep ([`Self::keeping`]) follow
    /// what its keeping became.
    fn gesture<R>(&mut self, key: SettingKey, act: impl FnOnce(&mut Line) -> R) -> Option<R> {
        let line = self.lines.get_mut(key.index())?;
        let before = line.gesture.keeping().is_some();
        let done = act(line);
        let after = line.gesture.keeping().is_some();
        if before != after {
            if after {
                self.keeping.push(key);
            } else {
                self.keeping.retain(|kept| *kept != key);
            }
        }
        Some(done)
    }

    /// A value the program gives `name` (the project opened, a list of a panel, the self-test), or
    /// takes back (`None`): in the session ([`Self::set`], [`Self::reset`]), never in a file, whatever
    /// the target of the window.
    pub(crate) fn give_from_program(
        &mut self,
        name: &str,
        words: Option<&str>,
    ) -> Result<(), Refusal> {
        match words {
            Some(words) => self.set(name, words),
            None => self.reset(name),
        }
    }

    /// Clears the value [`Self::set`] gives `name`: what is under shows again, once the host
    /// answers.
    pub(crate) fn reset(&mut self, name: &str) -> Result<(), Refusal> {
        let (key, level) = self.direct_line(name)?;
        self.give(key, Step::Clear(level));
        Ok(())
    }

    /// The target chosen at the head of the window: the one the window chose, at once; else
    /// `editor.settings.save_target` as the host holds it; « auto » until its line is read.
    pub(crate) fn target(&self) -> WindowTarget {
        self.chosen
            .or_else(|| self.host_target())
            .unwrap_or_default()
    }

    /// The target `editor.settings.save_target` gives as the host holds it, once its line is read.
    fn host_target(&self) -> Option<WindowTarget> {
        let chosen = self
            .key(SettingsWindowSettings::SAVE_TARGET_NAME)
            .and_then(|key| {
                let line = self.line(key)?;
                match line.value.as_ref()? {
                    SettingValue::Choice(rank) => line.choices.get(usize::from(*rank)).copied(),
                    _ => None,
                }
            })?;
        TARGETS
            .into_iter()
            .find(|target| target_words(*target) == chosen)
    }

    /// Whether the host has the source Global: a line admits it, and the window offers it.
    pub(crate) fn has_all_projects(&self) -> bool {
        self.all_projects
    }

    /// Where a value of `key` given in the window goes for the target chosen: its level, and
    /// whether it is the one the target means (else the line says where); none for a setting the
    /// window writes at no level.
    pub(crate) fn placed(&self, key: SettingKey) -> Option<Placed> {
        self.placed_for(key, self.target())
    }

    /// What gives the value of `key`.
    pub(crate) fn given(&self, key: SettingKey) -> Option<&Given> {
        Some(&self.line(key)?.given)
    }

    /// What the line of `key` says after a write of the window, if anything.
    pub(crate) fn note(&self, key: SettingKey) -> Option<&LineNote> {
        self.line(key)?.note.as_ref()
    }

    /// What would give the value of `key` if the level that gives it went, and that value, once
    /// read ([`Self::ask_origin`]).
    pub(crate) fn would_return(&self, key: SettingKey) -> Option<(&str, &str)> {
        let back = self.line(key)?.live.origin()?.would_return.as_ref()?;
        Some((&back.position, &back.value))
    }

    /// What the line of `key` declares beyond its kind.
    pub(crate) fn declared(&self, key: SettingKey) -> Option<&Declared> {
        Some(&self.line(key)?.declared)
    }

    /// The whole provenance of the value of `key`, once read ([`Self::ask_origin`]), and the limit
    /// of the device on it.
    pub(crate) fn origin(&self, key: SettingKey) -> Option<(&Origin, Option<&Limit>)> {
        let live = &self.line(key)?.live;
        Some((live.origin()?, live.limit.as_ref()))
    }

    /// How many times the provenance of `key` changed (read, or gone with its value): a bubble
    /// composed for one count is not composed again for it.
    pub(crate) fn origin_count(&self, key: SettingKey) -> u32 {
        self.line(key).map_or(0, |line| line.live.origin_count())
    }

    /// What the line of `key` says of the state of its value, when the window has no note of its
    /// own for it: a reload awaited, its module off, a limit.
    pub(crate) fn state_note(&self, key: SettingKey) -> Option<&StateNote> {
        self.line(key)?.live.note.as_ref()
    }

    /// Switches the module that declares `name` as `act` says: reloads it, for a value that waits
    /// for it, or turns it on (`module.enable`). A reload turns it off with the modules that
    /// require it (`module.disable`, `cascade`), then turns each on again, in the reverse order.
    pub(crate) fn switch_module(&mut self, name: &str, act: StateAct) -> Result<(), Refusal> {
        if self.absent.is_some() {
            return Err(Refusal::NoHost);
        }
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        let line = self.line(key).ok_or(Refusal::Unknown)?;
        let module = line.declared.module.clone();
        // Switched already: its end is followed, asked once.
        if self.switching.iter().any(|known| known.module == module) {
            return Ok(());
        }
        // What a reload turns off is read first: an outcome that fails, undone by someone who turns
        // the module on meanwhile, does not name the modules it left off.
        let (step, names) = match act {
            StateAct::ReloadModule => (SwitchStep::Foresee, Vec::new()),
            StateAct::TurnOn => (SwitchStep::On, vec![module.to_string()]),
        };
        self.start_switch((name.into(), module), names, step);
        Ok(())
    }

    /// Begins a switch at `step`, for the line and the module `of`.
    fn start_switch(&mut self, of: (Box<str>, Box<str>), names: Vec<String>, step: SwitchStep) {
        self.switches += 1;
        let (line, module) = of;
        self.switching.push(Switching {
            number: self.switches,
            line,
            module,
            step,
            names,
            invocation: None,
            outcome_due: None,
        });
        self.call_switch(self.switching.len() - 1, step);
    }

    /// Plays `step` of the switch at `at`.
    fn call_switch(&mut self, at: usize, step: SwitchStep) {
        let Some(switching) = self.switching.get_mut(at) else {
            return;
        };
        switching.step = step;
        let asked = Asked::Module(switching.number);
        let off = serde_json::json!({ "name": &*switching.module, "cascade": true });
        let on = serde_json::json!({ "name": switching.names.first() });
        match step {
            SwitchStep::Foresee => self.call_dry("module.disable", off.to_string(), asked),
            SwitchStep::Off => self.call("module.disable", off.to_string(), asked),
            SwitchStep::On => self.call("module.enable", on.to_string(), asked),
            SwitchStep::Waits => self.call_dry("module.enable", on.to_string(), asked),
        }
    }

    /// Asks what came of the switches whose outcome is due (`module.get_switch_outcome`).
    fn ask_outcomes(&mut self) {
        let now = std::time::Instant::now();
        let mut due = Vec::new();
        for switching in &mut self.switching {
            if switching.outcome_due.take_if(|at| *at <= now).is_some() {
                due.extend(switching.invocation.map(|call| (switching.number, call)));
            }
        }
        for (number, invocation) in due {
            let args = serde_json::json!({ "invocation": invocation.to_string() }).to_string();
            self.call("module.get_switch_outcome", args, Asked::Module(number));
        }
    }

    /// When the loop of the window wakes for what it asks the host again: a page refused, the
    /// outcome of a switch; none when nothing waits.
    pub(crate) fn wake_due(&self) -> Option<std::time::Instant> {
        let outcomes = self.switching.iter().filter_map(|known| known.outcome_due);
        outcomes.chain(self.page_due()).min()
    }

    /// The line of `name` the window writes, with its value of the words `words`.
    fn written_line(&self, name: &str, words: &str) -> Result<(SettingKey, SettingValue), Refusal> {
        if self.absent.is_some() {
            return Err(Refusal::NoHost);
        }
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        if !self.settable(key) {
            return Err(Refusal::Fixed);
        }
        Ok((key, self.value_of_words(key, words)?))
    }

    /// The window gives `name` the value the words `words` say, at the end of a gesture, kept at
    /// the level the target chosen places it at ([`Self::apply`] of one line). The level written;
    /// refused now as [`Self::set`].
    #[cfg(test)]
    pub(crate) fn write(&mut self, name: &str, words: &str) -> Result<Level, Refusal> {
        self.apply(&[(name, words)])
            .pop()
            .unwrap_or(Err(Refusal::Unknown))
    }

    /// The window gives each line of `values` its value in words, at the end of a gesture (Apply,
    /// OK), each kept at the level the target chosen places it at (§3.3, §3.4): the session at
    /// once (`setting.set`), then, once the writes of the session of every line to keep at a level
    /// are answered, one `setting.save` of all their names to the file of that level: one write,
    /// one previous version, however many lines. A setting the session does not admit is written
    /// straight in its file; a trial stays in the session. The level of each, or why it is
    /// refused now, in the order of `values`.
    pub(crate) fn apply(&mut self, values: &[(&str, &str)]) -> Vec<Result<Level, Refusal>> {
        let mut done = Vec::with_capacity(values.len());
        for (name, words) in values {
            done.push(self.apply_one(name, words, None));
        }
        self.keep_ready();
        done
    }

    /// Whether the panel of measures is shown over the view: `debug_panel.visible`, as the host holds
    /// it.
    pub(crate) fn measures_shown(&self) -> bool {
        self.switched_on(MEASURES) == Some(true)
    }

    /// Whether the switch `name` is on; none while it is not read.
    pub(crate) fn switched_on(&self, name: &str) -> Option<bool> {
        self.value(self.key(name)?)?.as_bool()
    }

    /// The whole number the setting `name` holds.
    pub(crate) fn whole(&self, name: &str) -> Option<u64> {
        self.value(self.key(name)?)?.as_unsigned()
    }

    /// Shows or hides that panel: in force at once, kept for the person in this project, whatever the
    /// target of the window of settings.
    pub(crate) fn toggle_measures(&mut self) -> Result<(), Refusal> {
        let words = if self.measures_shown() {
            "false"
        } else {
            "true"
        };
        self.keep_now(MEASURES, words)
    }

    /// Gives the setting `name` the value `words`, kept for the person at once, whatever the target
    /// of the window of settings: the place a gesture left something at.
    pub(crate) fn keep_now(&mut self, name: &str, words: &str) -> Result<(), Refusal> {
        self.apply_one(name, words, Some(Level::Player))?;
        self.keep_ready();
        Ok(())
    }

    /// [`Self::apply`] of one line, its keeping left to the save of its level: `at`, else the one the
    /// target chosen places it at.
    fn apply_one(&mut self, name: &str, words: &str, at: Option<Level>) -> Result<Level, Refusal> {
        let (key, value) = self.written_line(name, words)?;
        let level = match at {
            Some(level) if self.line(key).is_some_and(|line| line.admits.level(level)) => level,
            Some(_) => return Err(Refusal::Fixed),
            None => self.placed(key).ok_or(Refusal::Fixed)?.level,
        };
        let session = self
            .line(key)
            .is_some_and(|line| line.admits.level(Level::Trial));
        // A new gesture: what the line said of the one before goes, but what a dry run foresaw
        // of this one, now kept.
        let mut foreseen = self
            .note(key)
            .filter(|note| {
                matches!(note, LineNote::Masked { written, words: foreseen, .. }
                    if *written == level && **foreseen == *words)
            })
            .cloned();
        if let Some(LineNote::Masked { kept, .. }) = &mut foreseen {
            *kept = true;
        }
        // A note of a value masked carried on keeps its dry run's generation: the value of what
        // masks it, read meanwhile, still comes to it; another dry run asked is forgotten.
        let carried = foreseen.is_some();
        self.forget_said(key);
        self.say(key, foreseen);
        self.restart(key);
        if let Some(line) = self.lines.get_mut(key.index()) {
            if carried {
                line.foresee_next = None;
            } else {
                line.forget_foresee();
            }
        }
        if level == Level::Trial || !session {
            self.give(key, Step::Write(level, value));
        } else {
            let kept = value.clone();
            self.gesture(key, |line| {
                line.kept = Some(kept);
                line.gesture.end(level);
            });
            self.give(key, Step::Write(Level::Trial, value));
        }
        Ok(level)
    }

    /// Sends, for each level, the keeping of the lines to keep there once none of them has a call
    /// in flight, and no save of that level is in flight: the session read again first
    /// (`setting.get`), then one `setting.save` of all their names ([`Self::rechecked`]).
    fn keep_ready(&mut self) {
        // Nothing to keep (the answers of a gesture before its end): nothing walked.
        if self.keeping.is_empty() {
            return;
        }
        for level in [Level::AllProjects, Level::Project, Level::Player] {
            if self.saving.iter().any(|(saving, _)| *saving == level) {
                continue;
            }
            // The lines to keep at the level; none while one of them is busy.
            let mut keys = Vec::new();
            let mut busy = false;
            for key in &self.keeping {
                let Some(line) = self.lines.get(key.index()) else {
                    continue;
                };
                if line.gesture.keeping() == Some(level) {
                    busy = line.gesture.busy();
                    if busy {
                        break;
                    }
                    keys.push(*key);
                }
            }
            if busy || keys.is_empty() {
                continue;
            }
            keys.sort_unstable();
            for key in &keys {
                self.gesture(*key, |line| line.gesture.saving());
            }
            let args = serde_json::json!({ "names": self.names_json(&keys) }).to_string();
            self.saving.push((level, keys));
            self.call("setting.get", args, Asked::Recheck(level));
        }
    }

    /// The session read again before the keeping at `level` (`envelope`): a line no newer change
    /// reached since the answer of the window's write of the trial goes into the one save of the
    /// level; one another writer changed meanwhile has the window's value written straight at the
    /// level, and says so (the other's stays in the session, the stronger). A line given a new
    /// gesture meanwhile leaves this save for the next one. A reading refused is said on each line,
    /// and nothing is kept.
    fn rechecked(&mut self, level: Level, envelope: &Envelope) {
        let Some(at) = self.saving.iter().position(|(saving, _)| *saving == level) else {
            return;
        };
        if envelope.error.is_some() {
            let (_, keys) = self.saving.remove(at);
            for key in keys {
                // Applied again meanwhile, or a step of it waiting: its gesture goes on, the refusal
                // is not its.
                if self
                    .line(key)
                    .is_some_and(|line| line.gesture.keeping().is_some() || line.gesture.waits())
                {
                    self.next_step(key, false);
                    continue;
                }
                // A refusal reads nothing back.
                let _ = self.written(key, envelope, false);
                self.next_step(key, true);
            }
            self.keep_ready();
            return;
        }
        let keys = self
            .saving
            .get_mut(at)
            .map(|(_, keys)| std::mem::take(keys))
            .unwrap_or_default();
        let mut kept = Vec::new();
        for key in keys {
            let Some(line) = self.lines.get(key.index()) else {
                continue;
            };
            // Applied again meanwhile, or a step of it waiting: kept by the next save.
            if line.gesture.keeping().is_some() || line.gesture.waits() {
                self.next_step(key, false);
                continue;
            }
            let other_wrote = line.other_wrote
                || line
                    .trial_version
                    .is_some_and(|trial| newer(trial, line.version));
            let Some(value) = line.kept.clone().filter(|_| other_wrote) else {
                kept.push(key);
                continue;
            };
            self.gesture(key, |line| line.kept = None);
            self.say(key, Some(LineNote::SessionChanged(level)));
            // In flight already, by the save it leaves: this write takes its place.
            self.send(key, Step::Write(level, value));
        }
        if kept.is_empty() {
            self.saving.remove(at);
            self.keep_ready();
            return;
        }
        let args = serde_json::json!({
            "names": self.names_json(&kept),
            "to": level.source(),
            "keep_in_session": false,
        })
        .to_string();
        if let Some((_, keys)) = self.saving.get_mut(at) {
            *keys = kept;
        }
        self.call("setting.save", args, Asked::Saved(level));
    }

    /// The save of the lines kept at `level` answered: each line reads its state back (or is read
    /// again), a refusal is said on each, and each sends what waited.
    fn saved(&mut self, level: Level, envelope: &Envelope) {
        let Some(at) = self.saving.iter().position(|(saving, _)| *saving == level) else {
            return;
        };
        let (_, keys) = self.saving.remove(at);
        let mut reread = Vec::new();
        for key in keys {
            // Applied again meanwhile: its new gesture goes on, this save is not its; what the save
            // read back of it is taken all the same.
            if self
                .line(key)
                .is_some_and(|line| line.gesture.keeping().is_some())
            {
                if self.written(key, envelope, false) {
                    reread.push(key);
                }
                self.next_step(key, false);
                continue;
            }
            if let Some(line) = self.lines.get_mut(key.index()) {
                line.kept = None;
            }
            if self.written(key, envelope, false) {
                reread.push(key);
            }
            self.next_step(key, envelope.error.is_some());
        }
        self.read_again(&reread);
        self.keep_ready();
    }

    /// The call in flight of the line `key` answered (`refused` when the host refused it): what
    /// followed it goes only on a success; the value waiting goes.
    fn next_step(&mut self, key: SettingKey, refused: bool) {
        let next = self
            .gesture(key, |line| {
                if refused {
                    line.gesture.refused();
                    // Kept only while a value of the person waits to be kept still.
                    if line.gesture.keeping().is_none() {
                        line.kept = None;
                    }
                }
                line.gesture.answered()
            })
            .flatten();
        if let Some(next) = next {
            self.send(key, next);
        }
    }

    /// Foresees, by a dry run of the command of its level, whether a stronger level would mask a
    /// value of `name` the window is given (§3.4): the line says it before the value is kept. Only
    /// for a level of a file of the author (Global, the project); nothing is written.
    pub(crate) fn foresee(&mut self, name: &str, words: &str) -> Result<(), Refusal> {
        let (key, _) = self.written_line(name, words)?;
        let placed = self.placed(key).ok_or(Refusal::Fixed)?;
        self.say(key, None);
        // A value of several parts, or typed as words, is foreseen at every level: what the host
        // would refuse of it is said beside its field before it is written.
        let shaped = self.kind(key) == Some(LineKind::Shaped);
        if shaped || matches!(placed.level, Level::AllProjects | Level::Project) {
            self.ask_foresee(key, Box::from(words), placed.level);
        }
        Ok(())
    }

    /// Asks the dry run of `words` at `level` for the line `key`, or keeps it for when the one in
    /// flight answers: one in flight a line, the last asked next, its words kept with it.
    fn ask_foresee(&mut self, key: SettingKey, words: Box<str>, level: Level) {
        let value = self.value_of_words(key, &words);
        let Some(line) = self.lines.get_mut(key.index()) else {
            return;
        };
        if line.foreseen.is_some() {
            line.foresee_next = Some((words, level));
            return;
        }
        // As a write gives it: a choice by its name, not by the rank the window holds.
        let mut said = String::new();
        match &value {
            Ok(value) => write_words(&mut said, line, value),
            Err(_) => said.push_str(&words),
        }
        let args = serde_json::json!({"name": &*line.name, "value": said}).to_string();
        line.foreseen = Some(words);
        let generation = line.foresee_generation;
        self.call_dry(
            level.set_command(),
            args,
            Asked::Foresee(key, level, generation),
        );
    }

    /// Writes the words `words` as the value of `name` straight at `level`, one write of its file:
    /// « Write for this project » under a value of the project that masks a value of Global.
    pub(crate) fn write_at(
        &mut self,
        name: &str,
        words: &str,
        level: Level,
    ) -> Result<(), Refusal> {
        let (key, value) = self.written_line(name, words)?;
        if !self.line(key).is_some_and(|line| line.admits.level(level)) {
            return Err(Refusal::Fixed);
        }
        self.say(key, None);
        self.give(key, Step::Write(level, value));
        Ok(())
    }

    /// Where a value of `key` goes for the target `chosen`, whatever the target chosen now: what
    /// the menu of a line offers.
    pub(crate) fn placed_for(&self, key: SettingKey, chosen: WindowTarget) -> Option<Placed> {
        let line = self.line(key)?;
        if line.build() {
            return None;
        }
        crate::settings_target::place(chosen, line.admits)
    }

    /// Takes the value of `name` back from the level that gives it, in one click (§3.4): the value
    /// of the level under it shows again. Refused for a value no level the window writes gives.
    pub(crate) fn put_back(&mut self, name: &str) -> Result<Level, Refusal> {
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        match self.given(key) {
            Some(Given::Level(level)) => {
                let level = *level;
                self.take_from(key, level);
                Ok(level)
            }
            _ => Err(Refusal::Fixed),
        }
    }

    /// Takes the value of `key` back from `level`.
    fn take_from(&mut self, key: SettingKey, level: Level) {
        self.forget_said(key);
        self.give(key, Step::Clear(level));
    }

    /// What the line of `key` said of a write before, and what its button that takes a value back
    /// would show again, forgotten: a new move of its value.
    fn forget_said(&mut self, key: SettingKey) {
        self.say(key, None);
        if let Some(line) = self.lines.get_mut(key.index())
            && line.live.forget_origin()
        {
            self.version += 1;
        }
    }

    /// The note of a value foreseen masked or refused and never kept goes with the value that waited for
    /// Apply: of the line `name`, or of every line (Cancel, the window closed).
    pub(crate) fn forget_foreseen(&mut self, name: Option<&str>) {
        match name {
            Some(name) => {
                if let Some(key) = self.key(name) {
                    self.forget_foreseen_of(key);
                }
            }
            None => {
                for key in self.keys() {
                    self.forget_foreseen_of(key);
                }
            }
        }
    }

    /// [`Self::forget_foreseen`] of the line `key`.
    fn forget_foreseen_of(&mut self, key: SettingKey) {
        // A note of a value kept (Apply, OK) stays, and its dry run's generation with it: the
        // value of what masks it still comes; only a dry run asked since is forgotten.
        let kept = matches!(self.note(key), Some(LineNote::Masked { kept: true, .. }));
        if let Some(line) = self.lines.get_mut(key.index()) {
            if kept {
                line.foresee_next = None;
            } else {
                line.forget_foresee();
            }
        }
        let refused = self.line(key).is_some_and(|line| line.refusal_foreseen);
        if refused || matches!(self.note(key), Some(LineNote::Masked { kept: false, .. })) {
            self.say(key, None);
        }
    }

    /// Takes the value of `name` back from `level`: the button of the note of a value masked by
    /// it.
    pub(crate) fn remove_from(&mut self, name: &str, level: Level) -> Result<(), Refusal> {
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        self.take_from(key, level);
        Ok(())
    }

    /// Takes the value of `name` back from the file of the platform that gives it (« Remove
    /// from… » of the menu of its line, §3.4): `setting.platform.clear`, its file named.
    pub(crate) fn remove_from_platform(&mut self, name: &str) -> Result<(), Refusal> {
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        let Some(platform) = self.given(key).and_then(Given::platform) else {
            return Err(Refusal::Fixed);
        };
        let args = serde_json::json!({"platform": platform, "names": [name]}).to_string();
        self.forget_said(key);
        self.call("setting.platform.clear", args, Asked::Settled(key));
        Ok(())
    }

    /// Moves the value of `name` from the level that gives it to `to` (« Put in the project », « Put
    /// in Global », §3.4): a value of the trial by one `setting.save`, one file written; a value of
    /// a file by a write in the other file, then its removal from the first, each file with its
    /// previous version. Refused for a value no level gives, or a level the line does not admit.
    pub(crate) fn move_to(&mut self, name: &str, to: Level) -> Result<(), Refusal> {
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        let line = self.line(key).ok_or(Refusal::Unknown)?;
        let Given::Level(from) = line.given else {
            return Err(Refusal::Fixed);
        };
        if from == to || !line.admits.level(to) || line.build() {
            return Err(Refusal::Fixed);
        }
        let value = line.value.clone().ok_or(Refusal::Unfit)?;
        self.forget_said(key);
        if from == Level::Trial {
            // The value moved is the one the line shows now, of its version: a change since is
            // another writer's.
            self.gesture(key, |line| {
                line.kept = Some(value);
                line.trial_version = Some(line.version);
                line.gesture.end(to);
            });
            self.keep_ready();
        } else {
            // The removal from the first level follows only a write the host took.
            let now = self
                .gesture(key, |line| {
                    line.gesture
                        .give_then(Step::Write(to, value), Some(Step::Clear(from)))
                })
                .flatten();
            if let Some(now) = now {
                self.send(key, now);
            }
        }
        Ok(())
    }

    /// Asks what would give the value of `name` if the level that gives it went
    /// (`setting.source.list`): what its button that takes a value back says, once answered.
    pub(crate) fn ask_origin(&mut self, name: &str) -> Result<(), Refusal> {
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        // Asked once: neither while a question is in flight nor once it is read for this value.
        let ask = self
            .lines
            .get_mut(key.index())
            .is_some_and(|line| line.live.ask_origin());
        if ask {
            let args = serde_json::json!({ "name": name }).to_string();
            self.call("setting.source.list", args, Asked::Origin(key, None));
        }
        Ok(())
    }

    /// Chooses the target of the window: written in the session, which the window clears at its
    /// close ([`Self::forget_target`]).
    pub(crate) fn choose_target(&mut self, target: WindowTarget) -> Result<(), Refusal> {
        let key = self
            .key(SettingsWindowSettings::SAVE_TARGET_NAME)
            .ok_or(Refusal::Unknown)?;
        let rank = self
            .choices(key)
            .iter()
            .position(|choice| *choice == target_words(target))
            .ok_or(Refusal::Unfit)?;
        self.set(SettingsWindowSettings::SAVE_TARGET_NAME, &rank.to_string())?;
        self.chosen = Some(target);
        self.chose_here = true;
        Ok(())
    }

    /// The window closes: the target it chose in the session goes; reopened, it starts from what
    /// the files say (« auto » by default).
    pub(crate) fn forget_target(&mut self) {
        self.chosen = None;
        if std::mem::take(&mut self.chose_here) {
            // Refused only without a host, which then holds no choice.
            let _taken_back = self.reset(SettingsWindowSettings::SAVE_TARGET_NAME);
        }
    }

    /// Gives `step` to the gesture of the line `key`: sent now, or waiting behind the call in
    /// flight (one in flight per line, §3.3).
    fn give(&mut self, key: SettingKey, step: Step) {
        if let Some(now) = self.gesture(key, |line| line.gesture.give(step)).flatten() {
            self.send(key, now);
        }
    }

    /// Sends `step` for the line `key`: its arguments written at the sending, in those the window
    /// keeps ([`KeptSteps`]).
    fn send(&mut self, key: SettingKey, step: Step) {
        if self.line(key).is_none() {
            return;
        }
        let command = match &step {
            Step::Write(level, _) => level.set_command(),
            Step::Clear(level) => level.clear_command(),
        };
        let trial = matches!(step, Step::Write(Level::Trial, _));
        // The value the window asked: what a limit of the device brought within it was. A scalar,
        // kept with no allocation; none once a value is taken back, or for a value that is no
        // number.
        let asked = match &step {
            Step::Write(
                _,
                value @ (SettingValue::Signed(_)
                | SettingValue::Unsigned(_)
                | SettingValue::Float(_)),
            ) => Some(value.clone()),
            _ => None,
        };
        // The step moved into the queue: a text or a list it carries is not copied.
        self.outbox.push_back((
            command,
            Carried::Step(key, step),
            Asked::Write(key, trial),
            false,
        ));
        if let Some(line) = self.lines.get_mut(key.index())
            && line.live.set_asked(asked, &line.declared)
        {
            self.version += 1;
        }
    }

    /// Calls `name` with `args` for `asked`, at the next look of the link ([`Self::serve`]).
    fn call(&mut self, name: &'static str, args: String, asked: Asked) {
        self.outbox
            .push_back((name, Carried::Json(args), asked, false));
    }

    /// Calls `name` with `args` for `asked` as a dry run, at the next look of the link.
    fn call_dry(&mut self, name: &'static str, args: String, asked: Asked) {
        self.outbox
            .push_back((name, Carried::Json(args), asked, true));
    }

    /// Sends the calls the window asked since the last look, and nothing else: what a gesture does
    /// in its turn, the answers read at the wake that follows. Whether an answer ready at once
    /// moved the window.
    pub(crate) fn send_calls(&mut self, link: &mut EngineHostLink) -> bool {
        let before = self.version;
        self.flush(link);
        before != self.version
    }

    /// Sends the calls waiting: an answer ready now is read at once (and what it asks is sent in
    /// turn), else when it comes. The step of a line is lent: a value sent during a gesture
    /// allocates nothing once its command has its envelope kept (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 1b).
    fn flush(&mut self, link: &mut EngineHostLink) {
        self.main_open = link.main_track_open();
        self.busy_retry = link.busy_retry();
        while let Some((name, carried, asked, dry)) = self.outbox.pop_front() {
            // A write of the trial: the version the line holds as it goes, which its answer,
            // without a version of its own, stands for.
            if let Asked::Write(key, true) = asked
                && let Some(line) = self.lines.get_mut(key.index())
            {
                line.sent_at = line.version;
            }
            let ticket = match &carried {
                Carried::Json(args) if dry => link.call_dry(name, args),
                Carried::Json(args) => link.call(name, args),
                Carried::Step(key, step) => {
                    let Some(line) = self.lines.get(key.index()) else {
                        continue;
                    };
                    link.lend(name, self.kept_steps.lend(line, step))
                }
            };
            match ticket {
                // A job started: its end comes later, as another answer of the same call.
                CallTicket::Ready(envelope) if answers_later(&envelope) => {
                    self.asked.push((envelope.invocation, asked));
                    link.give_back(envelope);
                }
                CallTicket::Ready(envelope) => {
                    self.answer(asked, &envelope);
                    link.give_back(envelope);
                }
                CallTicket::Queued(invocation) => self.asked.push((invocation, asked)),
            }
        }
    }

    /// A boundary of the main track was played: a page refused `busy` is asked again once the delay
    /// the track advises has passed from now. One read of a flag when none waits.
    pub(crate) fn boundary_played(&mut self) {
        if self.page_again == PageAgain::Busy {
            self.page_again = PageAgain::At(std::time::Instant::now() + self.busy_retry);
        }
    }

    /// When the loop of the window wakes to ask again a page refused `busy`; none when none waits.
    pub(crate) fn page_due(&self) -> Option<std::time::Instant> {
        match self.page_again {
            PageAgain::At(at) => Some(at),
            PageAgain::No | PageAgain::TrackOpen | PageAgain::Busy => None,
        }
    }

    /// Asks the page of `setting.list` after `cursor`, of the size `setting.list_page_size` says.
    fn ask_page(&mut self, cursor: Option<&str>) {
        // The list read again from the first: a page refused before is asked by it, not twice.
        if cursor.is_none() {
            self.page_again = PageAgain::No;
        }
        let args = match cursor {
            Some(cursor) => serde_json::json!({"cursor": cursor}).to_string(),
            None => String::from("{}"),
        };
        self.call("setting.list", args, Asked::Page);
    }

    /// Reads what came from the host since the last wake: the answers of the window, the copies of
    /// the sets it follows, the events of the topics it follows. Whether anything moved. Lowers the
    /// permit of the wake first: what comes while it reads wakes the loop again. Off the images:
    /// it runs at a wake, never at an image, and allocates nothing for a scalar answered.
    pub(crate) fn serve(&mut self, link: &mut EngineHostLink) -> bool {
        let before = (self.version, self.seen);
        link.lower();
        self.take_schema(link);
        let again = match self.page_again {
            PageAgain::TrackOpen => link.main_track_open(),
            PageAgain::At(at) => std::time::Instant::now() >= at,
            PageAgain::No | PageAgain::Busy => false,
        };
        if again {
            self.ask_page(None);
        }
        self.ask_outcomes();
        self.flush(link);
        self.take_answers(link);
        self.take_follows();
        self.read_events(link);
        // The readings before a save, held by the link, each answered for what it was asked.
        let mut held = link.take_held();
        for envelope in held.drain(..) {
            if let Some(at) = self.asked_at(envelope.invocation) {
                let (_, asked) = self.asked.swap_remove(at);
                self.answer(asked, &envelope);
            }
            link.give_back(envelope);
        }
        link.put_held(held);
        self.flush(link);
        // The end of the host, whatever drops its link, waited for as long as its close.
        link.bound_stop(self.stop_bound_now());
        before != (self.version, self.seen)
    }

    /// Reads the answers of the window come since the last look, each envelope given back to the
    /// link once read (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 1b); the readings of the session before a
    /// save are held by the link ([`EngineHostLink::hold`]), their calls still asked, for the
    /// caller, which reads them after the events read with them: a change of another writer they
    /// hold is seen before the keeping is judged. Allocates nothing for a scalar answered.
    fn take_answers(&mut self, link: &mut EngineHostLink) {
        self.main_open = link.main_track_open();
        self.busy_retry = link.busy_retry();
        while let Some(envelope) = link.next_answer() {
            let at = self.asked_at(envelope.invocation);
            // A job started: the call waits for the answer of its end.
            if let Some(at) = at
                && !answers_later(&envelope)
            {
                if self
                    .asked
                    .get(at)
                    .is_some_and(|(_, asked)| matches!(asked, Asked::Recheck(_)))
                {
                    link.hold(envelope);
                    continue;
                }
                let (_, asked) = self.asked.swap_remove(at);
                self.answer(asked, &envelope);
            }
            link.give_back(envelope);
        }
    }

    /// The rank of the call of `invocation` among the calls in flight, if it is one.
    fn asked_at(&self, invocation: InvocationId) -> Option<usize> {
        self.asked.iter().position(|(id, _)| *id == invocation)
    }

    /// Takes the copies of the sets the editor follows posted since the last look: nothing when
    /// none came (one atomic read).
    fn take_follows(&mut self) {
        let generation = self.follows.generation();
        if generation == self.seen {
            return;
        }
        self.seen = generation;
        for (rank, slot) in self.follows.slots.iter().enumerate() {
            if let Some(values) = &*slot.load() {
                self.followed.put(rank, &***values);
            }
        }
    }

    /// Reads the events of the topics the window follows: a value moved by another writer updates
    /// its line, from the value the event carries, else by one `setting.get` for every such line;
    /// events lost before they were read ask every value again (`setting.list`), never a line left
    /// stale. Reads until a read comes back empty: a read stops at its limit with marks of losses
    /// counted, fewer events than the limit does not say none wait.
    fn read_events(&mut self, link: &EngineHostLink) {
        let (mut lost, mut pending) = (false, false);
        // Only `setting.changed` carries a value: `setting.origin.changed` has its words without
        // one, the other topics' words read as none.
        let changed = link.changed_topic();
        let origin = link.origin_topic();
        let waits = link.pending_topic();
        let limit =
            usize::try_from(self.followed.engine_host.now().events_per_read).unwrap_or(usize::MAX);
        while let Some(read) = link.read_events(limit) {
            lost |= !read.gaps.is_empty();
            // Read until a page holds neither an event nor a loss.
            if read.events.is_empty() && read.gaps.is_empty() {
                break;
            }
            for record in &read.events {
                let topic = t3dd_command::TopicId(record.topic);
                // A value began or ceased to wait for a reload: read once for the burst.
                pending |= Some(topic) == waits;
                // A module turned on or off: every value read again, whose rows say it.
                lost |= link.is_module_topic(topic);
                // A value changed, or its origin alone (the same words, without a value).
                let value_moved = Some(topic) == changed;
                if !value_moved && Some(topic) != origin {
                    continue;
                }
                let Some(event) = SettingChangedEvent::from_words(&record.payload)
                    .filter(|event| event.target.is_none())
                else {
                    continue;
                };
                let own = link.is_own_call(event.invocation);
                if value_moved {
                    self.changed_by(&event, own);
                } else {
                    self.origin_moved(&event, own);
                }
            }
        }
        if lost {
            self.ask_page(None);
        }
        if pending {
            self.ask_pending();
        }
        if !self.reread.is_empty() {
            let args = serde_json::json!({ "names": self.names_json(&self.reread) }).to_string();
            self.reread.clear();
            self.call("setting.get", args, Asked::Read);
        }
    }

    /// The line of `event` changed, by a call of the window's (`own`) or of another writer: its
    /// value when the event carries one of its kind and its source alone says what gives it
    /// (`SettingChangedEvent::told_by_source`), else read again ([`Self::read_events`]).
    fn changed_by(&mut self, event: &SettingChangedEvent, own: bool) {
        let key = event.key;
        let Some(line) = self.lines.get_mut(key.index()) else {
            return;
        };
        // A change of the version the line holds, from another call than the one that gave it:
        // the pass made both (one number a pass), its value is read again.
        if event.version == line.version && event.invocation != line.answered_by {
            // The pass of the window's write of the trial: another writer's change in it.
            if line.trial_version == Some(event.version) {
                line.other_wrote = true;
            }
            // Another writer's: what the window asked is no longer the value of a limit.
            if !own && line.live.set_asked(None, &line.declared) {
                self.version += 1;
            }
            reread_once(&mut self.reread, key);
            return;
        }
        // An event older than the value the line holds (an answer read before it), or the change
        // it holds already, is left.
        if !newer(line.version, event.version) {
            return;
        }
        line.version = event.version;
        line.answered_by = event.invocation;
        // A value another writer gave: what the window asked is no longer the value a limit
        // brought within it.
        if !own && line.live.set_asked(None, &line.declared) {
            self.version += 1;
        }
        let changed = event.source != t3dd_settings::Source::Declared;
        // What gives the value, compared in place: made (allocated) only when it moved.
        let source = event.source.as_str();
        // A profile, a platform and a value imposed are named by the position a reading gives, not
        // by the event, whose source alone would say another level.
        let value = event
            .new
            .as_ref()
            .and_then(|value| fitted(line.kind, value))
            .filter(|_| event.told_by_source);
        match value {
            Some(value) => {
                // The window's own write comes back as an event too: no new reading for it.
                if line.value.as_ref() != Some(&value)
                    || line.changed != changed
                    || !line.given.is(source)
                {
                    line.value = Some(value);
                    line.changed = changed;
                    line.given = Given::of(source);
                    // Its provenance was read for the value before.
                    line.live.forget_origin();
                    self.version += 1;
                }
                // The target chosen in the window gives way to a newer one of the host, once read.
                self.target_from_host(key, false);
            }
            None => reread_once(&mut self.reread, key),
        }
    }

    /// The origin of the line of `event` moved alone (`setting.origin.changed`), by another writer
    /// (`own` false) or as a side effect of a call of the window on another line (a selector of
    /// profile written): its value stayed, the level that gives it and the mark « modified » are
    /// read again ([`Self::read_events`]), its provenance kept for the former origin forgotten.
    /// The version the line holds stays: no value of another writer came, what the window keeps
    /// at the end of a gesture is not another's. The line a call of the window wrote is left to
    /// its answer, which holds its state ([`Self::wrote_line`]).
    fn origin_moved(&mut self, event: &SettingChangedEvent, own: bool) {
        let key = event.key;
        if own && self.wrote_line(event.invocation, key) {
            return;
        }
        let Some(line) = self.lines.get_mut(key.index()) else {
            return;
        };
        if line.live.forget_origin() {
            self.version += 1;
        }
        reread_once(&mut self.reread, key);
    }

    /// Whether the call of the window `invocation` (the word of an event) wrote, returned or kept
    /// at a level the line `key`: still in flight, or answered, the line then holding its version.
    /// Its answer gives that line its state; every other line it moved is read again.
    fn wrote_line(&self, invocation: u64, key: SettingKey) -> bool {
        // The answered word first: one look, before a walk of the calls in flight.
        self.lines
            .get(key.index())
            .is_some_and(|line| line.answered_by == invocation)
            || self.asked.iter().any(|(id, asked)| {
                // The word first: the walk of the saved lines only for the call itself.
                invocation_word(*id) == invocation
                    && match asked {
                        Asked::Write(line, _) | Asked::Settled(line) => *line == key,
                        // A keeping at a level: every line it saves, whose answer reads them back.
                        Asked::Saved(level) => self
                            .saving
                            .iter()
                            .any(|(saving, keys)| saving == level && keys.contains(&key)),
                        _ => false,
                    }
            })
    }

    /// Reads the lines `keys` again, by one `setting.get`; nothing for none.
    fn read_again(&mut self, keys: &[SettingKey]) {
        if keys.is_empty() {
            return;
        }
        let args = serde_json::json!({ "names": self.names_json(keys) }).to_string();
        self.call("setting.get", args, Asked::Read);
    }

    /// [`Self::written`] of the answer of one line's call: the line read again if it read nothing
    /// back.
    fn written_alone(&mut self, key: SettingKey, envelope: &Envelope, trial: bool) {
        if self.written(key, envelope, trial) {
            self.read_again(&[key]);
        }
    }

    /// The line `key` took a value of the host's, or the host refused a write of it: for the line
    /// of the target, the host's value holds over the one the window chose.
    fn target_from_host(&mut self, key: SettingKey, answered: bool) {
        if Some(key) != self.target_key {
            return;
        }
        // A reading or an event while a choice of the window is in flight: the choice holds; only
        // the answer of its own call gives it back.
        if !answered && self.line(key).is_some_and(|line| line.gesture.busy()) {
            return;
        }
        // A newer choice of the window waits behind the call answered: it stays, unless the host
        // holds it already.
        let waits = self.line(key).is_some_and(|line| line.gesture.waits());
        if !waits || self.host_target() == self.chosen {
            self.chosen = None;
        }
    }

    /// Reads the answer `envelope` of a call for `asked`.
    fn answer(&mut self, asked: Asked, envelope: &Envelope) {
        match asked {
            Asked::Page => {
                if envelope.error.is_some() {
                    // Refused while the main track was not open: no track to play it yet, or
                    // closed before it played it; the values of the host are read again once it
                    // is open. A refusal of `setting.list` itself, the track open, is not asked
                    // again.
                    let code = envelope.error_code();
                    if code == Some(t3dd_command::codes::BUSY) {
                        // The queue full for a moment: asked again once the delay the track
                        // advises has passed after a boundary played, the loop of the window woken
                        // then.
                        self.page_again = PageAgain::Busy;
                    } else if !self.main_open
                        && code.is_some_and(|code| {
                            code == t3dd_command::codes::NOT_FOUND
                                || code == t3dd_command::codes::UNAVAILABLE
                        })
                    {
                        self.page_again = PageAgain::TrackOpen;
                    }
                } else if let Some(page) = envelope.result_as::<ListResult>() {
                    let (mut moved, mut unknown) = (false, false);
                    for row in &page.rows {
                        if let Some(key) = self.key(&row.name)
                            && let Some(line) = self.lines.get_mut(key.index())
                        {
                            moved |= show(line, &row.value, &row.source);
                            let (said, waits) = line.live.take_row(row, &line.declared);
                            moved |= said;
                            unknown |= waits;
                        }
                    }
                    if moved {
                        self.version += 1;
                    }
                    // A value waits whose running value the line does not know: read, once for
                    // the page.
                    if unknown {
                        self.ask_pending();
                    }
                    if let Some(next) = &page.next {
                        self.ask_page(Some(next));
                    }
                }
            }
            Asked::Write(key, trial) => {
                self.written_alone(key, envelope, trial);
                self.next_step(key, envelope.error.is_some());
                self.keep_ready();
            }
            Asked::Dropped => {}
            Asked::Recheck(level) => {
                self.read_states(envelope);
                self.rechecked(level, envelope);
            }
            Asked::Saved(level) => self.saved(level, envelope),
            Asked::Settled(key) => self.written_alone(key, envelope, false),
            Asked::Foresee(key, level, generation) => {
                self.foreseen(key, (level, generation), envelope);
            }
            Asked::Origin(key, masked) => {
                if masked.is_none()
                    && let Some(line) = self.lines.get_mut(key.index())
                {
                    line.live.origin_answered();
                }
                self.originated(key, masked, envelope);
            }
            Asked::Pending => {
                if let Some(pending) = envelope.result_as::<PendingResult>() {
                    self.take_pending(pending);
                }
            }
            Asked::Module(number) => self.switched(number, envelope),
            Asked::Describe(key) => {
                let reloadable = envelope
                    .result_as::<t3dd_module::commands::ModuleDescription>()
                    .map(|description| description.reloadable);
                // Not described (refused): no button, said as not reloadable.
                let reloadable = reloadable.unwrap_or(false);
                let Some(module) = self.line(key).map(|line| line.declared.module.clone()) else {
                    return;
                };
                if let Some(known) = self
                    .reloadable
                    .iter_mut()
                    .find(|(known, _)| *known == module)
                {
                    known.1 = Some(reloadable);
                }
                // Every line of this module holds it now, the note of a reload awaited made again
                // from it: an answer of a module is rare, one pass over the lines.
                let mut moved = false;
                for line in &mut self.lines {
                    if line.declared.module == module {
                        moved |= line.live.set_module_reloadable(reloadable, &line.declared);
                    }
                }
                if moved {
                    self.version += 1;
                }
            }
            #[cfg(test)]
            Asked::Fence => {}
            Asked::Read => self.read_states(envelope),
        }
    }

    /// The lines of the states a reading `envelope` gives (`setting.get`) show them.
    fn read_states(&mut self, envelope: &Envelope) {
        if let Some(read) = envelope.result_as::<GetResult>() {
            for state in read.states.iter().filter(|state| state.target.is_empty()) {
                if let Some(key) = self.key(&state.name) {
                    self.take_state(key, state);
                    self.target_from_host(key, false);
                }
            }
        }
    }

    /// The line of `key` takes the answer `envelope` of a write, a return or a keeping of the
    /// window: the states it reads back, and what it says on the line, a refusal (said in the log
    /// of the window too, and the line read again), a file changed on the disk. It moves only when
    /// its value, its mark or its note moved ([`Self::take_state`]).
    fn written(&mut self, key: SettingKey, envelope: &Envelope, trial: bool) -> bool {
        let mut note = None;
        if let Some(error) = &envelope.error {
            // A refusal of the window's own choice of target: the host's holds.
            self.target_from_host(key, true);
            let name = self.line_name(key.0).into();
            let why: Box<str> = error.to_string().into();
            self.refused.push((name, why.clone()));
            note = Some(LineNote::Refused(why));
            self.version += 1;
        } else if envelope
            .warnings
            .codes()
            .contains(&t3dd_settings::codes::warnings::FILE_CHANGED_ON_DISK)
        {
            note = Some(LineNote::ChangedOnDisk);
        }
        // The states read back of this line, its common value, with the version they go out in: no
        // copy of its name. A return (`Cleared`) has no version: its line is read again.
        let (states, version): (&[SettingState], Option<u64>) =
            if let Some(written) = envelope.result_as::<Written>() {
                (std::slice::from_ref(&written.state), written.version)
            } else if let Some(files) = envelope.result_as::<FileWritten>() {
                (&files.states, files.version)
            } else {
                (&[], None)
            };
        let call = invocation_word(envelope.invocation);
        let mut read_back = false;
        for state in states {
            if state.target.is_empty() && state.name == self.line_name(key.0) {
                self.take_answered(key, state, (version, call), trial);
                read_back = true;
            }
        }
        if let Some(note) = note {
            self.say(key, Some(note));
        }
        // A write that reads nothing back (a value moved to the player's file): its line is to be
        // read again.
        !read_back && envelope.error.is_none()
    }

    /// The line of `key` says `note` (or nothing): the window shows it again only when it moved.
    fn say(&mut self, key: SettingKey, note: Option<LineNote>) {
        if let Some(line) = self.lines.get_mut(key.index()) {
            line.refusal_foreseen = false;
            if line.note != note {
                line.note = note;
                self.version += 1;
            }
        }
    }

    /// The dry run of a write of `key` at `level` answered: when its plan says a stronger position
    /// masks the value (not the session, which the end of the gesture leaves), the line says it at
    /// once, and the value of that position is read (`setting.source.list`) for it to say too.
    fn foreseen(
        &mut self,
        key: SettingKey,
        (level, generation): (Level, u32),
        envelope: &Envelope,
    ) {
        let masker = envelope.result_as::<Plan>().and_then(|plan| {
            plan.changes
                .iter()
                .find_map(|change| change.strip_prefix(MASKED_PLAN))
                .filter(|position| Level::of_position(position) != Some(Level::Trial))
        });
        let (words, next, now) = self
            .lines
            .get_mut(key.index())
            .map(|line| {
                (
                    line.foreseen.take(),
                    line.foresee_next.take(),
                    line.foresee_generation,
                )
            })
            .unwrap_or_default();
        // A dry run asked meanwhile, for other words: its answer says what this one would.
        if let Some((words, level)) = next {
            self.ask_foresee(key, words, level);
            return;
        }
        // The value it was asked for is gone (Cancel, a new gesture): nothing to say.
        if generation != now {
            return;
        }
        // The value the host would refuse: why, said before it is written.
        if let Some(error) = &envelope.error {
            self.say(key, Some(LineNote::Refused(error.to_string().into())));
            if let Some(line) = self.lines.get_mut(key.index()) {
                line.refusal_foreseen = true;
            }
            return;
        }
        let Some(by) = masker else {
            return;
        };
        let note = LineNote::Masked {
            written: level,
            words: words.unwrap_or_default(),
            kept: false,
            by: by.into(),
            value: Box::default(),
        };
        self.say(key, Some(note));
        let args = serde_json::json!({ "name": self.line_name(key.0) }).to_string();
        self.call(
            "setting.source.list",
            args,
            Asked::Origin(key, Some((level, generation))),
        );
    }

    /// The provenance of `key` answered: for a value foreseen masked at `masked`, the value of the
    /// position that masks it, said on the line; else what would come back if the level that gives
    /// the value went, for its button.
    fn originated(&mut self, key: SettingKey, masked: Option<(Level, u32)>, envelope: &Envelope) {
        let Some(row) = envelope
            .result_as::<ProvenanceResult>()
            .and_then(|origin| origin.rows.first())
        else {
            return;
        };
        match masked {
            Some((written, generation)) => {
                if self.line(key).map(|line| line.foresee_generation) != Some(generation) {
                    return;
                }
                let Some(LineNote::Masked {
                    by, words, kept, ..
                }) = self.note(key)
                else {
                    return;
                };
                let kept = *kept;
                let value = row
                    .candidates
                    .iter()
                    .find(|candidate| *candidate.position == **by)
                    .map(|candidate| candidate.value.as_str().into());
                if let Some(value) = value {
                    let (by, words) = (by.clone(), words.clone());
                    let note = LineNote::Masked {
                        written,
                        words,
                        kept,
                        by,
                        value,
                    };
                    self.say(key, Some(note));
                }
            }
            // Its whole provenance, for the bubble of its mark and its button that takes a value
            // back; the limit, the module and a reload awaited its state says.
            None => {
                let origin = Origin::of(row);
                if let Some(line) = self.lines.get_mut(key.index()) {
                    let moved = line.live.take_state(&row.state, &line.declared);
                    if line.live.set_origin(origin) || moved {
                        self.version += 1;
                    }
                }
            }
        }
    }

    /// The line of `key` shows `state`, the answer of a write of the window going out in `version`:
    /// left when the line holds a newer value (an event read before the answer); taken, and its
    /// version kept, otherwise. An answer that changed nothing has no version, and is taken.
    fn take_answered(
        &mut self,
        key: SettingKey,
        state: &SettingState,
        (version, call): (Option<u64>, u64),
        trial: bool,
    ) {
        let Some(line) = self.lines.get_mut(key.index()) else {
            return;
        };
        // The version of the window's write of the trial, whatever the line read before its answer
        // (an event of a teammate's newer change): its answer's; for a write that changed nothing,
        // the version the line held when it was sent.
        if trial {
            line.trial_version = Some(version.unwrap_or(line.sent_at));
        }
        if let Some(version) = version {
            if newer(version, line.version) {
                return;
            }
            // The line holds a change of this very pass from another call, read before this answer
            // of the window's write of the trial: another writer's.
            if trial && version == line.version && line.answered_by != call {
                line.other_wrote = true;
            }
            line.version = version;
            // The call that gave the value: an event of its version from another call is read
            // again.
            line.answered_by = call;
        }
        self.take_state(key, state);
        self.target_from_host(key, true);
    }

    /// The line of `key` shows `state`, the value the host gives it now, and what the state says
    /// beyond it (its module, a reload awaited, a limit): in place, a scalar with no allocation.
    fn take_state(&mut self, key: SettingKey, state: &SettingState) {
        if let Some(line) = self.lines.get_mut(key.index()) {
            let shown = show(line, &state.value, &state.position);
            let said = line.live.take_state(state, &line.declared);
            if said || shown {
                self.version += 1;
            }
            if said {
                self.describe_for(key);
            }
        }
    }

    /// The line of `key` says its value waits for its module: whether that module may be
    /// reloaded is asked once (`module.describe`), for the button that reloads it.
    fn describe_for(&mut self, key: SettingKey) {
        let Some(line) = self.line(key) else {
            return;
        };
        let Some(StateNote::Waiting {
            reload: crate::settings_origin::Reload::Module,
            module,
            ..
        }) = &line.live.note
        else {
            return;
        };
        match self.reloadable.iter().find(|(known, _)| known == module) {
            // Described already: the line holds it, its note made again from it.
            Some((_, Some(reloadable))) => {
                let reloadable = *reloadable;
                if let Some(line) = self.lines.get_mut(key.index())
                    && line.live.set_module_reloadable(reloadable, &line.declared)
                {
                    self.version += 1;
                }
            }
            // Asked, not answered yet: its answer tells every line.
            Some((_, None)) => {}
            None => {
                let args = serde_json::json!({ "name": &**module }).to_string();
                self.reloadable.push((module.clone(), None));
                self.call("module.describe", args, Asked::Describe(key));
            }
        }
    }

    /// Asks the values that wait for a reload (`setting.pending.list`): once a page of values that
    /// names some, once a burst of events of `setting.pending.changed`.
    fn ask_pending(&mut self) {
        self.call("setting.pending.list", String::from("{}"), Asked::Pending);
    }

    /// The values that wait for a reload, as `pending` says them: each line takes its common
    /// value's row, or none when nothing of it waits any more.
    fn take_pending(&mut self, pending: &PendingResult) {
        // This reading marks every line it names; a line that waited and is left unmarked waits
        // no more: one pass over its rows, one over the lines, no search of one in the other.
        self.pending_reads += 1;
        let read = self.pending_reads;
        let mut moved = false;
        for row in pending.rows.iter().filter(|row| row.target.is_empty()) {
            if let Some(key) = self.key(&row.name)
                && let Some(line) = self.lines.get_mut(key.index())
                && line.live.take_pending_of((row, read), &line.declared)
            {
                moved = true;
                self.describe_for(key);
            }
        }
        for line in &mut self.lines {
            moved |= line.live.pending_read(read, &line.declared);
        }
        if moved {
            self.version += 1;
        }
    }

    /// A call of the switch `number` answered, or its outcome read. Not known yet, it is read again
    /// after `editor.engine_host.switch_poll_ms`. A refusal or a failure is said on the line and in
    /// the log, with the name of the module. Once a reload turned its modules off, each is turned on
    /// again, all asked at once: one that waits holds none of the others. The lines read again come
    /// with the events of the module (`module.started`, `module.stopped`, [`Self::read_events`]).
    fn switched(&mut self, number: u64, envelope: &Envelope) {
        use t3dd_module::commands::{SwitchOutcomeEntry, Switched};
        let poll = self.followed.engine_host.now().switch_poll_ms;
        let Some(at) = self
            .switching
            .iter()
            .position(|known| known.number == number)
        else {
            return;
        };
        let switching = &mut self.switching[at];
        let now = std::time::Instant::now();
        let again = now + std::time::Duration::from_millis(poll.into());
        let mut failed = envelope.error.as_ref().map(ToString::to_string);
        if let Some(plan) = envelope.result_as::<Plan>().filter(|_| failed.is_none()) {
            if switching.step == SwitchStep::Waits {
                switching.step = SwitchStep::On;
                switching.outcome_due = Some(again);
            } else {
                switching.names.clone_from(&plan.changes);
                self.call_switch(at, SwitchStep::Off);
            }
            return;
        }
        if let Some(switched) = envelope.result_as::<Switched>()
            && envelope.status == Status::Pending
        {
            switching.invocation = Some(switched.invocation);
            switching.outcome_due = Some(now);
            return;
        }
        if let Some(outcome) = envelope.result_as::<SwitchOutcomeEntry>() {
            match outcome.status.as_str() {
                "waiting" if switching.step == SwitchStep::On => {
                    self.call_switch(at, SwitchStep::Waits);
                    return;
                }
                "not_applied" | "waiting" => {
                    switching.outcome_due = Some(again);
                    return;
                }
                "done" | "unchanged" => {}
                status if outcome.message.is_empty() => failed = Some(status.to_owned()),
                _ => failed = Some(outcome.message.clone()),
            }
            // Turned off since it was foreseen.
            if switching.step == SwitchStep::Off {
                for name in &outcome.modules {
                    if !switching.names.contains(name) {
                        switching.names.push(name.clone());
                    }
                }
            }
        }
        // Over: what it turned off, or may have before it failed, is turned on again; a call the
        // host refused turned nothing off.
        let mut over = self.switching.remove(at);
        if let Some(why) = failed {
            let name = match over.step {
                SwitchStep::Foresee | SwitchStep::Off => &*over.module,
                SwitchStep::On | SwitchStep::Waits => over.names.first().map_or("", String::as_str),
            };
            let why: Box<str> = format!("{name}: {why}").into();
            self.refused.push((over.line.clone(), why.clone()));
            if let Some(key) = self.key(&over.line) {
                self.say(key, Some(LineNote::Refused(why)));
            }
        }
        let taken = envelope.error.is_none() || over.invocation.is_some();
        if over.step == SwitchStep::Off && taken {
            // Off already, it is turned on all the same.
            if !over.names.iter().any(|name| **name == *over.module) {
                over.names.push(over.module.to_string());
            }
            for name in over.names.into_iter().rev() {
                let of = (over.line.clone(), over.module.clone());
                self.start_switch(of, vec![name], SwitchStep::On);
            }
        }
    }

    /// Whether the window has a call in flight or waiting to be sent: what a test waits on.
    #[cfg(test)]
    pub(crate) fn waits(&self) -> bool {
        !self.asked.is_empty() || !self.outbox.is_empty()
    }

    /// Asks a reading answered after the lot of the calls sent before it: the copies of the sets
    /// followed that lot posted are there once it answers. What a test waits on.
    #[cfg(test)]
    pub(crate) fn fence(&mut self) {
        self.call("setting.list", String::from(r#"{"limit":1}"#), Asked::Fence);
    }

    /// Reads what came until `done` holds, at most the bound of a wait of the tests: what a test
    /// waits on (the host answers on its own thread).
    #[cfg(test)]
    pub(crate) fn serve_until(
        &mut self,
        link: &mut EngineHostLink,
        done: impl Fn(&Self) -> bool,
    ) -> bool {
        crate::test_kit::until(|| {
            self.serve(link);
            done(self)
        })
    }
}

/// Adds `key` to the lines read again at the end of a reading of events, once.
fn reread_once(reread: &mut Vec<SettingKey>, key: SettingKey) {
    if !reread.contains(&key) {
        reread.push(key);
    }
}

/// Whether the answer to the call of `envelope` comes later, as another answer of the same call (a
/// job started). One that names the command that reads its outcome is answered by no other.
fn answers_later(envelope: &Envelope) -> bool {
    envelope.status == Status::Pending && envelope.after_pending.is_none()
}

/// What a call of the window carries until it is sent: its arguments in JSON, written when it is
/// asked; or the step of a line, whose arguments are written at the sending, in those the window
/// keeps ([`KeptSteps`]), and lent.
#[derive(Debug)]
enum Carried {
    Json(String),
    Step(SettingKey, Step),
}

/// The arguments the window lends the steps of its lines, one value of each kind, kept from one
/// sending to the next (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md §6, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md step 1b): a
/// step writes its words again in place, which keep their room, so that a value sent during a
/// gesture allocates nothing once its words fit.
#[derive(Debug, Default)]
struct KeptSteps {
    /// A value of the session or of the file of the player (`setting.set`, `setting.user.set`).
    session: SetArgs,
    /// A value of a file of the project or of all the projects (`setting.project.set`,
    /// `setting.all_projects.set`).
    file: ProjectSetArgs,
    /// A value taken back (`setting.clear` and those of each file).
    names: NamesArgs,
}

impl KeptSteps {
    /// The arguments of `step` for `line`, written in their kept place: a choice by the name of
    /// its variant, a text quoted, as on the command line.
    fn lend(&mut self, line: &Line, step: &Step) -> &dyn Reflect {
        match step {
            Step::Write(Level::Trial | Level::Player, value) => {
                put_text(&mut self.session.name, &line.name);
                write_words(&mut self.session.value, line, value);
                &self.session
            }
            Step::Write(Level::Project | Level::AllProjects, value) => {
                put_text(&mut self.file.name, &line.name);
                write_words(&mut self.file.value, line, value);
                &self.file
            }
            Step::Clear(_) => {
                self.names.names.resize_with(1, String::new);
                for name in &mut self.names.names {
                    put_text(name, &line.name);
                }
                self.names.prefix = None;
                self.names.all = false;
                &self.names
            }
        }
    }
}

/// Fixed (format): the choices of a switch that may be absent, as JSON writes them.
const JSON_WORDS: [&str; 3] = [crate::value_shape::ABSENT, "true", "false"];

/// Writes in `words`, in place, the value `value` of `line` as the command line gives it: a number
/// or a switch as it reads, a choice by the name of its variant and a text, both quoted in JSON.
fn write_words(words: &mut String, line: &Line, value: &SettingValue) {
    words.clear();
    // Writing in a text never fails.
    let _ = match value {
        SettingValue::Bool(on) => write!(words, "{on}"),
        SettingValue::Signed(number) => write!(words, "{number}"),
        SettingValue::Unsigned(number) => write!(words, "{number}"),
        SettingValue::Float(number) => write!(words, "{number}"),
        SettingValue::Choice(rank) => {
            match line.choices.get(usize::from(*rank)) {
                // Absent, or a switch: a word of JSON, not a name.
                Some(word) if line.kind == LineKind::MaybeChoice && JSON_WORDS.contains(word) => {
                    words.push_str(word);
                }
                Some(choice) => json_string(choice, words),
                None => {}
            }
            Ok(())
        }
        // Kept as its JSON.
        SettingValue::Text(json) if line.kind == LineKind::Shaped => {
            words.push_str(json);
            Ok(())
        }
        SettingValue::Text(text) => {
            json_string(text, words);
            Ok(())
        }
        _ => Ok(()),
    };
}

/// Writes `text` in the kept text `place`, which keeps its room.
fn put_text(place: &mut String, text: &str) {
    place.clear();
    place.push_str(text);
}

/// The line of the setting `name`, from `entry`, its schema: kind, bounds, choices, sentence, and
/// whether the window writes it.
fn line_of(name: &str, entry: &serde_json::Value, table: DeclaredFields) -> Line {
    use serde_json::Value;
    // A default the machine derives admits `"auto"`: the value is the first form.
    let forms = entry.get("anyOf").and_then(Value::as_array);
    let whole_schema = match forms.map(Vec::as_slice) {
        Some([value, derived]) if derived.get("const").is_some() => value,
        _ => entry,
    };
    // A value that may be absent: what it holds otherwise.
    let (shape, optional) = crate::value_shape::unwrapped(whole_schema);
    let text = |key: &str| {
        [shape, whole_schema, entry]
            .into_iter()
            .find_map(|schema| schema.get(key))
            .and_then(Value::as_str)
    };
    let number = |key: &str| shape.get(key).and_then(Value::as_f64);
    let named = crate::value_shape::names_of(shape);
    let field = declared_field(table, name);
    let display = field.and_then(|field| field.display);
    // The names of its choices from the declaration of its set, in the order of their ranks, when
    // they are the schema's: words that live as long as the program, never a copy kept for ever.
    let choices: Box<[&'static str]> = static_choices(table, name)
        .filter(|variants| {
            variants.len() == named.len()
                && variants
                    .iter()
                    .zip(&named)
                    .all(|(variant, named)| variant.name == *named)
        })
        .map(|variants| {
            let absent = optional.then_some(crate::value_shape::ABSENT);
            let names = variants.iter().map(|variant| variant.name);
            absent.into_iter().chain(names).collect()
        })
        .unwrap_or_default();
    let switch = text("type") == Some("boolean");
    let (choices, held) = if optional && switch {
        (Box::from(JSON_WORDS), None)
    } else {
        (
            choices,
            crate::value_shape::Shape::of(whole_schema, field.and_then(|field| field.color)),
        )
    };
    let kind = if !named.is_empty() || optional && switch {
        // A choice the editor links no declaration of is read, not set.
        match (choices.is_empty(), optional) {
            (true, _) => LineKind::Other,
            (false, true) => LineKind::MaybeChoice,
            (false, false) => LineKind::Choice,
        }
    } else if held.is_some() {
        LineKind::Shaped
    } else {
        match text("type") {
            Some("boolean") => LineKind::Bool,
            Some("integer") => LineKind::Whole {
                signed: number("minimum").is_none_or(|least| least < 0.0),
            },
            Some("number") => LineKind::Decimal,
            _ if let Some(wide) = text("x-t3dd-int") => LineKind::WideWhole {
                signed: wide == "i64",
            },
            // A text, whatever it names (a path, a name): the host checks it.
            Some("string") => LineKind::Text,
            _ => LineKind::Other,
        }
    };
    let range = match (number("minimum"), number("maximum")) {
        (Some(least), Some(most)) => Some((least, most)),
        _ => None,
    };
    // A bound the schema gives as a decimal falls back on the whole number within it (the least
    // above a minimum, the greatest under a maximum), read exactly from its words: at the reading of
    // the schema, never at a write.
    let whole = |key: &str, inward: fn(f64) -> f64| {
        let bound = shape.get(key)?;
        bound
            .as_i64()
            .map(i128::from)
            .or_else(|| bound.as_u64().map(i128::from))
            .or_else(|| {
                let decimal = inward(bound.as_f64()?);
                decimal
                    .is_finite()
                    .then(|| format!("{decimal:.0}").parse().ok())
                    .flatten()
            })
    };
    let whole_range = match (whole("minimum", f64::ceil), whole("maximum", f64::floor)) {
        (Some(least), Some(most)) => Some((least, most)),
        _ => None,
    };
    let admits = Admits::of(
        entry
            .get("x-t3dd-sources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    );
    let module = entry
        .get("x-t3dd-module")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let declared = Declared {
        title: field.and_then(|field| field.title),
        display,
        unit: Box::from(text("x-t3dd-unit").unwrap_or_default()),
        admin: entry.get("x-t3dd-admin").and_then(Value::as_bool) == Some(true),
        // A setting the build fixes: its effect is `{"build": reason}`.
        effect: Effect::of(entry.get("x-t3dd-takes-effect")),
        module: Box::from(module),
    };
    Line {
        name: Box::from(name),
        kind,
        shape: held,
        range,
        whole_range,
        choices,
        help: Arc::from(
            entry
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        ),
        category: own_category(name),
        admits,
        declared,
        live: Live::default(),
        applied: applied(name, module),
        value: None,
        changed: false,
        given: Given::Default,
        version: 0,
        kept: None,
        foreseen: None,
        foresee_next: None,
        refusal_foreseen: false,
        answered_by: 0,
        trial_version: None,
        sent_at: 0,
        other_wrote: false,
        foresee_generation: 0,
        gesture: LineGesture::default(),
        note: None,
    }
}

/// The variants of the choice the setting `name` holds, from the static declaration of its set
/// among the sets the editor links ([`linked_sets`]): names that live as long as the program,
/// which the lists of the window take (`Select`), never a copy kept for ever. A setting per key
/// (`name.*.field`) is found by its template. None for a setting whose field the editor does not
/// read as a choice. The table is made once, at the first schema read, from the declarations.
fn static_choices(
    table: DeclaredFields,
    name: &str,
) -> Option<&'static [t3dd_reflect::VariantDesc]> {
    declared_field(table, name).map(|field| field.variants)
}

/// The declaration of the setting `name` among the sets the editor links: a setting per key
/// (`name.*.field`) is found by its template.
fn declared_field(table: DeclaredFields, name: &str) -> Option<&'static DeclaredField> {
    // A template per key (`head.*tail`) takes a name whose key, between both, is one word.
    table
        .iter()
        .find(|entry| match entry.name.split_once(".*") {
            Some((head, tail)) => name
                .strip_prefix(head)
                .and_then(|rest| rest.strip_prefix('.'))
                .and_then(|rest| rest.strip_suffix(tail))
                .is_some_and(|key| !key.is_empty() && !key.contains('.')),
            None => entry.name == name,
        })
}

/// Every setting the sets the editor links declare, by its name (a template for a setting per
/// key), with what its declaration says that the schema does not carry yet.
type DeclaredFields = &'static [DeclaredField];

/// A setting as the declaration of its set says it: its name, the variants of the choice it holds
/// (none for another kind), its title and the form it is shown in (`editor(title, display)`: the
/// demand B brings them to the schema).
#[derive(Debug, Clone, Copy)]
struct DeclaredField {
    name: &'static str,
    variants: &'static [t3dd_reflect::VariantDesc],
    title: Option<&'static str>,
    display: Option<t3dd_reflect::EditorDisplay>,
    /// The space its values are written in, of a color.
    color: Option<t3dd_base::ColorSpace>,
}

/// The table of the declarations ([`declared_field`]), made once from the sets the editor links;
/// why it cannot be made, when the editor cannot list them (what makes the schema unreadable).
fn declared_fields() -> Result<DeclaredFields, String> {
    static TABLE: std::sync::OnceLock<Result<Vec<DeclaredField>, String>> =
        std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let context = t3dd_settings::DefaultContext {
            host: t3dd_base::HostKind::Editor,
            profile: t3dd_base::HostProfile::Development,
        };
        let mut table = Vec::new();
        for set in linked_sets()? {
            let values = (set.new_default)(&context);
            for setting in set.settings {
                let [rank] = setting.path else {
                    continue;
                };
                // A setting per key holds its choice as the item of its container.
                let variants = values.field(*rank as usize).map_or(&[][..], |field| {
                    let desc = field.type_desc();
                    match (desc.variants, desc.fields) {
                        ([], [item]) => item.type_desc().variants,
                        (variants, _) => variants,
                    }
                });
                let field = values.type_desc().fields.get(*rank as usize);
                let texts = field.map(|field| field.texts);
                table.push(DeclaredField {
                    name: setting.name,
                    variants,
                    title: texts.and_then(|texts| texts.title()),
                    display: texts.and_then(|texts| texts.display()),
                    color: field.and_then(|field| field.color_space),
                });
            }
        }
        Ok(table)
    });
    match table {
        Ok(table) => Ok(table),
        Err(why) => Err(format!("the sets of settings the editor links: {why}")),
    }
}

/// The sets whose types the editor reads: those it follows, then those it declares and reads only
/// through the window (`editor.settings.*`).
fn described_sets() -> impl Iterator<Item = (&'static SettingSetDecl, &'static TypeDesc)> {
    let followed = FOLLOWED.iter().map(|(set, desc, _)| (*set, *desc));
    followed.chain(crate::settings::SETTING_SETS.iter().copied())
}

/// The category the declaration of the setting `name` gives, read from the type of its set
/// ([`described_sets`]): the categories are not in the schema yet (demand B).
fn own_category(name: &str) -> Option<&'static str> {
    described_sets().find_map(|(set, desc)| {
        let setting = set.settings.iter().find(|setting| setting.name == name)?;
        let field = desc.fields.get(*setting.path.first()? as usize)?;
        field.texts.category()
    })
}

/// `value`, as an event carries it, in the form a line of `kind` holds: a whole number the
/// schema bounds at zero or above is held unsigned whatever its type, so a signed one is turned
/// over; none for a kind the window reads by `setting.get` (a text, what it only reads).
fn fitted(kind: LineKind, value: &SettingValue) -> Option<SettingValue> {
    match (kind, value) {
        (LineKind::Whole { signed: false }, SettingValue::Signed(number)) => {
            u64::try_from(*number).ok().map(SettingValue::Unsigned)
        }
        (LineKind::Whole { signed: true }, SettingValue::Unsigned(number)) => {
            i64::try_from(*number).ok().map(SettingValue::Signed)
        }
        (LineKind::WideWhole { .. }, SettingValue::Signed(number)) => Some(digits_of(number)),
        (LineKind::WideWhole { .. }, SettingValue::Unsigned(number)) => Some(digits_of(number)),
        (LineKind::Bool | LineKind::Choice | LineKind::Whole { .. } | LineKind::Decimal, _) => {
            Some(value.clone())
        }
        (
            LineKind::WideWhole { .. }
            | LineKind::Text
            | LineKind::MaybeChoice
            | LineKind::Shaped
            | LineKind::Other,
            _,
        ) => None,
    }
}

/// The digits of `number`, as a line of [`LineKind::WideWhole`] holds them.
fn digits_of(number: &dyn std::fmt::Display) -> SettingValue {
    SettingValue::Text(number.to_string().into())
}

/// The digits of the whole number of 64 bits `words` write, below zero if `signed`; none for words
/// that are no such number.
fn wide_digits(signed: bool, words: &str) -> Option<SettingValue> {
    Some(if signed {
        digits_of(&words.parse::<i64>().ok()?)
    } else {
        digits_of(&words.parse::<u64>().ok()?)
    })
}

/// `line` shows the value the JSON `text` gives it, from the source `source`: whether it moved.
/// A default is `default`, `default, by its rule` when a rule derives it, or `default, by the
/// build` when the build compiled another value: never « modified ».
fn show(line: &mut Line, text: &str, source: &str) -> bool {
    let value = value_of(line, text);
    let changed = source.split(',').next() != Some(DEFAULT_SOURCE);
    // What gives it, made again only when it moved: nothing allocated for a line read again.
    let same_given = line.given.is(source);
    let other = line.value != value || !same_given;
    // Its provenance was read for the value before.
    if other {
        line.live.forget_origin();
    }
    let moved = other || line.changed != changed;
    line.value = value;
    line.changed = changed;
    if !same_given {
        line.given = Given::of(source);
    }
    moved
}

/// The value the JSON `text` gives `line`, as its kind holds it: a scalar read with no allocation;
/// a text, or what the window only reads (its words as the host wrote them), allocated once.
fn value_of(line: &Line, text: &str) -> Option<SettingValue> {
    Some(match line.kind {
        LineKind::Bool => SettingValue::Bool(serde_json::from_str(text).ok()?),
        LineKind::Whole { signed: true } => SettingValue::Signed(serde_json::from_str(text).ok()?),
        LineKind::Whole { signed: false } => {
            SettingValue::Unsigned(serde_json::from_str(text).ok()?)
        }
        LineKind::Decimal => SettingValue::Float(serde_json::from_str(text).ok()?),
        LineKind::Choice => {
            let name: &str = serde_json::from_str(text).ok()?;
            let rank = line.choices.iter().position(|choice| *choice == name)?;
            SettingValue::Choice(u16::try_from(rank).ok()?)
        }
        LineKind::MaybeChoice => {
            let word: serde_json::Value = serde_json::from_str(text).ok()?;
            let name = word.as_str().unwrap_or(text);
            let rank = line.choices.iter().position(|choice| *choice == name)?;
            SettingValue::Choice(u16::try_from(rank).ok()?)
        }
        // The host writes a small one as a number, one a decimal does not hold as a text.
        LineKind::WideWhole { signed } => {
            wide_digits(signed, serde_json::from_str(text).unwrap_or(text))?
        }
        LineKind::Text => SettingValue::Text(serde_json::from_str::<String>(text).ok()?.into()),
        LineKind::Shaped | LineKind::Other => SettingValue::Text(Box::from(text)),
    })
}

/// A set of settings the editor follows: its values as they stand, and how many times they
/// changed.
#[derive(Debug, Default)]
pub(crate) struct Followed<T> {
    now: T,
    version: u64,
}

impl<T> Followed<T> {
    /// The values as they stand.
    pub(crate) fn now(&self) -> &T {
        &self.now
    }

    /// How many times the values changed since the opening: what follows them takes them again
    /// only when it moved.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }
}

/// What every followed set does with a copy posted, whatever its type.
trait Follow {
    /// Takes `values` if they are of the set's type and differ, and counts a change.
    fn put(&mut self, values: &(dyn Any + Send + Sync));

    /// What the field `field` holds now.
    fn read(&self, field: t3dd_settings::FieldIndex) -> SettingValue;

    /// Writes `value` in the field `field`; whether it was of its kind.
    fn write(&mut self, field: t3dd_settings::FieldIndex, value: &SettingValue) -> bool;
}

impl<T: Clone + PartialEq + SettingSetValue + 'static> Follow for Followed<T> {
    fn put(&mut self, values: &(dyn Any + Send + Sync)) {
        if let Some(values) = values.downcast_ref::<T>()
            && *values != self.now
        {
            self.now = values.clone();
            self.version += 1;
        }
    }

    fn read(&self, field: t3dd_settings::FieldIndex) -> SettingValue {
        self.now.read(field)
    }

    fn write(&mut self, field: t3dd_settings::FieldIndex, value: &SettingValue) -> bool {
        let written = self.now.write(field, value).is_ok();
        self.version += u64::from(written);
        written
    }
}

/// Where the setting `name` of a set the editor follows lies: the rank of its set in [`FOLLOWED`],
/// its field, and the names of its choices when it holds one.
fn followed_field(
    name: &str,
) -> Option<(
    usize,
    t3dd_settings::FieldIndex,
    &'static [t3dd_reflect::VariantDesc],
)> {
    FOLLOWED
        .iter()
        .enumerate()
        .find_map(|(rank, (set, desc, _))| {
            let setting = set.settings.iter().find(|setting| setting.name == name)?;
            let [field] = setting.path else {
                return None;
            };
            let variants = desc
                .fields
                .get(*field as usize)
                .map_or(&[][..], |field| field.type_desc().variants);
            Some((
                rank,
                t3dd_settings::FieldIndex(u16::try_from(*field).ok()?),
                variants,
            ))
        })
}

/// The value the command line words `words` give a field that holds `now`: of its kind, a choice by
/// the name of its variant; none when they do not read as it.
fn given_value(
    now: &SettingValue,
    words: &str,
    variants: &[t3dd_reflect::VariantDesc],
) -> Option<SettingValue> {
    Some(match now {
        SettingValue::Bool(_) => SettingValue::Bool(words.parse().ok()?),
        SettingValue::Unsigned(_) => SettingValue::Unsigned(words.parse().ok()?),
        SettingValue::Signed(_) => SettingValue::Signed(words.parse().ok()?),
        SettingValue::Float(_) => SettingValue::Float(words.parse().ok()?),
        SettingValue::Choice(_) => SettingValue::Choice(
            u16::try_from(variants.iter().position(|variant| variant.name == words)?).ok()?,
        ),
        SettingValue::Text(_) => SettingValue::Text(Box::from(words)),
        _ => return None,
    })
}

/// The words of `given` (a setting, its words) as the host reads them on its command line: a text
/// of a set the editor follows is written in JSON (`"2024"`, a path with quotes), never read as a
/// number or a switch; every other value as given. The sets at their defaults made once for all.
pub(crate) fn host_words(given: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
    let mut defaults = FollowedSets::default();
    given
        .iter()
        .map(|(name, words)| {
            let text = followed_field(name).is_some_and(|(rank, field, _)| {
                defaults
                    .every()
                    .into_iter()
                    .nth(rank)
                    .is_some_and(|set| matches!(set.read(field), SettingValue::Text(_)))
            });
            let words = if text {
                serde_json::to_string(words).unwrap_or_else(|_| words.clone())
            } else {
                words.clone()
            };
            (*name, words)
        })
        .collect()
}

/// Every set the editor follows: the editor's own (`editor.*`) and the controls'
/// (`controls.look.*`, `controls.text.*`), in the order of [`FOLLOWED`].
#[derive(Debug, Default)]
pub(crate) struct FollowedSets {
    pub(crate) editor: Followed<EditorSettings>,
    pub(crate) history: Followed<HistorySettings>,
    pub(crate) readout: Followed<ReadoutSettings>,
    pub(crate) tooltip: Followed<TooltipSettings>,
    pub(crate) click: Followed<ClickSettings>,
    pub(crate) wheel: Followed<WheelSettings>,
    pub(crate) window: Followed<WindowSettings>,
    pub(crate) window_size: Followed<WindowSizeSettings>,
    pub(crate) project: Followed<ProjectSettings>,
    pub(crate) font: Followed<FontSettings>,
    pub(crate) present: Followed<PresentSettings>,
    pub(crate) view: Followed<ViewSettings>,
    pub(crate) measure: Followed<MeasureSettings>,
    pub(crate) debug: Followed<crate::debug::settings::DebugSettings>,
    pub(crate) navigation: Followed<NavigationSettings>,
    pub(crate) camera: Followed<CameraSettings>,
    pub(crate) os_dialog: Followed<t3dd_system_ui::OsDialogSettings>,
    pub(crate) notification: Followed<t3dd_system_ui::NotificationSettings>,
    pub(crate) popup: Followed<t3dd_system_ui::PopupSettings>,
    pub(crate) system: Followed<t3dd_system_ui::SystemUiSettings>,
    pub(crate) header_buttons: Followed<t3dd_system_ui::ButtonsSettings>,
    pub(crate) header: Followed<t3dd_system_ui::HeaderSettings>,
    pub(crate) full_screen: Followed<t3dd_system_ui::FullScreenSettings>,
    pub(crate) menus: Followed<t3dd_system_ui::MenuSettings>,
    pub(crate) app_menu: Followed<t3dd_system_ui::AppMenuSettings>,
    pub(crate) chart: Followed<ChartValues>,
    pub(crate) chart_light: Followed<ChartLightValues>,
    pub(crate) chart_compact: Followed<ChartCompactValues>,
    pub(crate) appearance: Followed<LookSettings>,
    pub(crate) look: Followed<LookValues>,
    pub(crate) light: Followed<t3dd_controls::variants::LightValues>,
    pub(crate) compact: Followed<t3dd_controls::variants::CompactValues>,
    pub(crate) text: Followed<TextValues>,
    pub(crate) engine_host: Followed<EngineHostSettings>,
    pub(crate) calibrator: Followed<CalibratorSettings>,
    pub(crate) scene_file: Followed<SceneFileSettings>,
    pub(crate) preferences: Followed<PreferencesSettings>,
    pub(crate) vcs: Followed<t3dd_project_settings::VcsSettings>,
}

impl FollowedSets {
    /// Puts the copy `values` of the set of rank `rank` in [`FOLLOWED`].
    fn put(&mut self, rank: usize, values: &(dyn Any + Send + Sync)) {
        if let Some(followed) = self.every().into_iter().nth(rank) {
            followed.put(values);
        }
    }

    /// Every set, by its rank in [`FOLLOWED`].
    fn every(&mut self) -> [&mut dyn Follow; FOLLOWED_SETS] {
        [
            &mut self.editor,
            &mut self.history,
            &mut self.readout,
            &mut self.tooltip,
            &mut self.click,
            &mut self.wheel,
            &mut self.window,
            &mut self.window_size,
            &mut self.project,
            &mut self.font,
            &mut self.present,
            &mut self.view,
            &mut self.measure,
            &mut self.debug,
            &mut self.navigation,
            &mut self.camera,
            &mut self.os_dialog,
            &mut self.notification,
            &mut self.popup,
            &mut self.system,
            &mut self.header_buttons,
            &mut self.header,
            &mut self.full_screen,
            &mut self.menus,
            &mut self.app_menu,
            &mut self.chart,
            &mut self.chart_light,
            &mut self.chart_compact,
            &mut self.appearance,
            &mut self.look,
            &mut self.light,
            &mut self.compact,
            &mut self.text,
            &mut self.engine_host,
            &mut self.calibrator,
            &mut self.scene_file,
            &mut self.preferences,
            &mut self.vcs,
        ]
    }

    /// Writes the words `words` the command line gives the setting `name` in its set, when it is one
    /// the editor follows: what an editor without a host runs on (D11). Whether it was written.
    pub(crate) fn give(&mut self, name: &str, words: &str) -> bool {
        let Some((rank, field, variants)) = followed_field(name) else {
            return false;
        };
        let Some(followed) = self.every().into_iter().nth(rank) else {
            return false;
        };
        given_value(&followed.read(field), words, variants)
            .is_some_and(|value| followed.write(field, &value))
    }

    /// How many times the look of the controls moved: its values, its variants, the appearance
    /// of the window that chooses them.
    pub(crate) fn look_version(&self) -> u64 {
        [
            self.appearance.version(),
            self.look.version(),
            self.light.version(),
            self.compact.version(),
            self.chart.version(),
            self.chart_light.version(),
            self.chart_compact.version(),
        ]
        .iter()
        .sum()
    }

    /// Whether the compact density is chosen (`editor.look.density`).
    fn is_compact(&self) -> bool {
        self.appearance.now().density == Density::Compact
    }

    /// The look of the controls in the light theme or not (`light`), in the density chosen.
    fn look_in(&self, light: bool) -> LookValues {
        self.look.now().themed(
            light.then(|| self.light.now()),
            self.is_compact().then(|| self.compact.now()),
        )
    }

    /// The charts of the editor, dark and light, as their settings and the look of the controls in
    /// each theme make them. Off the images: it allocates their lists.
    pub(crate) fn charts(&self) -> (crate::theme::Chart, crate::theme::Chart) {
        let compact = self.is_compact().then(|| self.chart_compact.now());
        let chart = self.chart.now();
        (
            crate::theme::Chart::of(chart, None, &self.look_in(false), compact),
            crate::theme::Chart::of(
                chart,
                Some(self.chart_light.now()),
                &self.look_in(true),
                compact,
            ),
        )
    }

    /// The values of the look of the controls the window draws with: the chart as its settings
    /// hold it, with the variants the appearance of the window chooses laid over it (the light
    /// theme when it is light, or the system's appearance is light under `system`; the compact
    /// density), an accent picked derived into its family. Off the images.
    pub(crate) fn look_values(&self, system_dark: bool) -> LookValues {
        self.look_in(self.light(system_dark))
    }

    /// Whether the window is in the light theme: set so, or `system` on a system that is not dark
    /// (`system_dark`).
    pub(crate) fn light(&self, system_dark: bool) -> bool {
        use crate::settings::Theme;
        match self.appearance.now().theme {
            Theme::Dark => false,
            Theme::Light => true,
            Theme::System => !system_dark,
        }
    }

    /// Whether the motions of the interface are cut: as `editor.look.reduce_motion` says, set by
    /// hand, or as the system says (`system_reduces`).
    pub(crate) fn reduce_motion(&self, system_reduces: bool) -> bool {
        use crate::settings::ReduceMotion;
        match self.appearance.now().reduce_motion {
            ReduceMotion::System => system_reduces,
            ReduceMotion::On => true,
            ReduceMotion::Off => false,
        }
    }
}

// The values a gesture sends, which allocate nothing once warm.
#[cfg(test)]
mod drag_tests;

// « Reload the module » on a host that runs.
#[cfg(test)]
mod module_tests;

// The public names of the engine, compared with their reference.
#[cfg(test)]
mod declared_names_tests;

// What a line says gives its value, when a profile does.
#[cfg(test)]
mod profile_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::BoostKey;
    use crate::test_kit::host_turn;
    use std::time::Duration;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_engine::settings::command::HistorySettings as EngineHistorySettings;
    use t3dd_system_ui::{ButtonsSettings, FullScreenSettings, HeaderSettings};

    /// The words of the setting `name` written by the window are read back, once the host answers.
    fn holds(
        settings: &mut EngineSettings,
        link: &mut EngineHostLink,
        name: &str,
        value: &SettingValue,
    ) -> bool {
        settings.serve_until(link, |settings| {
            settings
                .key(name)
                .and_then(|key| settings.value(key))
                .is_some_and(|held| held == value)
        })
    }

    /// An event of `name` going out in `version`, caused by the call `invocation`, giving the value
    /// `value` from the session.
    fn event_of(
        settings: &EngineSettings,
        name: &str,
        (version, invocation): (u64, u64),
        value: u64,
    ) -> SettingChangedEvent {
        let Some(key) = settings.key(name) else {
            panic!("{name} has a line");
        };
        SettingChangedEvent {
            key,
            target: None,
            cause: t3dd_settings::Cause::Write,
            source: t3dd_settings::Source::Session,
            told_by_source: true,
            version,
            invocation,
            old: None,
            new: Some(SettingValue::Unsigned(value)),
        }
    }

    /// The state of `name` an answer reads back, the value `words` from the session.
    fn state_of(name: &str, words: &str) -> SettingState {
        SettingState {
            name: name.to_owned(),
            value: words.to_owned(),
            position: String::from("session"),
            ..SettingState::default()
        }
    }

    /// Fixed (test): the call of the window an event names, and a call of another writer.
    const WINDOW_CALL: u64 = (1 << 32) | 7;
    const OTHER_CALL: u64 = (2 << 32) | 9;

    /// The settings of a window on the host of the program, its lines read, and the key of
    /// `history.max_steps`, which the events and answers of these tests write in the window alone
    /// (nothing is sent).
    fn versioned_line() -> (
        crate::test_kit::HostTurn,
        EngineSettings,
        EngineHostLink,
        SettingKey,
    ) {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let Some(key) = settings.key(EngineHistorySettings::MAX_STEPS_NAME) else {
            panic!("{} has a line", EngineHistorySettings::MAX_STEPS_NAME);
        };
        (turn, settings, link, key)
    }

    /// An event of the window's own call older than the answer the line holds is left. Fault
    /// caught: a value of version 10 shown over the one of version 11.
    #[test]
    fn an_older_event_of_the_window_leaves_the_newer_answer() {
        let (_turn, mut settings, _link, key) = versioned_line();
        settings.take_answered(
            key,
            &state_of(EngineHistorySettings::MAX_STEPS_NAME, "611"),
            (Some(11), WINDOW_CALL),
            false,
        );
        let older = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (10, WINDOW_CALL),
            610,
        );
        settings.changed_by(&older, false);
        assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(611)));
    }

    /// An event of another writer older than the answer the line holds is left alike. Fault
    /// caught: the source of an event taken for its age.
    #[test]
    fn an_older_event_of_another_writer_leaves_the_newer_answer() {
        let (_turn, mut settings, _link, key) = versioned_line();
        settings.take_answered(
            key,
            &state_of(EngineHistorySettings::MAX_STEPS_NAME, "611"),
            (Some(11), WINDOW_CALL),
            false,
        );
        let older = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (10, OTHER_CALL),
            610,
        );
        settings.changed_by(&older, false);
        assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(611)));
    }

    /// An answer older than an event the line read before it is left. Fault caught: the answer
    /// of version 11 read after the event of version 12, and shown over it.
    #[test]
    fn an_older_answer_leaves_the_newer_event() {
        let (_turn, mut settings, _link, key) = versioned_line();
        let newer = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (12, OTHER_CALL),
            612,
        );
        settings.changed_by(&newer, false);
        settings.take_answered(
            key,
            &state_of(EngineHistorySettings::MAX_STEPS_NAME, "611"),
            (Some(11), WINDOW_CALL),
            false,
        );
        assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(612)));
    }

    /// An event of the window's own call on a line it did not write (a setting its write moved
    /// with it) is taken. Fault caught: the events of the window left by their source, a line
    /// whose value moved never shown again.
    #[test]
    fn an_event_of_the_window_on_another_line_is_taken() {
        let (_turn, mut settings, _link, key) = versioned_line();
        settings.take_answered(
            key,
            &state_of(EngineHistorySettings::MAX_STEPS_NAME, "611"),
            (Some(11), WINDOW_CALL),
            false,
        );
        let other = t3dd_settings::commands::FileSettings::LIST_PAGE_SIZE_NAME;
        let moved = event_of(&settings, other, (11, WINDOW_CALL), 77);
        settings.changed_by(&moved, false);
        let Some(other_key) = settings.key(other) else {
            panic!("{other} has a line");
        };
        assert_eq!(settings.value(other_key), Some(&SettingValue::Unsigned(77)));
    }

    /// An event of the version the line holds, from another call than the one that gave it (the
    /// host numbers a whole pass), is read again; from that call, it is left. Fault caught: a change
    /// of another writer in the same pass left unseen.
    #[test]
    fn an_event_of_the_same_pass_from_another_call_is_read_again() {
        let (_turn, mut settings, _link, key) = versioned_line();
        settings.take_answered(
            key,
            &state_of(EngineHistorySettings::MAX_STEPS_NAME, "611"),
            (Some(11), WINDOW_CALL),
            false,
        );
        let own = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (11, WINDOW_CALL),
            611,
        );
        settings.changed_by(&own, false);
        assert!(!settings.reread.contains(&key), "its own change: left");
        let other = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (11, OTHER_CALL),
            620,
        );
        settings.changed_by(&other, false);
        assert!(
            settings.reread.contains(&key),
            "another call of the pass: read again"
        );
        assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(611)));
    }

    /// The window on a host of its own (its project), its lines read, and the key of
    /// [`EngineHistorySettings::MAX_STEPS_NAME`]: what the tests of the keeping send nothing to.
    fn keeping_line() -> (
        crate::test_kit::HostTurn,
        crate::test_kit::HostTestFolder,
        EngineSettings,
        EngineHostLink,
        SettingKey,
    ) {
        let mut turn = host_turn();
        let folder = turn.alone();
        let (mut link, served) = match folder.start(&[]) {
            Ok(joined) => joined,
            Err(why) => panic!("the host starts: {why}"),
        };
        let mut settings = EngineSettings::of_host(served.follows);
        assert!(settings.serve_until(&mut link, |settings| {
            !settings.schema_pending() && !settings.waits()
        }));
        let Some(key) = settings.key(EngineHistorySettings::MAX_STEPS_NAME) else {
            panic!("{} has a line", EngineHistorySettings::MAX_STEPS_NAME);
        };
        // Dropped in the reverse order: the link (its host) before the folder, then the turn.
        (turn, folder, settings, link, key)
    }

    /// The answer of `name` with `args` on `link`, waited for.
    fn answered(link: &mut EngineHostLink, name: &str, args: &str) -> Box<Envelope> {
        let asked = match link.call(name, args) {
            CallTicket::Ready(envelope) => return envelope,
            CallTicket::Queued(asked) => asked,
        };
        let mut came = None;
        let done = crate::test_kit::until(|| {
            while let Some(envelope) = link.next_answer() {
                if envelope.invocation == asked {
                    came = Some(envelope);
                }
            }
            came.is_some()
        });
        match came {
            Some(envelope) if done => envelope,
            _ => panic!("{name} answers"),
        }
    }

    /// The line `key` made ready to be kept in the project, as the window leaves it once its
    /// write of the trial (value `kept`, answered in `trial`) is answered and its session read
    /// again is asked: in the save of its level.
    fn in_the_save(settings: &mut EngineSettings, key: SettingKey, (kept, trial): (u64, u64)) {
        settings.gesture(key, |line| {
            line.kept = Some(SettingValue::Unsigned(kept));
            line.trial_version = Some(trial);
            line.version = trial;
            line.gesture.end(Level::Project);
            line.gesture.saving();
        });
        settings.saving.push((Level::Project, vec![key]));
        settings.outbox.clear();
    }

    /// The session read again before a save shows another value than the window wrote, but no
    /// change of the line came since its write (the host brought the value within a limit): the
    /// line goes into the save. Fault caught: a value compared, a clamped value taken for another
    /// writer's, and the window's value written straight in the file.
    #[test]
    fn a_value_the_host_brought_within_a_limit_is_kept_as_written() {
        let (_turn, _folder, mut settings, mut link, key) = keeping_line();
        let names =
            serde_json::json!({ "names": [EngineHistorySettings::MAX_STEPS_NAME] }).to_string();
        let read = answered(&mut link, "setting.get", &names);
        in_the_save(&mut settings, key, (5, 3));
        settings.rechecked(Level::Project, &read);
        assert_eq!(settings.note(key), None, "no other writer said");
        assert!(
            settings
                .outbox
                .iter()
                .any(|(name, _, _, _)| *name == "setting.save"),
            "kept by the save"
        );
    }

    /// A line applied again while the session is read before the save leaves that save: its new
    /// value is kept by the next one. Fault caught: the save of the value before, the new gesture
    /// left without its keeping.
    #[test]
    fn a_line_applied_again_before_its_save_leaves_it() {
        let (_turn, _folder, mut settings, mut link, key) = keeping_line();
        let names =
            serde_json::json!({ "names": [EngineHistorySettings::MAX_STEPS_NAME] }).to_string();
        let read = answered(&mut link, "setting.get", &names);
        in_the_save(&mut settings, key, (5, 3));
        settings.gesture(key, |line| line.gesture.end(Level::Project));
        settings.rechecked(Level::Project, &read);
        assert!(
            !settings
                .outbox
                .iter()
                .any(|(name, _, _, _)| *name == "setting.save"),
            "not in this save"
        );
        // Its new value answered (none waits here), the next save reads the session again.
        assert_eq!(
            settings.saving,
            [(Level::Project, vec![key])],
            "kept by the next"
        );
        assert!(settings.outbox.iter().any(|(name, _, asked, _)| {
            *name == "setting.get" && *asked == Asked::Recheck(Level::Project)
        }));
    }

    /// The session cannot be read again before a save: each line says the refusal, and nothing is
    /// kept nor written. Fault caught: a reading refused taken for a session changed, and a write a
    /// line.
    #[test]
    fn a_reading_refused_before_a_save_is_said_and_keeps_nothing() {
        let (_turn, _folder, mut settings, mut link, key) = keeping_line();
        let refused = answered(
            &mut link,
            "setting.get",
            r#"{"names":["no.such.setting.anywhere"]}"#,
        );
        assert!(refused.error.is_some(), "the reading is refused");
        in_the_save(&mut settings, key, (5, 3));
        settings.rechecked(Level::Project, &refused);
        assert!(matches!(settings.note(key), Some(LineNote::Refused(_))));
        assert!(settings.outbox.is_empty(), "nothing written");
        assert!(settings.saving.is_empty() && settings.keeping.is_empty());
        assert_eq!(settings.line(key).and_then(|line| line.kept.clone()), None);
    }

    /// What comes to the line after the window's write of the trial is sent, in its order: a
    /// teammate's change of a version, or the answer of the write of a version (none: it changed
    /// nothing); both as offsets from the version the line held.
    #[derive(Clone, Copy)]
    enum Arrival {
        Teammate(u64),
        Answer(Option<u64>),
    }

    /// The window's write of the trial of [`EngineHistorySettings::MAX_STEPS_NAME`] sent, then
    /// `arrivals` in their order, then the session read again before the save: what the line
    /// says. The order is forced: nothing is read from the host but the reading.
    fn judged(arrivals: &[Arrival]) -> Option<LineNote> {
        let (_turn, _folder, mut settings, mut link, key) = keeping_line();
        let names =
            serde_json::json!({ "names": [EngineHistorySettings::MAX_STEPS_NAME] }).to_string();
        let read = answered_read(&mut link, &names);
        let base = settings.line(key).map_or(0, |line| line.version);
        settings.gesture(key, |line| {
            line.kept = Some(SettingValue::Unsigned(60));
            line.gesture.end(Level::Project);
        });
        settings.send(key, Step::Write(Level::Trial, SettingValue::Unsigned(60)));
        settings.flush(&mut link);
        for arrival in arrivals {
            match *arrival {
                Arrival::Teammate(offset) => {
                    let teammate = event_of(
                        &settings,
                        EngineHistorySettings::MAX_STEPS_NAME,
                        (base + offset, OTHER_CALL),
                        65,
                    );
                    settings.changed_by(&teammate, false);
                }
                Arrival::Answer(offset) => {
                    let answer = offset.map(|offset| base + offset);
                    let state = state_of(EngineHistorySettings::MAX_STEPS_NAME, "60");
                    settings.take_answered(key, &state, (answer, WINDOW_CALL), true);
                }
            }
        }
        settings.gesture(key, |line| line.gesture.saving());
        settings.saving.push((Level::Project, vec![key]));
        settings.outbox.clear();
        settings.rechecked(Level::Project, &read);
        settings.note(key).cloned()
    }

    /// [`judged`] of a teammate's newer change read before the answer.
    fn teammate_before_the_answer(answered: Option<u64>) -> Option<LineNote> {
        judged(&[Arrival::Teammate(2), Arrival::Answer(answered)])
    }

    /// The window's answer, then a teammate's change of the same pass (the host numbers a pass):
    /// another writer's. Fault caught: a change of the same version taken for the window's own.
    #[test]
    fn a_teammate_of_the_same_pass_after_the_answer_is_another_writer() {
        assert_eq!(
            judged(&[Arrival::Answer(Some(1)), Arrival::Teammate(1)]),
            Some(LineNote::SessionChanged(Level::Project))
        );
    }

    /// A teammate's change of a pass, then the window's answer of the same pass: another writer's.
    /// Fault caught: the answer of the same version taken for the only change of the pass.
    #[test]
    fn a_teammate_of_the_same_pass_before_the_answer_is_another_writer() {
        assert_eq!(
            judged(&[Arrival::Teammate(1), Arrival::Answer(Some(1))]),
            Some(LineNote::SessionChanged(Level::Project))
        );
    }

    /// The reading `names` asks of the host on `link`.
    fn answered_read(link: &mut EngineHostLink, names: &str) -> Box<Envelope> {
        answered(link, "setting.get", names)
    }

    /// A teammate's change read before the answer of the window's write of the trial, which has a
    /// version older than it: the teammate wrote after, and the line says it. Fault caught: the
    /// version of the write taken only when the answer is newer than the line, the teammate's change
    /// lost in the save.
    #[test]
    fn a_teammate_read_before_an_answer_with_a_version_is_another_writer() {
        assert_eq!(
            teammate_before_the_answer(Some(1)),
            Some(LineNote::SessionChanged(Level::Project))
        );
    }

    /// The same, the window's write having changed nothing (no version): the version the line held
    /// when it was sent stands for it, and the teammate's newer change is another writer's. Fault
    /// caught: the line's version at the answer taken, the teammate's change counted as the
    /// window's.
    #[test]
    fn a_teammate_read_before_an_answer_without_a_version_is_another_writer() {
        assert_eq!(
            teammate_before_the_answer(None),
            Some(LineNote::SessionChanged(Level::Project))
        );
    }

    /// The macro gives Global (`all_projects`) to every setting of the editor and of the look of
    /// the controls the window writes, as the host's schema says it. Fault caught: a preference of
    /// the editor that cannot go to Global (Auto falling back to the player's file of one project).
    #[test]
    fn every_preference_of_the_editor_and_of_the_look_takes_all_projects() {
        let mut turn = host_turn();
        let (settings, _link) = turn.settings();
        let mut seen = 0;
        for key in settings.keys() {
            let Some(line) = settings.line(key) else {
                continue;
            };
            let preference =
                line.name.starts_with("editor.") || line.name.starts_with("controls.look");
            if !preference || line.build() {
                continue;
            }
            seen += 1;
            assert!(
                line.admits.level(Level::AllProjects),
                "{} takes Global",
                line.name
            );
        }
        assert!(seen > 0, "preferences read");
    }

    /// The guard of the commands of the window: what it calls to read and write a setting is a
    /// command `setting.*` of the host, the same a terminal, MCP or UTCP calls; no source of the
    /// editor names a command of its own that writes a setting. Fault caught: a write outside the
    /// commands of the host (a command of the editor, a write in a copy of the registry).
    #[test]
    fn the_settings_window_calls_only_setting_commands() {
        use t3dd_base::test_support::{TEST_MODULE_START, texts_in, without_items};

        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let read = |name: &str| crate::test_kit::text_of(&folder.join(name));
        // The window's client of the host, and where it keeps a value (the commands of each level).
        let code: String = ["engine_settings.rs", "settings_target.rs"]
            .into_iter()
            .map(|file| {
                // Its modules of tests left out, wherever they lie; the code after them read.
                without_items(&read(file), &[TEST_MODULE_START])
            })
            .collect();
        // Every name of a command the code holds: a text of words between dots, quoted.
        let named: Vec<&str> = texts_in(&code)
            .into_iter()
            .filter(|text| {
                text.contains('.')
                    && text.split('.').all(|word| {
                        !word.is_empty()
                            && word
                                .chars()
                                .all(|sign| sign.is_ascii_lowercase() || sign == '_')
                    })
            })
            .collect();
        for name in [
            "setting.set",
            "setting.clear",
            "setting.list",
            "setting.get_schema",
        ] {
            assert!(named.contains(&name), "the window calls {name}: {named:?}");
        }
        // The sets left out are named by their types, not as commands.
        let foreign: Vec<&&str> = named
            .iter()
            .filter(|name| !name.starts_with("setting."))
            .filter(|name| !LEFT_OUT.iter().any(|(left, _)| left == *name))
            // A setting the window reads by its name, not a command.
            .filter(|name| **name != StopSettings::USER_FILES_BUDGET_MS_NAME && **name != SettingsWindowSettings::SAVE_TARGET_NAME)
            // The switches of the module of a line, which docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/003-editeur-reglages-surface-de-commande.md §9 lists
            // with the commands of the window (« Turn on », « Reload the module », lot L3).
            .filter(|name| !["module.enable", "module.disable", "module.get_switch_outcome", "module.describe"].contains(*name))
            .collect();
        assert!(
            foreign.is_empty(),
            "the window names other commands: {foreign:?}"
        );
        // The two names of the copy of the registry are gone from every source of the editor.
        let retired = [["editor", "setting.set"], ["editor", "setting.clear"]];
        let mut files = match t3dd_base::test_support::rust_files(&folder) {
            Ok(files) => files,
            Err(error) => panic!("{}: {error}", folder.display()),
        };
        files.retain(|file| !file.ends_with("engine_settings.rs"));
        for file in files {
            let text = crate::test_kit::text_of(&file);
            for [head, tail] in retired {
                let named = format!("\"{head}.{tail}\"");
                assert!(!text.contains(&named), "{} names {named}", file.display());
            }
        }
    }

    /// A write the host refuses is said, with its setting and why, for the log of the window: a
    /// text past the limit in force names the setting of this limit, which the schema only says
    /// the most of. Fault caught: a refusal of the host the window drops in silence, or one that
    /// does not say what to change.
    #[test]
    fn a_write_the_host_refuses_is_said() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        // A text past the length the host takes: the window does not bound it, the host does.
        let name = TextValues::MONO_FAMILY_NAME;
        let long = "x".repeat(TOO_LONG);
        assert_eq!(settings.set(name, &long), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let refused: Vec<(Box<str>, Box<str>)> = settings.take_refused().collect();
        let limit = t3dd_settings::RegistrySettings::MAX_TEXT_BYTES_NAME;
        assert!(
            refused
                .iter()
                .any(|(setting, why)| &**setting == name && why.contains(limit)),
            "{refused:?}"
        );
    }

    /// Fixed (structure): a text longer than the host takes (`setting.max_text_bytes`).
    const TOO_LONG: usize = 1 << 20;

    /// The settings of `link` and its switch are put in force by the host of the editor (its entry
    /// point opens on them, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): their lines never say a value changes nothing
    /// yet; that of a module whose values the editor does not take still says it. Fault caught: the window
    /// telling the person that `module.link.initial_state` or `link.*` does nothing.
    #[test]
    fn the_lines_of_link_and_its_switch_are_put_in_force() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let (head, tail) =
            t3dd_settings::key_template_parts(t3dd_module::ModuleStateSettings::INITIAL_STATE_NAME);
        let applied = |name: &str| {
            let Some(key) = settings.key(name) else {
                panic!("{name} has its line");
            };
            settings.line(key).is_some_and(|line| line.applied)
        };
        assert!(
            applied(&format!("{head}{}{tail}", t3dd_link::MODULE_NAME.0)),
            "the switch of link is put in force"
        );
        assert!(
            applied(t3dd_link::LinkSettings::SOCKET_DIR_NAME),
            "a setting of link is put in force"
        );
        assert!(
            applied(&format!("{head}{}{tail}", t3dd_gpu::MODULE_NAME.0)),
            "the switch of the device the main window is shown on is put in force"
        );
        assert!(
            applied(&format!("{head}{}{tail}", t3dd_renderer::MODULE_NAME.0)),
            "the switch of what draws the view is put in force"
        );
        assert!(
            !applied(&format!("{head}{}{tail}", t3dd_input::MODULE_NAME.0)),
            "the switch of a module whose values the editor does not take says it changes nothing yet"
        );
    }

    /// A setting the session does not admit but the file of the player does is written there by
    /// the window, never greyed. Fault caught: a setting of the person the window can no longer set.
    #[test]
    fn a_setting_of_the_player_alone_is_written_in_its_file() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let found = (0..settings.lines.len())
            .filter_map(|rank| u32::try_from(rank).ok())
            .map(SettingKey)
            .find(|key| {
                settings.line(*key).is_some_and(|line| {
                    EngineSettings::direct_level(line) == Some(Level::Player)
                        && line.kind == LineKind::Bool
                        && line.applied
                })
            });
        let Some(key) = found else {
            panic!("a switch the file of the player alone sets");
        };
        assert_eq!(settings.greyed(key), None, "set by the window");
        let name = settings.line_name(key.0).to_owned();
        let Some(SettingValue::Bool(now)) = settings.value(key).cloned() else {
            panic!("{name} holds a switch");
        };
        assert_eq!(settings.set(&name, &(!now).to_string()), Ok(()));
        assert!(holds(
            &mut settings,
            &mut link,
            &name,
            &SettingValue::Bool(!now)
        ));
        assert_eq!(settings.reset(&name), Ok(()));
        assert!(holds(
            &mut settings,
            &mut link,
            &name,
            &SettingValue::Bool(now)
        ));
    }

    /// Window › Show › Engine statistics: the panel of measures is shown at the opening, each click
    /// shows the other state, over a value of the session too, and its line is not greyed. Fault to be
    /// seen: the value written under the one of the session, which masks it.
    #[test]
    fn the_row_of_the_measures_shows_and_hides_their_panel() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        assert!(settings.measures_shown(), "shown at the opening");
        let key = settings.key(MEASURES);
        assert_eq!(key.and_then(|key| settings.greyed(key)), None);
        assert_eq!(settings.set(MEASURES, "true"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        for shown in [false, true] {
            assert_eq!(settings.toggle_measures(), Ok(()));
            assert!(
                settings.serve_until(&mut link, |settings| settings.measures_shown() == shown),
                "the panel shown: {shown}"
            );
            assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        }
    }

    /// The value the file of the project gives is the one the window shows: the host read the
    /// file. Fault caught: a copy of the registry that reads no file.
    #[test]
    fn the_window_reads_the_value_of_the_project_file() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        let name = crate::test_kit::PROJECT_VALUE.0;
        assert!(
            holds(
                &mut settings,
                &mut link,
                name,
                &crate::test_kit::PROJECT_VALUE.1
            ),
            "{name} as the file of the project gives it"
        );
        let Some(key) = settings.key(name) else {
            panic!("{name} has a line");
        };
        assert!(
            settings.changed(key),
            "given by the project, not by its default"
        );
    }

    /// A value the window writes is the value the host runs: another caller of the host reads it.
    /// Fault caught: two registries, the window's and the host's.
    #[test]
    fn a_value_set_in_the_window_is_the_value_the_host_runs() {
        let mut turn = host_turn();
        let (mut window, mut window_link) = turn.settings();
        let (mut agent, mut agent_link) = turn.settings();
        let name = EditorSettings::LOG_LINES_NAME;
        assert_eq!(window.set(name, "17"), Ok(()));
        assert!(holds(
            &mut window,
            &mut window_link,
            name,
            &SettingValue::Unsigned(17)
        ));
        assert!(
            holds(
                &mut agent,
                &mut agent_link,
                name,
                &SettingValue::Unsigned(17)
            ),
            "another caller of the host reads what the window wrote"
        );
        assert!(
            window.serve_until(&mut window_link, |settings| settings.editor().log_lines
                == 16 + 1),
            "the editor runs it"
        );
    }

    /// Every choice of the schema of the host is a choice of the window, its names those of the
    /// static declaration of its set: none read only for want of a name, none kept by a copy for
    /// ever. Fault caught: a choice the editor finds no declaration of, its line no longer set.
    #[test]
    fn every_choice_of_the_schema_is_a_choice_of_the_window_by_its_declared_names() {
        let mut turn = host_turn();
        let (settings, mut link) = turn.settings();
        let Some(envelope) = link.call(SCHEMA_CALL.0, SCHEMA_CALL.1).ready() else {
            panic!("the schema comes at once");
        };
        let Some(schema) = envelope.result_as::<SchemaResult>() else {
            panic!("a schema");
        };
        let document: serde_json::Value = match serde_json::from_str(&schema.schema) {
            Ok(document) => document,
            Err(error) => panic!("{error}"),
        };
        let Some(defs) = document.get("$defs").and_then(serde_json::Value::as_object) else {
            panic!("settings defined");
        };
        let mut choices = 0;
        let mut not_set = Vec::new();
        for (name, entry) in defs {
            let shape = entry
                .get("anyOf")
                .and_then(serde_json::Value::as_array)
                .and_then(|forms| forms.first())
                .unwrap_or(entry);
            if shape.get("enum").is_none() {
                continue;
            }
            choices += 1;
            let kind = settings.key(name).and_then(|key| settings.kind(key));
            if !matches!(kind, Some(LineKind::Choice | LineKind::MaybeChoice)) {
                not_set.push(name.clone());
            }
        }
        assert!(choices > 20, "{choices}");
        assert!(
            not_set.is_empty(),
            "choices the window does not set: {not_set:?}"
        );
    }

    /// No setting a command changes stays read only in the window (issue 369): each kind of the
    /// schema has a field. Fault caught: a list, a rate, a value that may be absent, only read.
    #[test]
    fn no_setting_a_command_changes_is_only_read_by_the_window() {
        let mut turn = host_turn();
        let (settings, mut link) = turn.settings();
        let Some(envelope) = link.call(SCHEMA_CALL.0, SCHEMA_CALL.1).ready() else {
            panic!("the schema comes at once");
        };
        let Some(schema) = envelope.result_as::<SchemaResult>() else {
            panic!("a schema");
        };
        let document: serde_json::Value = match serde_json::from_str(&schema.schema) {
            Ok(document) => document,
            Err(error) => panic!("{error}"),
        };
        let read_only: Vec<String> = settings
            .keys()
            .filter(|key| {
                let schema = document["$defs"][settings.line_name(key.0)].to_string();
                let absent = schema.contains(r#"{"type":"null"}"#);
                match settings.kind(*key) {
                    Some(LineKind::MaybeChoice | LineKind::Shaped) => false,
                    Some(LineKind::Other) | None => true,
                    // A value that may be absent, in a field that cannot say it is.
                    Some(_) => absent,
                }
            })
            .map(|key| {
                let name = settings.line_name(key.0);
                format!(
                    "{name} (written: {}): {}",
                    settings.settable(key),
                    document["$defs"][name]
                )
            })
            .collect();
        assert!(read_only.is_empty(), "{}", read_only.join("\n"));
    }

    /// Every setting of every set the host carries — the modules the editor declares among them —
    /// has its line in the window; a setting with keys, one per key at least. Fault caught: a set of
    /// `gpu`, `input` or `link` forgotten (taken from the time 1 of the calibrator).
    #[test]
    fn the_settings_window_shows_every_set_its_modules_declare() {
        let mut turn = host_turn();
        let (settings, _link) = turn.settings();
        let sets = match linked_sets() {
            Ok(sets) => sets,
            Err(message) => panic!("{message}"),
        };
        let mut missing = Vec::new();
        for set in &sets {
            for setting in set.settings {
                let shown = match setting.name.split_once(".*") {
                    // One line per key: the name with a key in place of its star.
                    Some((head, tail)) => settings
                        .names()
                        .any(|name| name.starts_with(head) && name.ends_with(tail)),
                    None => settings.key(setting.name).is_some(),
                };
                if !shown && !KEYS_OF_NONE.contains(&setting.name) {
                    missing.push(setting.name);
                }
            }
        }
        assert!(missing.is_empty(), "settings with no line: {missing:?}");
        // A setting with keys left out here is one no key has yet: the first key ends the excuse.
        for name in KEYS_OF_NONE {
            if let Some((head, tail)) = name.split_once(".*") {
                assert!(
                    !settings
                        .names()
                        .any(|line| line.starts_with(head) && line.ends_with(tail)),
                    "{name} has a line now: take it out of KEYS_OF_NONE"
                );
            }
        }
        for module in ["gpu.", "input.", "window.", "link.", "present.", "module."] {
            assert!(
                settings.names().any(|name| name.starts_with(module)),
                "the settings of {module}"
            );
        }
        assert!(settings.len() > 900, "{}", settings.len());
    }

    /// The settings with keys of which no module the editor declares has a key yet: one line per
    /// key, none today; the first module that declares one gives it its line.
    const KEYS_OF_NONE: [&str; 2] = [
        "frame.family.*.budget_permille",
        "ecs.relation.on_target_destroyed.*",
    ];

    /// The page of the settings shows one line of `ecs.relation.on_target_destroyed.*` per type of
    /// link the modules of its host declare, the hierarchy apart, by the key of each: here a host
    /// of an editor whose module of the tests declares two (`t3dd_engine::test_support::
    /// WITH_BONDS`; `004-monde-entites-et-composants` 52.4, `013-surface-de-commande.md` precision 79 point 1). Fault caught:
    /// the lines of a type of link missing from the page, which the modules of the editor, none
    /// of which declares a link today, cannot show.
    #[cfg(debug_assertions)]
    #[test]
    fn the_editor_shows_one_line_per_link_type() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let launch = t3dd_engine::HostLaunch {
            kind: t3dd_base::HostKind::Editor,
            profile: t3dd_base::HostProfile::Development,
            arguments: crate::engine_host::arguments(&folder.project(), &[], &folder.facts()),
            sets: crate::engine_host::passed_sets(),
            program: t3dd_engine::ProgramCommands::NONE,
        };
        let host =
            match t3dd_engine::start_declaring(launch, &t3dd_engine::test_support::WITH_BONDS, &[])
            {
                Ok(host) => host,
                Err(error) => panic!("the host starts: {}", t3dd_engine::error_text(&error)),
            };
        let commands = host.commands();
        let wake = crate::engine_host::HostWake::new();
        let mut source = match commands.open_local_source(
            t3dd_command::CallOrigin::Local,
            t3dd_command::Grants::NONE.grant(t3dd_command::Effect::Observe),
            (t3dd_command::AuthorKind::Person, 0),
            Box::new(crate::engine_host::WindowWaker(wake)),
        ) {
            Ok(source) => source,
            Err(error) => panic!("a source of calls: {error}"),
        };
        let read = read_schema(commands, &mut source);
        let _closed = source.close(commands);
        let schema = match read {
            Ok(schema) => schema,
            Err(why) => panic!("{why}"),
        };
        let mut settings = EngineSettings::of_host(FollowBox::new());
        settings.take_schema_now(schema);
        let (head, tail) = t3dd_settings::key_template_parts(
            t3dd_ecs::settings::EcsRelationSettings::ON_TARGET_DESTROYED_NAME,
        );
        let mut lines: Vec<&str> = settings
            .names()
            .filter(|name| name.starts_with(head) && name.ends_with(tail))
            .collect();
        lines.sort_unstable();
        assert_eq!(
            lines,
            [
                format!("{head}bonds_tie{tail}"),
                format!("{head}threads{tail}")
            ],
            "one line per type of link, by its key"
        );
    }

    /// A burst of changes of another caller that overflows the events the window follows: one
    /// return of many settings at once, on a host whose queues of events hold the least the
    /// settings admit, its last events lost, the one of the line followed among them. The window,
    /// which reads the events at one wake once they are all sorted, reads the values again for the
    /// losses, and its line ends on the last value. Fault caught: losses not read again, the line
    /// left on the value before the burst.
    #[test]
    fn a_burst_past_the_ring_of_the_events_ends_on_the_last_value() {
        let mut turn = host_turn();
        let least = t3dd_command::settings::bounds::EVENT_RING_CAPACITY_LEAST;
        let folder = turn.alone_on(Some(&format!(
            "format = \"t3dd.settings.v1\"\n[values]\n\"event.ring_capacity\" = {least}\n"
        )));
        let (mut window_link, served) = match folder.start(&[]) {
            Ok(joined) => joined,
            Err(why) => panic!("the host starts: {why}"),
        };
        let mut window = EngineSettings::of_host(served.follows);
        window.read_schema_now(&mut window_link);
        assert!(window.serve_until(&mut window_link, |settings| !settings.waits()));
        let mut agent_link = match window_link.beside() {
            Ok(link) => link,
            Err(why) => panic!("a source of calls: {why}"),
        };
        let marker = EngineHistorySettings::MAX_STEPS_NAME;
        let Some(marker_key) = window.key(marker) else {
            panic!("{marker} has a line");
        };
        // The switches and whole numbers of the editor and of the controls the session writes, at
        // their defaults, each with another value it admits, by their rank in the registry: the
        // line followed is the last, its event after the others in the pass that returns them all.
        let mut switches: Vec<(SettingKey, String, SettingValue, String)> = window
            .names()
            .filter(|named| named.starts_with("editor.") || named.starts_with("controls."))
            .filter_map(|named| {
                let found = window.key(named)?;
                let line = window.line(found)?;
                if EngineSettings::direct_level(line) != Some(Level::Trial) || line.changed {
                    return None;
                }
                let now = line.value.clone()?;
                let other = match (&now, line.whole_range) {
                    (SettingValue::Bool(on), _) => (!on).to_string(),
                    (SettingValue::Unsigned(number), Some((low, high))) => {
                        let number = i128::from(*number);
                        if number == low { high } else { low }.to_string()
                    }
                    (SettingValue::Signed(number), Some((low, high))) => {
                        let number = i128::from(*number);
                        if number == low { high } else { low }.to_string()
                    }
                    _ => return None,
                };
                Some((found, named.to_owned(), now, other))
            })
            .collect();
        switches.sort_by_key(|(found, ..)| found.index());
        let Some((key, _, declared, _)) = switches.last().cloned() else {
            panic!("settings of the editor");
        };
        assert!(
            switches.len() > least as usize,
            "{} settings, more than {least} needed",
            switches.len()
        );
        // Each one given its other value, one call each: their events read by the window.
        let mut asked = Vec::with_capacity(switches.len());
        for (_, named, _, other) in &switches {
            let args = serde_json::json!({"name": named, "value": other}).to_string();
            // A local source never waits: a call refused while the queue of the track is full is
            // sent again once the host took some, as an agent by the entry point would wait.
            let queued = crate::test_kit::until(|| {
                match agent_link.call("setting.set", &args) {
                    CallTicket::Queued(invocation) => {
                        asked.push(invocation);
                        true
                    }
                    CallTicket::Ready(_) => {
                        // The answers read meanwhile, as the agent would read them.
                        while let Some(answer) = agent_link.next_answer() {
                            asked.retain(|invocation| *invocation != answer.invocation);
                        }
                        false
                    }
                }
            });
            assert!(queued, "{named} is queued");
        }
        let answered = crate::test_kit::until(|| {
            while let Some(answer) = agent_link.next_answer() {
                asked.retain(|invocation| *invocation != answer.invocation);
            }
            asked.is_empty()
        });
        assert!(answered, "the writes are answered");
        assert!(window.serve_until(&mut window_link, |settings| {
            !settings.waits() && settings.value(key).is_some_and(|value| *value != declared)
        }));
        // The burst: one return of them all, in one pass of the host, more events than its queue
        // holds before the sorter takes them.
        let names: Vec<&str> = switches
            .iter()
            .map(|(_, named, ..)| named.as_str())
            .collect();
        let args = serde_json::json!({ "names": names }).to_string();
        let CallTicket::Queued(burst) = agent_link.call("setting.clear", &args) else {
            panic!("the return is answered by the host");
        };
        assert!(
            crate::test_kit::until(|| {
                std::iter::from_fn(|| agent_link.next_answer())
                    .any(|answer| answer.invocation == burst)
            }),
            "the burst is answered"
        );
        // The host sorts the events of a lot at its end, after its answers: an answer read does not
        // say its event is sorted. A write of another setting runs in a later lot, which finds the
        // queue of the events empty: its event is never lost, and comes after every event of the
        // burst and every mark of its losses. Read by the other caller, it says all are sorted: no
        // delay is waited for, only that event.
        let marked = if window.value(marker_key) == Some(&SettingValue::Unsigned(MARKER_STEPS)) {
            MARKER_STEPS + 1
        } else {
            MARKER_STEPS
        };
        let args = serde_json::json!({"name": marker, "value": marked.to_string()}).to_string();
        let _ = agent_link.call("setting.set", &args);
        let changed = agent_link.changed_topic();
        let mut burst_seen = false;
        let sorted = crate::test_kit::until(|| {
            while agent_link.next_answer().is_some() {}
            let mut marker_seen = false;
            while let Some(read) = agent_link.read_events(usize::MAX) {
                if read.events.is_empty() && read.gaps.is_empty() {
                    break;
                }
                for record in &read.events {
                    if Some(t3dd_command::TopicId(record.topic)) != changed {
                        continue;
                    }
                    let Some(event) = SettingChangedEvent::from_words(&record.payload) else {
                        continue;
                    };
                    burst_seen |= event.key == key;
                    marker_seen |= event.key == marker_key
                        && event.new == Some(SettingValue::Unsigned(marked));
                }
            }
            marker_seen
        });
        assert!(sorted, "the write after the burst is sorted");
        assert!(
            !burst_seen,
            "the event of the line followed in the burst is lost"
        );
        // Read by the window only now, at one wake; what it asks again is then answered.
        window.serve(&mut window_link);
        assert!(window.serve_until(&mut window_link, |settings| !settings.waits()));
        assert_eq!(window.value(key), Some(&declared));
    }

    /// Fixed (structure): the value the write after the burst gives `history.max_steps` (or the
    /// next one, when it holds it already), within its bounds.
    const MARKER_STEPS: u64 = 321;

    /// What another caller writes while the window is open shows in it, by `setting.changed`.
    /// Fault caught: a window that does not follow the other writers.
    #[test]
    fn an_agent_write_shows_in_the_open_window() {
        let mut turn = host_turn();
        let (mut window, mut window_link) = turn.settings();
        let (mut agent, mut agent_link) = turn.settings();
        let name = EditorSettings::WHEEL_ROWS_NAME;
        let Some(key) = window.key(name) else {
            panic!("{name} has a line");
        };
        assert!(window.serve_until(&mut window_link, |settings| {
            settings.value(key).is_some()
        }));
        assert_eq!(agent.set(name, "7"), Ok(()));
        agent.serve(&mut agent_link);
        assert!(
            holds(
                &mut window,
                &mut window_link,
                name,
                &SettingValue::Float(7.0)
            ) || holds(
                &mut window,
                &mut window_link,
                name,
                &SettingValue::Unsigned(7)
            ),
            "the window shows what the agent wrote"
        );
        assert!(window.changed(key));
    }

    /// Another caller writes a value equal to its default while the window is open, then clears
    /// it: the value never moves, its origin does, and the line follows it (the level that gives
    /// it, the mark « modified »), by `setting.origin.changed`. Each step is waited for by calls
    /// answered, never by a delay. Fault caught: a line that kept its former origin until the next
    /// reading, since `setting.changed` does not go out for an origin alone.
    #[test]
    fn an_origin_moved_alone_by_another_caller_shows_in_the_open_window() {
        let mut turn = host_turn();
        let (mut window, mut window_link) = turn.settings();
        let (_agent, mut agent_link) = turn.settings();
        let name = EditorSettings::WHEEL_ROWS_NAME;
        let Some(key) = window.key(name) else {
            panic!("{name} has a line");
        };
        assert!(window.serve_until(&mut window_link, |settings| {
            !settings.waits() && settings.value(key).is_some()
        }));
        assert_eq!(window.given(key), Some(&Given::Default));
        assert!(!window.changed(key));
        let Some(SettingValue::Float(rows)) = window.value(key).cloned() else {
            panic!("{name} holds a float");
        };
        let declared = SettingValue::Float(rows);
        // The agent's call answered: its lot ended, its events sorted. A fence of the window, sent
        // after it, is answered in a later lot: the events wait for the window's next reading.
        fn answered(link: &mut EngineHostLink, command: &str, args: &str) {
            let CallTicket::Queued(ticket) = link.call(command, args) else {
                panic!("{command} is answered by the host");
            };
            assert!(
                crate::test_kit::until(|| {
                    std::iter::from_fn(|| link.next_answer())
                        .any(|answer| answer.invocation == ticket)
                }),
                "{command} is answered"
            );
        }
        fn seen(window: &mut EngineSettings, link: &mut EngineHostLink) {
            window.fence();
            assert!(window.serve_until(link, |settings| !settings.waits()));
            window.serve(link);
            assert!(window.serve_until(link, |settings| !settings.waits()));
        }
        let words = rows.to_string();
        let args = serde_json::json!({"name": name, "value": words}).to_string();
        answered(&mut agent_link, "setting.set", &args);
        seen(&mut window, &mut window_link);
        assert_eq!(window.value(key), Some(&declared));
        assert_eq!(window.given(key), Some(&Given::Level(Level::Trial)));
        assert!(window.changed(key));
        let args = serde_json::json!({ "names": [name] }).to_string();
        answered(&mut agent_link, "setting.clear", &args);
        seen(&mut window, &mut window_link);
        assert_eq!(window.value(key), Some(&declared));
        assert_eq!(window.given(key), Some(&Given::Default));
        assert!(!window.changed(key));
    }

    /// An origin moved alone: the line is read again and the provenance it held for the former
    /// origin is forgotten, for another writer and for a call of the window that wrote another
    /// line; the line the window's call wrote is left to its answer. Faults caught: a call of the
    /// window that moved the origin of other lines (a selector of profile) left them stale; a
    /// provenance of the former origin still shown when the level stays (`"auto"` written).
    #[test]
    fn an_origin_moved_alone_reads_the_line_again_unless_the_window_wrote_it() {
        let (_turn, mut settings, _link, key) = versioned_line();
        let Some(other) = settings.key(EditorSettings::WHEEL_ROWS_NAME) else {
            panic!("{} has a line", EditorSettings::WHEEL_ROWS_NAME);
        };
        let held = |settings: &mut EngineSettings, key: SettingKey| {
            if let Some(line) = settings.lines.get_mut(key.index()) {
                line.live.set_origin(Origin {
                    candidates: Box::default(),
                    would_return: None,
                    reads: Box::default(),
                    outweighed_by: None,
                });
            }
        };
        let moved = |settings: &EngineSettings, key: SettingKey, invocation: u64| {
            let mut event = event_of(
                settings,
                EngineHistorySettings::MAX_STEPS_NAME,
                (40, invocation),
                0,
            );
            event.key = key;
            event.new = None;
            event
        };
        // The window's call of `key` answered: its line is left; another line it moved is read.
        settings.take_answered(
            key,
            &state_of(EngineHistorySettings::MAX_STEPS_NAME, "611"),
            (Some(40), WINDOW_CALL),
            false,
        );
        held(&mut settings, key);
        held(&mut settings, other);
        settings.origin_moved(&moved(&settings, key, WINDOW_CALL), true);
        assert!(settings.reread.is_empty());
        assert!(settings.origin(key).is_some(), "its answer holds its state");
        settings.origin_moved(&moved(&settings, other, WINDOW_CALL), true);
        assert_eq!(settings.reread, [other]);
        assert!(
            settings.origin(other).is_none(),
            "the former provenance is forgotten"
        );
        // A call of the window still in flight for `other`: its line is left as well.
        settings.reread.clear();
        let call = (3 << 32) | 5;
        settings.asked.push((
            t3dd_settings::commands::invocation_of(call),
            Asked::Write(other, false),
        ));
        settings.origin_moved(&moved(&settings, other, call), true);
        assert!(settings.reread.is_empty());
        // A keeping of the window at a level still in flight: the lines it saves are left, its
        // answer reads them back.
        let kept = (3 << 32) | 6;
        settings.saving.push((Level::Project, vec![key]));
        settings.asked.push((
            t3dd_settings::commands::invocation_of(kept),
            Asked::Saved(Level::Project),
        ));
        settings.origin_moved(&moved(&settings, key, kept), true);
        assert!(settings.reread.is_empty());
        assert!(settings.origin(key).is_some(), "its answer reads it back");
        // A line the keeping does not save, moved by it all the same: read again.
        settings.origin_moved(&moved(&settings, other, kept), true);
        assert_eq!(settings.reread, [other]);
        settings.reread.clear();
        // Another writer: read again, whichever line.
        settings.origin_moved(&moved(&settings, key, OTHER_CALL), false);
        assert_eq!(settings.reread, [key]);
        assert!(settings.origin(key).is_none());
    }

    /// A window that waits for nothing sends nothing and moves nothing: no call, no reading, no
    /// version at a look. Fault caught: a work at each image (a reading of the values asked again).
    #[test]
    fn the_open_settings_window_at_rest_asks_no_image_and_no_call() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let version = settings.version();
        for _ in 0..100 {
            assert!(!settings.serve(&mut link), "nothing moved at rest");
            assert!(!settings.waits(), "no call at rest");
        }
        assert_eq!(settings.version(), version);
    }

    /// The answer of a scalar written updates its line in place with no allocation. Fault caught: an
    /// allocation per answer (the value read through a tree of JSON, a text of its words).
    #[test]
    fn a_value_answered_updates_its_line_without_allocating() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let name = EngineHistorySettings::MAX_STEPS_NAME;
        let Some(key) = settings.key(name) else {
            panic!("{name} has a line");
        };
        let args = serde_json::json!({"name": name, "value": "321"}).to_string();
        let envelope = {
            let _ = link.call("setting.set", &args);
            let mut answered = None;
            let came = crate::test_kit::until(|| {
                answered = link.next_answer();
                answered.is_some()
            });
            assert!(came, "the answer comes");
            answered
        };
        let Some(envelope) = envelope else {
            panic!("an answer");
        };
        let counted = allocation_counter::measure(|| {
            settings.answer(Asked::Write(key, true), &envelope);
        });
        assert_eq!(counted.count_total, 0, "the answer allocated");
        assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(321)));
    }

    /// The end of the host is waited for as long as the host holds its budget and the margin of
    /// the editor: those the command line gives, the budget as the host resolves it (its schema and
    /// its value waited for when the editor stops it before they came), then values written after
    /// the start; the bound of a close, of a host started again, and of a link dropped.
    /// Fault caught: the bound read from the command line or the schema alone, a budget or a margin
    /// written by the session left out; the schema of the window read without the right to read,
    /// its lines never made.
    #[test]
    fn the_end_of_the_host_is_waited_for_as_long_as_the_host_holds() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let given = host_words(&[
            (
                EngineHostSettings::STOP_MARGIN_MS_NAME,
                String::from("5123"),
            ),
            (
                StopSettings::USER_FILES_BUDGET_MS_NAME,
                String::from("7321"),
            ),
        ]);
        let (mut link, served) = match folder.start(&given) {
            Ok(joined) => joined,
            Err(why) => panic!("the host starts: {why}"),
        };
        let mut settings = EngineSettings::of_host(served.follows);
        // Stopped at once, before its schema came to the window: waited for.
        assert!(settings.schema_pending());
        assert_eq!(
            settings.stop_wait(Some(&mut link), TEST_WAIT_LIMIT, &mut || {}),
            std::time::Duration::from_millis(5_123 + 7_321),
            "the budget the host resolves, the margin of the command line"
        );
        assert_eq!(settings.unreadable(), None, "the schema is read");
        assert!(settings.len() > 0, "its lines made");
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        assert_eq!(
            settings.set(EngineHostSettings::STOP_MARGIN_MS_NAME, "1234"),
            Ok(())
        );
        assert_eq!(
            settings.set(StopSettings::USER_FILES_BUDGET_MS_NAME, "2345"),
            Ok(())
        );
        let wanted = std::time::Duration::from_millis(1_234 + 2_345);
        assert!(settings.serve_until(&mut link, |settings| {
            !settings.waits() && settings.stop_bound_now() == wanted
        }));
        // The last part of the close follows both, with no setting of its own to change.
        let last = t3dd_base::saturated_u32_of(crate::closing::last_needed_ms(1_234 + 2_345));
        assert!(
            settings.serve_until(&mut link, |settings| {
                settings.followed().scene_file.now().rescue_wait_most_ms == last
            }),
            "the last part of the close holds the stop asked"
        );
        assert_eq!(
            settings.stop_wait(Some(&mut link), TEST_WAIT_LIMIT, &mut || {}),
            wanted
        );
        assert_eq!(
            link.stop_bound(),
            Some(wanted),
            "a link dropped waits as long"
        );
        link.stop();
    }

    /// The end of a host whose main track the window holds is waited for as long as it holds, its
    /// budget read through that track, played while the window waits: the budget is asked, then the
    /// track played so that the call crosses it, then its answer waited for. Fault caught: the
    /// track played before the ask, the call left on it, the whole wait spent for nothing (a launch
    /// on another project waits the bound of the start of the editor).
    #[test]
    fn the_end_of_a_host_whose_track_the_window_holds_is_read_through_that_track() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let given = host_words(&[
            (
                EngineHostSettings::STOP_MARGIN_MS_NAME,
                String::from("5123"),
            ),
            (
                StopSettings::USER_FILES_BUDGET_MS_NAME,
                String::from("7321"),
            ),
        ]);
        let (mut link, served, opener, wake) = host_of_the_editor(&folder, &given);
        let (mut held, limits, budget) = track_taken(opener, &wake);
        let mut settings = EngineSettings::of_host(served.follows);
        let mut tick = 0_u64;
        let began = std::time::Instant::now();
        let bound = settings.stop_wait(Some(&mut link), TEST_WAIT_LIMIT, &mut || {
            held.play_alone(limits, budget, tick);
            tick += 1;
        });
        assert_eq!(
            bound,
            std::time::Duration::from_millis(5_123 + 7_321),
            "the budget the host resolves, read through the track the window holds"
        );
        assert!(
            began.elapsed() < TEST_WAIT_LIMIT,
            "read before the wait ran out: {:?}",
            began.elapsed()
        );
        drop(held);
        link.stop();
    }

    /// A host started on `folder` with `given`, its main track held by the program, the window's
    /// opener of it, and the wake of the window: a host as the editor starts it.
    fn host_of_the_editor(
        folder: &crate::test_kit::HostTestFolder,
        given: &[(&str, String)],
    ) -> (
        EngineHostLink,
        crate::engine_host::Served,
        crate::engine_host::TrackOpener,
        std::sync::Arc<crate::engine_host::HostWake>,
    ) {
        let wake = crate::engine_host::HostWake::new();
        let started = crate::engine_host::HostStart::begin(
            crate::engine_host::arguments(&folder.project(), given, &folder.facts()),
            (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
            &FOLLOWED,
            (
                std::sync::Arc::clone(&wake),
                crate::engine_host::EDITOR_PROGRAM,
            ),
        )
        .join(TEST_WAIT_LIMIT);
        let (link, mut served) = match started {
            Ok(joined) => joined,
            Err(absent) => panic!("the host starts: {}", absent.why),
        };
        let Some(opener) = served.track.take() else {
            panic!("the editor holds the main track of its host");
        };
        (link, served, opener, wake)
    }

    /// The main track of `opener` taken by the window, its limits, and the budget of a boundary
    /// played at the rate assumed.
    fn track_taken(
        opener: crate::engine_host::TrackOpener,
        wake: &std::sync::Arc<crate::engine_host::HostWake>,
    ) -> (
        crate::engine_host::HeldTrack,
        t3dd_command::PlayLimits,
        t3dd_command::BoundaryBudget,
    ) {
        let limits = match crate::session::track_limits_of_any_rate() {
            Ok(limits) => limits,
            Err(why) => panic!("the limits of the track: {why}"),
        };
        let held = match opener.open(&limits, wake) {
            Ok((_, held)) => held,
            Err(why) => panic!("the window takes the track: {why}"),
        };
        let budget =
            crate::session::step_budget(crate::settings::PresentSettings::ASSUMED_RATE_HZ_DEFAULT);
        (held, limits, budget)
    }

    /// A page refused while the main track is open is a refusal of `setting.list` itself: never
    /// asked again, whatever its code; the same code read while the track was not open asks it
    /// again, once the track opens; the list asked again from the first asks it no second time.
    /// Fault caught: a refusal of the command taken for one of the track, the page asked again at
    /// every look, without end.
    #[test]
    fn a_page_refused_by_the_list_itself_is_not_asked_again() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let (mut link, served, opener, _wake) = host_of_the_editor(&folder, &[]);
        let mut settings = EngineSettings::of_host(served.follows);
        // Its schema read and its first page asked while the window holds no track: refused by
        // the track, and not asked again while the track is not open, look after look.
        assert!(settings.serve_until(&mut link, |settings| settings.len() > 0));
        assert!(!link.main_track_open(), "the track is not open");
        assert_eq!(
            settings.page_again,
            PageAgain::TrackOpen,
            "the page refused by the track"
        );
        let lists = |link: &EngineHostLink| {
            link.sent()
                .iter()
                .filter(|(name, _)| name == "setting.list")
                .count()
        };
        let asked = lists(&link);
        for _ in 0..3 {
            settings.serve(&mut link);
        }
        assert_eq!(
            lists(&link),
            asked,
            "no page asked while the track is not open"
        );
        assert_eq!(
            settings.page_again,
            PageAgain::TrackOpen,
            "still asked once the track opens"
        );
        let refused = answered(&mut link, "event.read", r#"{"topics":["no.such.topic"]}"#);
        assert_eq!(
            refused.error_code(),
            Some(t3dd_command::codes::NOT_FOUND),
            "a refusal of the code a track gives too"
        );
        // The track open: the command refused it, not the track.
        settings.page_again = PageAgain::No;
        settings.main_open = true;
        settings.answer(Asked::Page, &refused);
        assert_eq!(
            settings.page_again,
            PageAgain::No,
            "a refusal of the list is not asked again"
        );
        // The track not open: refused by it, asked again once it opens.
        settings.main_open = false;
        settings.answer(Asked::Page, &refused);
        assert_eq!(
            settings.page_again,
            PageAgain::TrackOpen,
            "a refusal of the track is asked again"
        );
        // The list read again from the first: that asking stands for it.
        settings.ask_page(None);
        assert_eq!(settings.page_again, PageAgain::No, "the list asked once");
        link.give_back(refused);
        link.stop();
        drop(opener);
    }

    /// A page refused `busy`, the queue of the main track full (a burst of calls from a terminal
    /// or an agent), is asked again once the delay the track advises has passed, never before, and
    /// the values of the host reach the window. Fault caught: a page refused `busy` forgotten, the
    /// window of settings left on old values.
    #[test]
    fn a_page_refused_busy_is_asked_again_after_its_delay() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let given = host_words(&[(
            StopSettings::USER_FILES_BUDGET_MS_NAME,
            String::from("7321"),
        )]);
        let (mut link, served, opener, wake) = host_of_the_editor(&folder, &given);
        let (mut held, limits, budget) = track_taken(opener, &wake);
        let mut settings = EngineSettings::of_host(served.follows);
        // A burst, the track not played meanwhile: until a call is refused `busy`.
        let mut full = false;
        for _ in 0..u16::MAX {
            if let CallTicket::Ready(envelope) =
                link.call("setting.get", r#"{"names":["setting.list_page_size"]}"#)
            {
                full = envelope.error_code() == Some(t3dd_command::codes::BUSY);
                link.give_back(envelope);
                if full {
                    break;
                }
            }
        }
        assert!(full, "the burst fills the queue");
        // Its schema read and its first page asked while the queue is full: refused `busy`.
        assert!(settings.serve_until(&mut link, |settings| settings.len() > 0));
        assert_eq!(
            settings.page_again,
            PageAgain::Busy,
            "the page refused busy waits"
        );
        // No boundary played yet: no due, the loop never turned for it while the queue is full.
        assert_eq!(
            settings.page_due(),
            None,
            "its delay counts from a boundary"
        );
        // A boundary played, as the session does at each of its own.
        held.play_alone(limits, budget, 0);
        settings.boundary_played();
        let Some(due) = settings.page_due() else {
            panic!("the page refused busy is asked again later");
        };
        assert_eq!(settings.stop_budget(), None, "no value yet");
        let mut tick = 1_u64;
        let shown = crate::test_kit::until(|| {
            held.play_alone(limits, budget, tick);
            settings.boundary_played();
            tick += 1;
            settings.serve(&mut link);
            settings.stop_budget() == Some(7_321)
        });
        assert!(
            shown,
            "the value of the host shown once the page is asked again"
        );
        assert!(
            std::time::Instant::now() >= due,
            "never asked before its delay"
        );
        assert_eq!(settings.page_due(), None, "nothing waits any more");
        drop(held);
        link.stop();
    }

    /// The values of the host reach the window even when its first page was asked before the
    /// window held the main track: the page refused for want of a track is asked again at the next
    /// look, and the window shows what the host holds once the track is played. Fault caught: a
    /// page refused then forgotten, the window of settings left on the defaults for good.
    #[test]
    fn a_page_asked_before_the_track_is_held_is_asked_again() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let given = host_words(&[(
            StopSettings::USER_FILES_BUDGET_MS_NAME,
            String::from("7321"),
        )]);
        let (mut link, served, opener, wake) = host_of_the_editor(&folder, &given);
        let mut settings = EngineSettings::of_host(served.follows);
        // Its schema read and its first page asked while no track plays it: refused.
        assert!(settings.serve_until(&mut link, |settings| settings.len() > 0));
        assert_eq!(settings.stop_budget(), None, "no value without the track");
        let (mut held, limits, budget) = track_taken(opener, &wake);
        let mut tick = 0_u64;
        let shown = crate::test_kit::until(|| {
            settings.serve(&mut link);
            held.play_alone(limits, budget, tick);
            tick += 1;
            settings.stop_budget() == Some(7_321)
        });
        assert!(shown, "the value of the host shown once the track is held");
        drop(held);
        link.stop();
    }

    /// A whole number is checked against its bounds whole: one past a bound a decimal does not hold
    /// exactly (2^53 + 1) is refused, the bound itself taken. Fault caught: the words and the bounds
    /// compared as decimals, the number past the bound rounded onto it and sent.
    #[test]
    fn a_whole_number_past_its_bound_is_refused_exactly() {
        let mut settings = EngineSettings::without_host(String::new());
        let schema = schema_of(
            r#"{"$defs": {"test.count": {"type": "integer", "minimum": 0, "maximum": 9007199254740992}}}"#,
        );
        let Ok(schema) = schema else {
            panic!("a schema");
        };
        settings.install(schema);
        let Some(key) = settings.key("test.count") else {
            panic!("a line");
        };
        assert_eq!(
            settings.value_of_words(key, "9007199254740992"),
            Ok(SettingValue::Unsigned(9_007_199_254_740_992))
        );
        assert_eq!(
            settings.value_of_words(key, "9007199254740993"),
            Err(Refusal::Unfit)
        );
    }

    /// A whole number of 64 bits without bounds is read from both forms the host writes, a number
    /// and a text, and written whole. The fault: a small one, written as a number, was not shown,
    /// and words that are no number were sent.
    #[test]
    fn a_whole_number_of_64_bits_is_read_from_both_forms_and_loses_no_digit() {
        let mut settings = EngineSettings::without_host(String::new());
        let Ok(schema) = schema_of(
            r#"{"$defs": {"test.seed": {"type": "string", "x-t3dd-int": "u64"},
                          "test.shift": {"type": "string", "x-t3dd-int": "i64"}}}"#,
        ) else {
            panic!("a schema");
        };
        settings.install(schema);
        let cases: [(&str, &[&str], &[&str]); 2] = [
            (
                "test.seed",
                &["0", "7", "9007199254740993", "18446744073709551615"],
                &["-1", "18446744073709551616", "", "seven", "1.5"],
            ),
            (
                "test.shift",
                &["-7", "-9007199254740993", "-9223372036854775808"],
                &["9223372036854775808", "seven"],
            ),
        ];
        for (name, taken, refused) in cases {
            let Some(key) = settings.key(name) else {
                panic!("a line");
            };
            let Some(line) = settings.line(key) else {
                panic!("a line");
            };
            for digits in taken {
                let value = SettingValue::Text(Box::from(*digits));
                let quoted = format!("\"{digits}\"");
                assert_eq!(value_of(line, digits).as_ref(), Some(&value), "{name}");
                assert_eq!(value_of(line, &quoted).as_ref(), Some(&value), "{name}");
                assert_eq!(settings.value_of_words(key, digits).as_ref(), Ok(&value));
                let mut words = String::new();
                write_words(&mut words, line, &value);
                assert_eq!(words, quoted);
            }
            for words in refused {
                assert_eq!(settings.value_of_words(key, words), Err(Refusal::Unfit));
            }
        }
        // As an event of the host carries them.
        let (seed, shift) = (
            LineKind::WideWhole { signed: false },
            LineKind::WideWhole { signed: true },
        );
        let text = |digits: &str| Some(SettingValue::Text(Box::from(digits)));
        assert_eq!(
            fitted(seed, &SettingValue::Unsigned(u64::MAX)),
            text("18446744073709551615")
        );
        assert_eq!(fitted(shift, &SettingValue::Signed(-7)), text("-7"));
    }

    /// A whole number whose bounds the schema gives as decimals is checked against the whole
    /// numbers within them. Fault caught: a whole number left unbounded for want of a whole bound.
    #[test]
    fn a_whole_number_under_a_decimal_bound_is_bounded_by_it() {
        let mut settings = EngineSettings::without_host(String::new());
        let Ok(schema) = schema_of(
            r#"{"$defs": {"test.count": {"type": "integer", "minimum": 0.5, "maximum": 10.5}}}"#,
        ) else {
            panic!("a schema");
        };
        settings.install(schema);
        let Some(key) = settings.key("test.count") else {
            panic!("a line");
        };
        assert_eq!(
            settings.value_of_words(key, "10"),
            Ok(SettingValue::Unsigned(10))
        );
        assert_eq!(settings.value_of_words(key, "11"), Err(Refusal::Unfit));
        assert_eq!(settings.value_of_words(key, "0"), Err(Refusal::Unfit));
    }

    /// A template per key takes a name whose key is one word, and only it. Fault caught: a name of
    /// another setting under the same head and tail (an empty key, a key of two words) read as a
    /// choice of the template.
    #[test]
    fn a_template_per_key_takes_one_word_of_key() {
        static TABLE: DeclaredFields = &[DeclaredField {
            name: "a.*.b",
            variants: &[],
            title: None,
            display: None,
            color: None,
        }];
        let table = TABLE;
        assert!(static_choices(table, "a.key.b").is_some());
        assert!(static_choices(table, "a..b").is_none());
        assert!(static_choices(table, "a.b").is_none());
        assert!(static_choices(table, "a.two.words.b").is_none());
    }

    /// A write the host answers with the value and the mark its line already shows moves nothing:
    /// the window is not redrawn for it (D16). Fault caught: every answer of a write counted as a
    /// change.
    #[test]
    fn a_write_that_moves_nothing_leaves_the_window_still() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let name = EngineHistorySettings::MAX_STEPS_NAME;
        assert_eq!(settings.set(name, "321"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let version = settings.version();
        assert_eq!(settings.set(name, "321"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        assert_eq!(
            settings.version(),
            version,
            "the same value moved the window"
        );
    }

    /// A value given while another of its line is in flight waits in the place of its line with no
    /// allocation, the last one replacing the one before; its call is written when it is sent, at
    /// the answer of the one in flight. Fault caught: the arguments of a call written at each
    /// gesture of a drag, a text allocated per value given.
    #[test]
    fn a_value_given_while_another_is_in_flight_waits_without_allocating() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        let name = EngineHistorySettings::MAX_STEPS_NAME;
        let Some(key) = settings.key(name) else {
            panic!("{name} has a line");
        };
        assert_eq!(settings.set(name, "321"), Ok(()));
        settings.send_calls(&mut link);
        let counted = allocation_counter::measure(|| {
            assert_eq!(settings.set(name, "400"), Ok(()));
            assert_eq!(settings.set(name, "500"), Ok(()));
        });
        assert_eq!(counted.count_total, 0, "a value waiting allocated");
        assert!(settings.serve_until(&mut link, |settings| {
            !settings.waits() && settings.value(key) == Some(&SettingValue::Unsigned(500))
        }));
    }

    /// A write never waits for its answer: the host busy for [`SLOW_HOST_MS`] (the lot of
    /// another writer), the window sends its value and goes on at once, the answer read at a later
    /// wake. Fault caught: a call that blocks the main thread until its answer.
    #[test]
    fn the_window_never_waits_for_an_answer() {
        let mut turn = host_turn();
        let (mut window, mut window_link) = turn.settings();
        let (mut agent, mut agent_link) = turn.settings();
        assert!(window.serve_until(&mut window_link, |settings| !settings.waits()));
        assert!(agent.serve_until(&mut agent_link, |settings| !settings.waits()));
        // Another writer: once its answer is out, the host follows the set it wrote, slowly.
        FOLLOW_DELAY_MS.store(SLOW_HOST_MS, Ordering::Relaxed);
        assert_eq!(agent.set(EditorSettings::LOG_LINES_NAME, "13"), Ok(()));
        let answered = agent.serve_until(&mut agent_link, |settings| !settings.waits());
        let name = EngineHistorySettings::MAX_STEPS_NAME;
        assert_eq!(window.set(name, "321"), Ok(()));
        let started = std::time::Instant::now();
        window.serve(&mut window_link);
        let took = started.elapsed();
        let waits = window.waits();
        FOLLOW_DELAY_MS.store(0, Ordering::Relaxed);
        assert!(answered, "the other writer is answered");
        assert!(waits, "the answer comes later");
        assert!(
            took < Duration::from_millis(SLOW_HOST_MS / 2),
            "the window went on at once: {took:?}"
        );
        assert!(holds(
            &mut window,
            &mut window_link,
            name,
            &SettingValue::Unsigned(321)
        ));
    }

    /// Fixed (time): how long the host of the test above takes to follow a set, in milliseconds:
    /// far past the time a call takes to be sent.
    const SLOW_HOST_MS: u64 = 200;

    /// A refusal says whether the setting is unknown, set elsewhere or given a value that does not
    /// fit its kind or its bounds, before anything is sent.
    #[test]
    fn a_refusal_says_whether_the_setting_is_unknown_set_elsewhere_or_given_a_value_that_does_not_fit()
     {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
        assert_eq!(
            settings.set("no.such.setting", "true"),
            Err(Refusal::Unknown)
        );
        assert_eq!(settings.reset("no.such.setting"), Err(Refusal::Unknown));
        let Some(fixed) = (0..settings.len())
            .filter_map(|rank| u32::try_from(rank).ok())
            .map(SettingKey)
            .find(|key| !settings.settable(*key))
        else {
            panic!("a setting the window does not write");
        };
        let fixed = settings.line_name(fixed.0).to_owned();
        assert_eq!(settings.reset(&fixed), Err(Refusal::Fixed));
        assert_eq!(settings.set(&fixed, "words"), Err(Refusal::Fixed));
        let name = EngineHistorySettings::MAX_STEPS_NAME;
        assert_eq!(settings.set(name, "many"), Err(Refusal::Unfit));
        assert_eq!(
            settings.set(name, &u64::MAX.to_string()),
            Err(Refusal::Unfit),
            "past its bounds"
        );
        assert!(!settings.waits(), "nothing sent");
        let mut alone = EngineSettings::without_host(String::from("no host"));
        assert_eq!(alone.set(name, "7"), Err(Refusal::NoHost));
    }

    /// The settings of the editor hold their defaults, follow a write, and refuse a value past
    /// their bounds.
    #[test]
    fn the_settings_of_the_editor_hold_their_defaults_and_follow_a_write() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert_eq!(*settings.editor(), EditorSettings::default());
        assert_eq!(settings.set(EditorSettings::KEY_TURN_NAME, "0.25"), Ok(()));
        assert_eq!(settings.set(EditorSettings::LOG_LINES_NAME, "16"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| {
            let editor = settings.editor();
            (editor.key_turn, editor.log_lines) == (0.25, 16)
        }));
        assert_eq!(
            settings.set(
                EditorSettings::MOST_BOXES_NAME,
                &(EditorSettings::MOST_BOXES_RANGE.end() + 1).to_string()
            ),
            Err(Refusal::Unfit),
            "no more boxes than a machine holds"
        );
    }

    /// A setting the build fixes shows the value compiled, not its declared default, never
    /// « modified », and its line is written at no level. The texts are off by default, and the
    /// editor is built with them.
    #[test]
    fn a_setting_the_build_fixes_shows_the_value_compiled_as_its_default() {
        use t3dd_engine::settings::build::ReflectSettings;
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert!(
            settings.serve_until(&mut link, |settings| {
                settings
                    .key(ReflectSettings::DESCRIPTIONS_NAME)
                    .is_some_and(|key| settings.value(key).is_some())
            }),
            "the host gives the value"
        );
        let Some(key) = settings.key(ReflectSettings::DESCRIPTIONS_NAME) else {
            panic!("the window has a line of the setting");
        };
        assert_eq!(settings.value(key), Some(&SettingValue::Bool(true)));
        assert!(!settings.changed(key), "a value compiled is no change");
        assert_eq!(
            settings.greyed(key),
            Some(crate::labels::Label::SetFixedByBuild)
        );
    }

    /// The settings of the text follow a write of their own alone, and their version counts each
    /// change.
    #[test]
    fn the_settings_of_the_text_hold_their_defaults_and_follow_a_write_of_their_own() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert_eq!(*settings.text(), TextValues::default());
        let version = settings.text_version();
        assert_eq!(settings.set(EditorSettings::LOG_LINES_NAME, "16"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| settings.editor().log_lines == 16));
        assert_eq!(settings.text_version(), version, "another setting written");
        assert_eq!(settings.set(TextValues::SIZE_BODY_NAME, "20"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| settings.text().size_body == 20.0));
        assert_eq!(settings.text_version(), version + 1);
        assert_eq!(settings.set(TextValues::MONO_FAMILY_NAME, "Menlo"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| settings.text().mono_family == "Menlo"));
        assert_eq!(settings.reset(TextValues::SIZE_BODY_NAME), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| {
            settings.text().size_body == TextValues::default().size_body
        }));
    }

    /// The bounds of the caches of the text are bounds of the memory of the machine, not a taste
    /// of the person: one value for the whole host (the workstation), in a section of their own,
    /// « Mémoire du texte » (`text_memory`), not among the colours of the appearance (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md).
    #[test]
    fn the_bounds_of_the_caches_of_the_text_are_the_workstation_s_in_a_section_of_their_own() {
        use t3dd_settings::Scope;
        let mut caches = 0;
        for setting in TextValues::DECL.settings {
            let cache = setting.name.starts_with("controls.text.cache_");
            caches += usize::from(cache);
            assert_eq!(setting.scope == Scope::Global, cache, "{}", setting.name);
            let category = own_category(setting.name);
            assert_eq!(category == Some("text_memory"), cache, "{}", setting.name);
        }
        assert_eq!(caches, 9, "the nine bounds of the caches");
    }

    /// A value of the text changed in the host changes the text made from it with no restart.
    #[test]
    fn changing_the_size_of_the_body_changes_the_line_with_no_restart() {
        use crate::densities::Densities;
        use t3dd_controls::text::{Style, Text};
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        let mut text = Text::load(None, settings.text());
        text.prepare(2.0);
        let mut densities = Densities::new();
        densities.ready(&text, 1.0);
        let words = "Background of the sky";
        let before = (
            text.line_height(Style::Body),
            text.width(Style::Body, words),
        );
        assert!(!text.apply(settings.text()), "nothing changed yet");
        let size = TextValues::default().size_body * 1.5;
        assert_eq!(
            settings.set(TextValues::SIZE_BODY_NAME, &size.to_string()),
            Ok(())
        );
        assert!(settings.serve_until(&mut link, |settings| settings.text().size_body == size));
        densities.apply(settings.text());
        assert!(text.apply(settings.text()), "the text takes the new size");
        let after = (
            text.line_height(Style::Body),
            text.width(Style::Body, words),
        );
        assert!(after.0 > before.0, "taller: {before:?} then {after:?}");
        assert!(after.1 > before.1, "wider: {before:?} then {after:?}");
        assert!(!text.apply(settings.text()), "taken once");
    }

    /// The look of the controls follows a write of its settings, and its version alone moves.
    #[test]
    fn the_look_of_the_controls_follows_a_write_of_its_settings() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert_eq!(*settings.followed().look.now(), LookValues::default());
        let version = settings.followed().look.version();
        assert_eq!(settings.set(EditorSettings::LOG_LINES_NAME, "16"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| settings.editor().log_lines == 16));
        assert_eq!(settings.followed().look.version(), version, "another set");
        assert_eq!(settings.set(LookValues::ACCENT_NAME, "16711680"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| {
            settings.followed().look.now().accent == 16_711_680
        }));
        assert_eq!(settings.followed().look.version(), version + 1);
    }

    /// The appearance of the window chooses the variants of the look: the light theme (or the
    /// system's appearance under `system`), the compact density; the motions are cut as the
    /// system says, unless set by hand, which wins.
    #[test]
    fn the_theme_the_density_and_the_motions_follow_the_appearance_of_the_window() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        let chart = LookValues::default();
        let followed = settings.followed();
        assert_eq!(followed.look_values(true), chart, "dark by default");
        assert!(followed.reduce_motion(true) && !followed.reduce_motion(false));
        let version = followed.look_version();
        assert_eq!(settings.set(LookSettings::THEME_NAME, "2"), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| {
            settings.followed().look_version() > version
        }));
        let followed = settings.followed();
        assert_eq!(followed.look_values(true), chart, "a dark system");
        let light = t3dd_controls::variants::LightValues::default();
        assert_eq!(
            followed.look_values(false).panel,
            light.panel,
            "a light system"
        );
        assert_eq!(settings.set(LookSettings::DENSITY_NAME, "1"), Ok(()));
        let compact = t3dd_controls::variants::CompactValues::default();
        assert!(settings.serve_until(&mut link, |settings| {
            settings.followed().look_values(true).control == compact.control
        }));
        assert_eq!(settings.set(LookSettings::REDUCE_MOTION_NAME, "2"), Ok(()));
        assert!(
            settings.serve_until(&mut link, |settings| !settings
                .followed()
                .reduce_motion(true)),
            "off by hand wins"
        );
    }

    /// Option is a choice of the key of the boost (§9); the margin before the deadline of an image,
    /// the wait of the end of the device, the looks while the full screen settles and the calls of
    /// the pointer are settings, written like any other (finding 37).
    #[test]
    fn the_boost_takes_option_and_the_values_of_the_presentation_are_settings() {
        let mut turn = host_turn();
        let (mut settings, mut link) = turn.settings();
        assert_eq!(
            settings.set(NavigationSettings::BOOST_KEY_NAME, "1"),
            Ok(())
        );
        for (name, words) in [
            (PresentSettings::DISPLAY_MARGIN_MS_NAME, "6"),
            (PresentSettings::CLOSE_WAIT_MS_NAME, "3000"),
            (FullScreenSettings::SETTLE_LOOKS_NAME, "20"),
            (FullScreenSettings::SETTLE_EVERY_MS_NAME, "50"),
            (FullScreenSettings::POINTER_RECALLS_NAME, "3"),
            (HeaderSettings::ZONES_MAX_NAME, "64"),
            (ButtonsSettings::TOLERANCE_PT_NAME, "1.5"),
        ] {
            assert_eq!(settings.set(name, words), Ok(()), "{name}");
        }
        // The margin waits for the next launch of the host (`reload(host)`): the window shows the
        // value written, the editor runs the one it started with.
        let margin = settings.key(PresentSettings::DISPLAY_MARGIN_MS_NAME);
        assert!(settings.serve_until(&mut link, |settings| {
            let followed = settings.followed();
            followed.navigation.now().boost_key == BoostKey::Alt
                && followed.full_screen.now().pointer_recalls == 3
                && followed.header.now().zones_max == 64
                && followed.header_buttons.now().tolerance_pt == 1.5
                && margin.and_then(|key| settings.value(key)) == Some(&SettingValue::Unsigned(6))
        }));
        let full_screen = settings.followed().full_screen.now();
        assert!(
            settings.system_ui_on,
            "the module of the header is on, as its manifest says"
        );
        assert_eq!(
            (full_screen.settle_looks, full_screen.settle_every_ms),
            (20, 50)
        );
    }

    /// The host says whether the module of the header is on, and what a person kept under the
    /// names the editor gave its settings before (`editor.system_buttons.*`) is read under theirs
    /// now, never lost. Fault caught: a former name dropped, the switch not read.
    #[test]
    fn the_switch_of_the_header_and_its_former_names_are_read_by_the_host() {
        let Ok(crate::args::Parsed::Run(options)) =
            crate::args::parse(std::iter::empty::<std::ffi::OsString>())
        else {
            panic!("no argument is read");
        };
        let mut turn = host_turn();
        let mut more = turn.alone().facts();
        more.extend(
            [
                "--set=editor.system_buttons.settle_looks=20",
                "--set=editor.system_buttons.settle_every_ms=50",
                "--set=editor.system_buttons.pointer_recalls=3",
                "--set=module.system_ui.initial_state=off",
            ]
            .map(str::to_owned),
        );
        let (settings, _link) = crate::app::open_settings(&options, &more);
        let full_screen = settings.followed().full_screen.now();
        assert!(!settings.system_ui_on, "switched off");
        assert_eq!(
            (
                full_screen.settle_looks,
                full_screen.settle_every_ms,
                full_screen.pointer_recalls
            ),
            (20, 50, 3)
        );
    }

    /// The keys of `journal.level.*` are the channels of the foundation, then those of the modules
    /// the editor declares to its host.
    #[test]
    fn the_levels_of_the_journal_are_the_channels_of_the_foundation_and_of_the_modules() {
        let mut turn = host_turn();
        let (settings, _link) = turn.settings();
        let mut expected: Vec<String> = t3dd_engine::settings::foundation::FOUNDATION_CHANNELS
            .iter()
            .map(|(channel, _)| format!("journal.level.{channel}"))
            .collect();
        for module in crate::engine_host::MODULES {
            let Ok(declared) = module.module.declare() else {
                panic!("the module {} declares itself", module.name.0);
            };
            expected.extend(
                declared
                    .channels()
                    .iter()
                    .map(|channel| format!("journal.level.{}", channel.name)),
            );
        }
        let mut found: Vec<&str> = settings
            .names()
            .filter(|name| name.starts_with("journal.level."))
            .collect();
        found.sort_unstable();
        expected.sort();
        assert_eq!(found, expected);
    }

    /// The name, the requirements, the hosts, the state at the launch and whether its switch is kept
    /// to an administrator (`switch-scope = "admin"`) the editor gives each
    /// module it declares are those its manifest gives. The manifests are read as text: the editor
    /// links no reader of the catalog.
    #[test]
    fn the_name_of_each_module_is_the_one_its_manifest_gives() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let folders = [
            "t3dd_gpu_module",
            "t3dd_input",
            "t3dd_platform",
            "t3dd_render_graph",
            "t3dd_present",
            "t3dd_debug_panel",
            "t3dd_shader",
            "t3dd_screen_pass",
            "t3dd_renderer",
            "t3dd_link",
            "t3dd_system_ui",
        ];
        assert_eq!(folders.len(), crate::engine_host::MODULES.len());
        for (folder, module) in folders.iter().zip(crate::engine_host::MODULES) {
            let path = crates.join(folder).join("Cargo.toml");
            let text = crate::test_kit::text_of(&path);
            let section: Vec<&str> = text
                .lines()
                .skip_while(|line| line.trim() != "[package.metadata.t3dd.module]")
                .skip(1)
                .take_while(|line| !line.trim_start().starts_with('['))
                .collect();
            let value = |key: &str| {
                section
                    .iter()
                    .find_map(|line| line.trim().strip_prefix(key))
                    .map(str::trim)
            };
            let quoted = |names: &[&str]| {
                let quoted: Vec<String> = names.iter().map(|name| format!("\"{name}\"")).collect();
                format!("[{}]", quoted.join(", "))
            };
            assert_eq!(
                value("name = "),
                Some(&*format!("\"{}\"", module.name.0)),
                "{folder}"
            );
            assert_eq!(
                value("requires = "),
                Some(&*quoted(module.requires)),
                "{folder}"
            );
            let on = |shipped: bool| if shipped { "on" } else { "off" };
            let state = format!(
                "{{ development = \"{}\", shipped = \"{}\" }}",
                on(module.initial_state.development),
                on(module.initial_state.shipped)
            );
            assert_eq!(value("initial-state = "), Some(&*state), "{folder}");
            assert_eq!(
                value("switch-scope = ") == Some("\"admin\""),
                module.switch_needs_admin,
                "{folder}: the switch kept to an administrator"
            );
            let hosts = value("hosts = ").unwrap_or_default();
            for kind in [
                t3dd_base::HostKind::Game,
                t3dd_base::HostKind::Editor,
                t3dd_base::HostKind::Tool,
                t3dd_base::HostKind::Server,
            ] {
                assert_eq!(
                    module.hosts.contains(kind),
                    hosts.contains(&format!("\"{}\"", kind.as_str())),
                    "{folder}: {kind:?}"
                );
            }
        }
    }

    /// A state of `name` of the value `words`, its module on, brought within the limit 1 to 16.
    fn clamped_state(name: &str, words: &str) -> SettingState {
        SettingState {
            limit: vec![String::from("1"), String::from("16")],
            clamped: true,
            module_on: true,
            ..state_of(name, words)
        }
    }

    /// The note of a value a limit brought within it names the last value the window asked, and
    /// forgets it once another writer gives the value. Fault caught: « Asked 64 » after 128 was
    /// asked; « Asked 8, taken 16 » after another writer set 64.
    #[test]
    fn a_limit_note_names_the_last_value_asked_and_none_after_another_writer() {
        let (_turn, mut settings, _link, key) = versioned_line();
        let asked = |settings: &EngineSettings| match settings.state_note(key) {
            Some(StateNote::Clamped { asked, .. }) => asked.as_deref().map(str::to_owned),
            other => panic!("a value brought within its limit: {other:?}"),
        };
        settings.send(key, Step::Write(Level::Trial, SettingValue::Unsigned(64)));
        settings.take_answered(
            key,
            &clamped_state(EngineHistorySettings::MAX_STEPS_NAME, "16"),
            (Some(11), WINDOW_CALL),
            true,
        );
        assert_eq!(asked(&settings).as_deref(), Some("64"));
        // Asked again, brought within the same limit: the note names the new value at once.
        settings.send(key, Step::Write(Level::Trial, SettingValue::Unsigned(128)));
        assert_eq!(asked(&settings).as_deref(), Some("128"));
        // An event of the window's own call: what it asked is still what the limit brought.
        let own = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (12, WINDOW_CALL),
            16,
        );
        settings.changed_by(&own, true);
        assert_eq!(asked(&settings).as_deref(), Some("128"));
        // Another writer gives the value: what the window asked is no longer said.
        let teammate = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (13, OTHER_CALL),
            16,
        );
        settings.changed_by(&teammate, false);
        assert_eq!(asked(&settings), None);
    }

    /// The last call the window asked and has not sent yet: its command, its arguments.
    fn last_call(settings: &EngineSettings) -> Option<(&'static str, serde_json::Value)> {
        let (name, carried, ..) = settings.outbox.back()?;
        match carried {
            Carried::Json(args) => Some((*name, serde_json::from_str(args).unwrap_or_default())),
            Carried::Step(..) => None,
        }
    }

    /// An answer of a switch, as the host gives it, that holds `result`.
    fn switch_answer(
        link: &mut EngineHostLink,
        status: Status,
        result: impl t3dd_reflect::Reflect,
    ) -> Box<Envelope> {
        let mut envelope = answered(link, "setting.list", r#"{"limit":1}"#);
        envelope.status = status;
        envelope.result = Some(Box::new(result));
        envelope
    }

    /// The switches followed, by their number, and the module each turns on.
    fn switches(settings: &EngineSettings) -> Vec<(u64, String)> {
        let named = |known: &Switching| (known.number, known.names.join(" "));
        settings.switching.iter().map(named).collect()
    }

    /// An outcome `status` that names `modules`.
    fn outcome_of(status: &str, modules: &[&str]) -> t3dd_module::commands::SwitchOutcomeEntry {
        t3dd_module::commands::SwitchOutcomeEntry {
            status: status.to_owned(),
            modules: modules.iter().map(ToString::to_string).collect(),
            message: String::from("no device"),
            ..Default::default()
        }
    }

    /// The switch `number` taken by the host, its outcome read once due.
    fn taken(settings: &mut EngineSettings, link: &mut EngineHostLink, number: u64) {
        let pending = t3dd_module::commands::Switched {
            invocation: 77,
            ..Default::default()
        };
        settings.switched(number, &switch_answer(link, Status::Pending, pending));
        read_when_due(settings);
    }

    /// The outcome of the switches asked once the loop wakes for it.
    fn read_when_due(settings: &mut EngineSettings) {
        let due = settings.wake_due();
        assert!(crate::test_kit::until(|| {
            due.is_some_and(|due| due <= std::time::Instant::now())
        }));
        settings.ask_outcomes();
        let asks = serde_json::json!({ "invocation": "77" });
        assert_eq!(
            last_call(settings),
            Some(("module.get_switch_outcome", asks))
        );
    }

    /// The reload of the module of the line `key` asked, what it turns off foreseen, then taken by
    /// the host.
    fn reloading(settings: &mut EngineSettings, link: &mut EngineHostLink, module: &str) -> u64 {
        let name = EngineHistorySettings::MAX_STEPS_NAME;
        for _ in 0..2 {
            assert_eq!(settings.switch_module(name, StateAct::ReloadModule), Ok(()));
        }
        assert_eq!(settings.outbox.len(), 1, "asked twice, played once");
        let args = serde_json::json!({ "name": module, "cascade": true });
        let disable = Some(("module.disable", args));
        assert_eq!(last_call(settings), disable);
        assert!(settings.outbox.back().is_some_and(|(.., dry)| *dry));
        let number = settings.switches;
        let plan = Plan {
            changes: vec!["top".to_owned(), "middle".to_owned(), module.to_owned()],
            ..Plan::default()
        };
        settings.switched(number, &switch_answer(link, Status::Done, plan));
        assert_eq!(last_call(settings), disable);
        assert!(settings.outbox.back().is_some_and(|(.., dry)| !*dry));
        taken(settings, link, number);
        number
    }

    /// « Reload the module » of a module others require: it is turned off with them
    /// (`cascade`), its outcome read once the host takes it, then each is turned on again in the
    /// reverse order, whatever the others do; one that stays off, or waits for something missing,
    /// is said on the line and in the log, by its name. The faults: refused (`module.required`);
    /// past the first answer, modules left off without a word; one that waits for ever held those
    /// behind it, off, and was read for ever.
    #[test]
    fn a_module_others_require_is_reloaded_with_them() {
        let (_turn, mut settings, mut link, key) = versioned_line();
        let module = settings
            .line(key)
            .map(|line| line.declared.module.to_string())
            .unwrap_or_default();
        let number = reloading(&mut settings, &mut link, &module);
        let wait = outcome_of("waiting", &[]);
        settings.switched(number, &switch_answer(&mut link, Status::Done, wait));
        read_when_due(&mut settings);
        let done = outcome_of("done", &["top", "middle", &module]);
        settings.switched(number, &switch_answer(&mut link, Status::Done, done));
        let on = switches(&settings);
        let names: Vec<_> = on.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(names, [&*module, "middle", "top"], "all asked at once");
        let (base, middle, top) = (on[0].0, on[1].0, on[2].0);
        // The middle one waits: whether it misses something is asked, then said.
        taken(&mut settings, &mut link, middle);
        let wait = outcome_of("waiting", &[]);
        settings.switched(middle, &switch_answer(&mut link, Status::Done, wait));
        let args = serde_json::json!({ "name": "middle" });
        assert_eq!(last_call(&settings), Some(("module.enable", args)));
        assert!(settings.outbox.back().is_some_and(|(.., dry)| *dry));
        let blocked = answered(&mut link, "setting.get", r#"{"names":["no.such.setting"]}"#);
        settings.switched(middle, &blocked);
        let failed = outcome_of("failed", &[]);
        settings.switched(top, &switch_answer(&mut link, Status::Done, failed));
        let same = outcome_of("unchanged", &[]);
        settings.switched(base, &switch_answer(&mut link, Status::Done, same));
        assert!(settings.switching.is_empty(), "every module is followed");
        assert_eq!(settings.wake_due(), None, "at rest, nothing is read");
        let refused: Vec<_> = settings.take_refused().map(|(_, why)| why).collect();
        assert_eq!(refused.len(), 2, "each said once: {refused:?}");
        assert!(refused[0].starts_with("middle: "), "{refused:?}");
        assert_eq!(&*refused[1], "top: no device");
        assert!(matches!(settings.note(key), Some(LineNote::Refused(_))));
    }

    /// A reload undone by someone who turns the module on while it stops: the modules turned off
    /// with it are turned on again all the same. The fault: its outcome names none of them, they
    /// stayed off without a word.
    #[test]
    fn a_reload_undone_meanwhile_leaves_no_module_off() {
        let (_turn, mut settings, mut link, key) = versioned_line();
        let module = settings
            .line(key)
            .map(|line| line.declared.module.to_string())
            .unwrap_or_default();
        let number = reloading(&mut settings, &mut link, &module);
        let undone = outcome_of("failed", &[]);
        settings.switched(number, &switch_answer(&mut link, Status::Done, undone));
        let names: Vec<_> = switches(&settings).into_iter().map(|(_, on)| on).collect();
        assert_eq!(names, [&*module, "middle", "top"]);
        assert_eq!(settings.take_refused().count(), 1, "said");
    }

    /// The answers of a switch read as the window reads them: one that names the command that reads
    /// its outcome is read at once, no other comes; one the host refuses ends the switch and is
    /// said. The fault: the first answer, which says only that the host has not decided yet, was
    /// waited past for ever, the module never turned on again.
    #[test]
    fn the_first_answer_of_a_switch_is_never_waited_past() {
        let (_turn, mut settings, mut link, key) = versioned_line();
        let mut answer = switch_answer(&mut link, Status::Pending, GetResult::default());
        assert!(answers_later(&answer), "the end of a job");
        answer.after_pending = Some("module.get_switch_outcome");
        assert!(!answers_later(&answer), "a switch");
        // The host of the tests has no module to switch.
        let name = EngineHistorySettings::MAX_STEPS_NAME;
        assert_eq!(settings.switch_module(name, StateAct::TurnOn), Ok(()));
        assert!(settings.serve_until(&mut link, |settings| settings.switching.is_empty()));
        assert!(matches!(settings.note(key), Some(LineNote::Refused(_))));
        assert_eq!(settings.take_refused().count(), 1);
    }

    /// The note of a value that waits for its module offers « Reload the module » only once the
    /// description of the module says it may be reloaded, decided as the note is made; a module
    /// refused its description offers none. Fault caught: a button that cannot be played.
    #[test]
    fn a_module_is_offered_its_reload_only_when_it_may_be_reloaded() {
        let (_turn, mut settings, mut link, key) = versioned_line();
        let module = waiting_for_its_module(&mut settings, key);
        let action = |settings: &EngineSettings| {
            settings
                .state_note(key)
                .map(|note| note.said(crate::labels::Language::English).1)
        };
        // Not described yet: asked, no button.
        settings.describe_for(key);
        assert_eq!(action(&settings), Some(""));
        assert!(
            settings
                .outbox
                .iter()
                .any(|(name, ..)| *name == "module.describe")
        );
        // Described reloadable: the note says it at once.
        if let Some(known) = settings
            .reloadable
            .iter_mut()
            .find(|(known, _)| *known == module)
        {
            known.1 = Some(true);
        }
        settings.describe_for(key);
        assert_eq!(action(&settings), Some("Reload the module"));
        // A description refused: no button.
        let refused = answered(&mut link, "setting.get", r#"{"names":["no.such.setting"]}"#);
        settings.answer(Asked::Describe(key), &refused);
        assert_eq!(action(&settings), Some(""));
    }

    /// The line `key` made to wait for a reload of its module (its declaration says so), its value
    /// 4 running and 8 waiting, its module on: the name of that module.
    fn waiting_for_its_module(settings: &mut EngineSettings, key: SettingKey) -> Box<str> {
        let Some(line) = settings.lines.get_mut(key.index()) else {
            panic!("{} has a line", EngineHistorySettings::MAX_STEPS_NAME);
        };
        line.declared.effect = Effect::Reload(crate::settings_origin::Reload::Module);
        let waits = SettingState {
            running: Some(String::from("4")),
            module_on: true,
            ..state_of(EngineHistorySettings::MAX_STEPS_NAME, "8")
        };
        assert!(line.live.take_state(&waits, &line.declared));
        line.declared.module.clone()
    }

    /// The button « Reload the module » of a value that waits, once its module is described
    /// reloadable, stays while the note is made again: its module turned off then on, a switch
    /// refused. Fault caught: a note made again with no button, the button lost for good.
    #[test]
    fn the_reload_of_a_module_stays_offered_while_its_note_is_made_again() {
        let (_turn, mut settings, mut link, key) = versioned_line();
        let module = waiting_for_its_module(&mut settings, key);
        settings.reloadable.push((module, Some(true)));
        settings.describe_for(key);
        let action = |settings: &EngineSettings| {
            settings
                .state_note(key)
                .map(|note| note.said(crate::labels::Language::English).1)
        };
        assert_eq!(action(&settings), Some("Reload the module"));
        // The module stops, then starts again: the rows read again say it.
        let row = |module_on| t3dd_settings::commands::forms::SettingRow {
            name: String::from(EngineHistorySettings::MAX_STEPS_NAME),
            value: String::from("8"),
            source: String::from("session"),
            module_on,
            pending: true,
            ..Default::default()
        };
        for module_on in [false, true] {
            if let Some(line) = settings.lines.get_mut(key.index()) {
                let _ = line.live.take_row(&row(module_on), &line.declared);
            }
        }
        assert_eq!(action(&settings), Some("Reload the module"));
        // A switch refused: said on the line, the value still waits with its button.
        let refused = answered(&mut link, "setting.get", r#"{"names":["no.such.setting"]}"#);
        let name = EngineHistorySettings::MAX_STEPS_NAME;
        assert_eq!(settings.switch_module(name, StateAct::TurnOn), Ok(()));
        settings.switched(settings.switches, &refused);
        assert!(matches!(settings.note(key), Some(LineNote::Refused(_))));
        assert_eq!(action(&settings), Some("Reload the module"));
    }

    /// The provenance of a line is asked once: not again while its question is in flight, nor
    /// once it is read for this value; asked again once the value moves. Fault caught: a
    /// provenance asked again at each reading of the values while the pointer rests.
    #[test]
    fn a_provenance_is_asked_once_until_its_value_moves() {
        let (_turn, mut settings, _link, key) = versioned_line();
        let asked = |settings: &EngineSettings| {
            settings
                .outbox
                .iter()
                .filter(|(name, ..)| *name == "setting.source.list")
                .count()
        };
        assert_eq!(
            settings.ask_origin(EngineHistorySettings::MAX_STEPS_NAME),
            Ok(())
        );
        assert_eq!(
            settings.ask_origin(EngineHistorySettings::MAX_STEPS_NAME),
            Ok(())
        );
        assert_eq!(asked(&settings), 1, "one question in flight");
        // Answered, then the value moves: asked again.
        if let Some(line) = settings.lines.get_mut(key.index()) {
            line.live.origin_answered();
        }
        let moved = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (40, OTHER_CALL),
            640,
        );
        settings.changed_by(&moved, false);
        assert_eq!(
            settings.ask_origin(EngineHistorySettings::MAX_STEPS_NAME),
            Ok(())
        );
        assert_eq!(asked(&settings), 2);
    }

    /// What the window asked is forgotten once a value of another writer comes in the same pass as
    /// the window's, and once the window takes the value back. Fault caught: « Asked 64 » under a
    /// value another writer gave in the same pass, or after the value was taken back.
    #[test]
    fn what_the_window_asked_goes_with_another_writer_of_the_same_pass_and_a_return() {
        let (_turn, mut settings, _link, key) = versioned_line();
        let asked =
            |settings: &EngineSettings| settings.line(key).and_then(|line| line.live.asked.clone());
        settings.send(key, Step::Write(Level::Trial, SettingValue::Unsigned(64)));
        settings.take_answered(
            key,
            &clamped_state(EngineHistorySettings::MAX_STEPS_NAME, "16"),
            (Some(21), WINDOW_CALL),
            true,
        );
        assert_eq!(asked(&settings), Some(SettingValue::Unsigned(64)));
        let same_pass = event_of(
            &settings,
            EngineHistorySettings::MAX_STEPS_NAME,
            (21, OTHER_CALL),
            16,
        );
        settings.changed_by(&same_pass, false);
        assert_eq!(asked(&settings), None, "another writer of the same pass");
        settings.send(key, Step::Write(Level::Trial, SettingValue::Unsigned(64)));
        assert_eq!(asked(&settings), Some(SettingValue::Unsigned(64)));
        settings.send(key, Step::Clear(Level::Trial));
        assert_eq!(asked(&settings), None, "taken back");
    }

    /// The values that wait for a reload are taken from each reading of `setting.pending.list`: a
    /// line it names waits, a line that waited and that a later reading does not name waits no
    /// more. Fault caught: a value said to wait after its reload.
    #[test]
    fn a_reading_of_the_values_that_wait_marks_those_it_names_only() {
        let (_turn, mut settings, _link, key) = versioned_line();
        let row = t3dd_settings::commands::forms::PendingRow {
            name: String::from(EngineHistorySettings::MAX_STEPS_NAME),
            waits_for: String::from("host"),
            running: String::from("4"),
            waiting: String::from("8"),
            ..Default::default()
        };
        settings.take_pending(&PendingResult { rows: vec![row] });
        assert!(
            settings
                .line(key)
                .is_some_and(|line| line.live.waiting.is_some())
        );
        settings.take_pending(&PendingResult { rows: Vec::new() });
        assert!(
            settings
                .line(key)
                .is_some_and(|line| line.live.waiting.is_none())
        );
    }

    /// A line of a schema come later takes what the line before held, and says what its own
    /// declaration makes of it. Fault caught: a reload awaited still said under a declaration that
    /// takes effect at once.
    #[test]
    fn a_line_carried_to_a_new_schema_says_its_state_again() {
        let table: DeclaredFields = &[];
        let reloads = serde_json::json!({
            "type": "integer",
            "x-t3dd-takes-effect": {"reload": "host", "reason": "read at the start"},
        });
        let mut old = line_of(EngineHistorySettings::MAX_STEPS_NAME, &reloads, table);
        let waits = SettingState {
            running: Some(String::from("4")),
            module_on: true,
            ..state_of(EngineHistorySettings::MAX_STEPS_NAME, "8")
        };
        assert!(old.live.take_state(&waits, &old.declared));
        assert!(matches!(old.live.note, Some(StateNote::Waiting { .. })));
        let now = serde_json::json!({"type": "integer", "x-t3dd-takes-effect": "next_boundary"});
        let mut new = line_of(EngineHistorySettings::MAX_STEPS_NAME, &now, table);
        new.carry_from(old);
        assert_eq!(new.live.note, None);
    }

    /// What gives a value is the same only for the same whole position: a platform with an entry
    /// of its own, a selector set in another source, are other positions. Fault caught: a
    /// provenance kept for a position that moved.
    #[test]
    fn what_gives_a_value_is_told_by_its_whole_position() {
        let platform = Given::of("platform phone");
        assert!(platform.is("platform phone"));
        assert!(!platform.is("platform phone, its own entry"));
        let profile = Given::of("profile chosen by render.quality in the project");
        assert!(profile.is("profile chosen by render.quality in the project"));
        assert!(!profile.is("profile chosen by render.quality in the user"));
        assert_eq!(platform.platform(), Some("phone"));
    }
}

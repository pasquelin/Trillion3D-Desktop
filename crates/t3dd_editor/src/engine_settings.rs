//! The engine's settings, as the window of settings shows them: the registry of settings
//! (`t3dd_settings`) with every set the engine's crates declare ([`inscribed`], the one list; a
//! set left out is said with its reason in `LEFT_OUT`), inscribed as the engine inscribes them
//! at its start (the registry's own, the scheduler's, the engine's, the world's, the conductor's,
//! those of the modules of the engine, then the program's as a host passes them), frozen once at
//! the opening, with the settings of the text of the controls (`controls.text.*`, which the
//! editor's text follows, `t3dd_controls::text::Text::apply`). A line of the window reads a
//! setting here by its name, and the commands
//! `preview.setting.set` and `preview.setting.clear` write it here, in the source of the
//! session, through one batch of the registry.

use t3dd_base::{HostKind, HostProfile, ModuleName};
use t3dd_controls::settings::TextValues;
use t3dd_module::ModuleDefinition;
use t3dd_reflect::{NumericRange, Reflect, VariantDesc};
use t3dd_settings::commands::SETTING_MODULE;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, DeclaredKey, EntryValue, FieldIndex, Lookup, Position,
    ReplyOutcome, ScalarKind, SettingKey, SettingKind, SettingSetDecl, SettingSetValue,
    SettingTarget, SettingValue, Settings, SettingsBatch, SettingsBuilder, SettingsEntry,
    SettingsRegistry, Source, VersionOut, WriteRequest,
};

/// The modules the sets are inscribed for, as the engine inscribes them; the preview's own.
const ENGINE_MODULE: ModuleName = ModuleName("engine");
const ECS_MODULE: ModuleName = ModuleName("ecs");
const FRAME_MODULE: ModuleName = ModuleName("frame");
const CONTROLS_MODULE: ModuleName = ModuleName("controls");
const PREVIEW_MODULE: ModuleName = ModuleName("preview");

/// The module `gpu`, for its declarations alone: no realization, the editor opens no device
/// through it.
static GPU_MODULE: t3dd_gpu::GpuModule = t3dd_gpu::GpuModule::new(&[], None);

/// The sets of settings the crates of the engine declare that the editor does not inscribe, each
/// by its stable name, with its reason: every other set is in [`inscribed`], which the guard
/// `every_set_a_crate_of_the_engine_declares_is_inscribed_or_left_out` holds to, the one reader.
#[cfg(test)]
pub(crate) const LEFT_OUT: [(&str, &str); 7] = [
    (
        "controls.look_values",
        "the look of the controls follows its settings with the lot E2 (docs/design/editeur.md §14.1)",
    ),
    ("project.build_mark_settings", PROJECT_LEFT_OUT),
    ("project.presence_settings", PROJECT_LEFT_OUT),
    ("project.create_settings", PROJECT_LEFT_OUT),
    ("project.cargo_settings", PROJECT_LEFT_OUT),
    ("project.rustc_settings", PROJECT_LEFT_OUT),
    ("project.vcs_settings", PROJECT_LEFT_OUT),
];

/// Why the sets of the tool `t3dd_project` are left out: a tool no host links (docs/design/core.md
/// §3.2), which the editor does not link either; its sets wait for their declaration in a crate a
/// host links (docs/design/editeur.md §3.14, the demand to core.md of §13.5).
#[cfg(test)]
const PROJECT_LEFT_OUT: &str = "declared by the tool t3dd_project, which no host links: they wait \
                                for a crate a host links (docs/design/editeur.md §3.14)";

/// What the editor inscribes in its registry: the sets of keys of the settings per key, declared
/// first, and every set with the module it is inscribed for.
pub(crate) struct Inscribed {
    keys: Vec<(&'static str, Vec<DeclaredKey>)>,
    pub(crate) sets: Vec<(ModuleName, &'static SettingSetDecl)>,
    /// The sets inscribed for their declarations alone: nothing in the editor reads their values
    /// (no device of the GPU, no reading of the devices of input, no link, no server of MCP runs
    /// in it), so the window shows their lines greyed, said.
    read_alone: Vec<&'static SettingSetDecl>,
}

/// The one list of what the editor inscribes, as the engine inscribes it at its start: the
/// sets of the crate of the registry (the registry's own settings, `setting.*`, the builder of
/// the registry declares itself, never here) and the scheduler's, the engine's, the world's, the
/// conductor's, as their crates declare them; the sets of the modules of the engine (`gpu`,
/// `input`, `link`, the host of the modules), as their declarations give them; those of the
/// program (the scene's, the server of MCP's; not the project's, `LEFT_OUT`), each for the module
/// its domain names; the preview's own, and the text of the controls. Each list is read from its
/// crate, never copied. At the opening: it allocates.
pub(crate) fn inscribed() -> Result<Inscribed, String> {
    let each = |sets: &'static [&'static SettingSetDecl], module: ModuleName| {
        sets.iter().map(move |set| (module, *set))
    };
    let mut keys = vec![
        (
            t3dd_engine::settings::foundation::JOURNAL_CHANNELS,
            t3dd_engine::settings::foundation::journal_channel_keys(),
        ),
        // The families of systems of the host: none yet.
        (t3dd_frame::FAMILY_KEYS, Vec::new()),
    ];
    let mut sets: Vec<(ModuleName, &'static SettingSetDecl)> =
        each(t3dd_settings::SETTING_SETS, SETTING_MODULE)
            .chain(each(t3dd_tasks::TASK_SETS, t3dd_tasks::TASK_MODULE))
            .chain(each(
                t3dd_engine::settings::memory::MEMORY_SETS,
                ENGINE_MODULE,
            ))
            .chain(each(
                t3dd_engine::settings::foundation::FOUNDATION_SETS,
                ENGINE_MODULE,
            ))
            .chain(each(
                t3dd_engine::settings::build::BUILD_SETS,
                ENGINE_MODULE,
            ))
            .chain(each(
                t3dd_engine::settings::command::COMMAND_SETS,
                ENGINE_MODULE,
            ))
            .chain(each(t3dd_ecs::settings::EcsSettings::SETS, ECS_MODULE))
            .chain([(ECS_MODULE, t3dd_ecs::settings::EcsSpatialSettings::DECL)])
            .chain(each(t3dd_frame::SETTING_SETS, FRAME_MODULE))
            .collect();
    let modules: [&dyn ModuleDefinition; 3] =
        [&GPU_MODULE, &t3dd_input::MODULE, &t3dd_link::MODULE];
    let mut read_alone = vec![t3dd_mcp::McpSettings::DECL];
    for module in modules {
        let declared = module.declare().map_err(|error| error.to_string())?;
        keys.extend(
            declared
                .keyed_sets()
                .iter()
                .map(|set| (set.name, set.keys.clone())),
        );
        sets.extend(
            declared
                .setting_sets()
                .iter()
                .map(|set| (module_of(set), *set)),
        );
        read_alone.extend(declared.setting_sets().iter().copied());
    }
    // The host of the modules: one value per module (`modules`), none named here.
    let host = t3dd_module::ModuleStateSettings::DECL;
    keys.extend(
        host.settings
            .iter()
            .filter_map(|setting| setting.keys)
            .map(|name| (name, Vec::new())),
    );
    let program = t3dd_scene::settings::SceneDocumentSettings::SETS
        .iter()
        .copied()
        .chain([host, t3dd_mcp::McpSettings::DECL]);
    sets.extend(program.map(|set| (module_of(set), set)));
    sets.push((PREVIEW_MODULE, PreviewSettings::DECL));
    sets.push((CONTROLS_MODULE, TextValues::DECL));
    Ok(Inscribed {
        keys,
        sets,
        read_alone,
    })
}

/// The module a set is inscribed for when its crate names none: the first segment of its
/// domain, as the engine inscribes the sets a host passes.
fn module_of(set: &SettingSetDecl) -> ModuleName {
    ModuleName(set.domain.split('.').next().unwrap_or(set.domain))
}

/// Setting bound (preview.most_boxes): the most boxes a swarm takes, from `--swarm` as from the
/// command that adds boxes: a world beyond would not fit the memory of a machine.
pub(crate) const SWARM_MOST: u64 = 100_000_000;
/// Setting default (preview.most_boxes): the most boxes the command that adds boxes makes.
const MOST_BOXES_DEFAULT: u64 = 4_000_000;
/// Setting bound (preview.most_boxes): at least one box.
const MOST_BOXES_LEAST: u64 = 1;

/// Setting default (preview.growth): ten times more boxes, or fewer, at each step.
const GROWTH_DEFAULT: u64 = 10;
/// Setting bounds (preview.growth): twice at least; a thousand times at most.
const GROWTH_LEAST: u64 = 2;
const GROWTH_MOST: u64 = 1000;

/// Setting default (preview.wheel_rows): the rows of the tree one line of a wheel scrolls.
const WHEEL_ROWS_DEFAULT: f32 = 3.0;
/// Setting bounds (preview.wheel_rows).
const WHEEL_ROWS_LEAST: f32 = 0.25;
const WHEEL_ROWS_MOST: f32 = 100.0;

/// Setting default (preview.key_turn): the turn of the camera at a press of its key, in radians.
const KEY_TURN_DEFAULT: f32 = 0.1;
/// Setting bounds (preview.key_turn): a thousandth of a radian at least, a quarter turn at most.
const KEY_TURN_LEAST: f32 = 0.001;
const KEY_TURN_MOST: f32 = std::f32::consts::FRAC_PI_2;

/// Setting default (preview.key_steps): the steps closer of the camera at a press of its key.
const KEY_STEPS_DEFAULT: f32 = 1.0;
/// Setting bounds (preview.key_steps).
const KEY_STEPS_LEAST: f32 = 0.01;
const KEY_STEPS_MOST: f32 = 100.0;

/// Setting default (preview.log_lines): the lines the log keeps, the last ones.
const LOG_LINES_DEFAULT: u32 = 64;
/// Setting bounds (preview.log_lines): the room of the lists that show the log is the greatest.
const LOG_LINES_LEAST: u32 = 8;
pub(crate) const LOG_LINES_MOST: u32 = 256;

/// The settings of the preview itself, `preview.*`: the size of the swarm, the keys of the
/// camera, the wheel of the tree, the log. A person sets them, for the session or in their own
/// file; the commands and the keys read them when they play.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "preview.settings", version = 1, default)]
#[settings(domain = "preview", group = none)]
pub(crate) struct PreviewSettings {
    /// The most boxes the command that adds boxes makes; a swarm larger already, from
    /// `--swarm`, takes no more.
    #[reflect(range(MOST_BOXES_LEAST..=SWARM_MOST), unit = "count(objects)")]
    #[setting(default = MOST_BOXES_DEFAULT, machine = none,
              origin = "to_measure: four million boxes, the load the preview is meant to stay fluid with, not measured by a bench yet (the benches of the editor, step 1); more is a choice",
              sources = "user, session", writer = author)]
    pub(crate) most_boxes: u64,

    /// How many times more boxes, or fewer, at each step of the commands that add or remove
    /// boxes.
    #[reflect(range(GROWTH_LEAST..=GROWTH_MOST), unit = "count(units)")]
    #[setting(default = GROWTH_DEFAULT, machine = none,
              origin = "reasoning: a power of ten at each step, the sizes a person reads at a glance",
              sources = "user, session", writer = author)]
    pub(crate) growth: u64,

    /// The rows of the tree of the scene one line of a wheel scrolls, turned over it or sent by
    /// `preview.scroll.move`.
    #[reflect(range(WHEEL_ROWS_LEAST..=WHEEL_ROWS_MOST), unit = "count(rows)")]
    #[setting(default = WHEEL_ROWS_DEFAULT, machine = none,
              origin = "reasoning: three rows a line, as the lists of the systems scroll",
              sources = "user, session", writer = author)]
    pub(crate) wheel_rows: f32,

    /// The turn of the camera at a press of a key that turns it, in radians.
    #[reflect(range(KEY_TURN_LEAST..=KEY_TURN_MOST), unit = "rad")]
    #[setting(default = KEY_TURN_DEFAULT, machine = none,
              origin = "reasoning: a tenth of a radian, a small turn that a key held repeats smoothly",
              sources = "user, session", writer = author)]
    pub(crate) key_turn: f32,

    /// The steps closer of the camera at a press of a key that brings it closer or farther.
    #[reflect(range(KEY_STEPS_LEAST..=KEY_STEPS_MOST), unit = "count(steps)")]
    #[setting(default = KEY_STEPS_DEFAULT, machine = none,
              origin = "reasoning: one step of the wheel of the view per press",
              sources = "user, session", writer = author)]
    pub(crate) key_steps: f32,

    /// The lines the log of the commands keeps, the last ones; changed, the log keeps its newest
    /// lines that fit.
    #[reflect(range(LOG_LINES_LEAST..=LOG_LINES_MOST), unit = "count(records)")]
    #[setting(default = LOG_LINES_DEFAULT, machine = none,
              origin = "reasoning: a screen of lines and more; the log reserves them once",
              sources = "user, session", writer = author)]
    pub(crate) log_lines: u32,
}

/// The keys of the settings of the preview, found once at the opening.
#[derive(Debug, Clone, Copy)]
struct PreviewKeys {
    most_boxes: SettingKey,
    growth: SettingKey,
    wheel_rows: SettingKey,
    key_turn: SettingKey,
    key_steps: SettingKey,
    log_lines: SettingKey,
}

/// Why a setting refused a value: what the command that wrote it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// No setting has this name.
    Unknown,
    /// Only the files of the project, or the build, set it: not the window.
    Fixed,
    /// The value does not fit it.
    Unfit,
}

/// The engine's settings and what a write answered last.
pub(crate) struct EngineSettings {
    registry: SettingsRegistry,
    /// For each setting, by its key, the source the window writes it in: the session where the
    /// setting takes it, else the file of the user; none for a setting only the files of the
    /// project set, or only the build: the window shows it and does not set it.
    sources: Vec<Option<Source>>,
    /// For each setting, by its key, whether the editor reads its value: false for those of a
    /// set inscribed for its declarations alone ([`Inscribed`]).
    applied: Vec<bool>,
    batch: SettingsBatch,
    out: VersionOut,
    /// The number of the next write, for its answer.
    invocation: u64,
    /// Where the settings of the preview lie.
    preview: PreviewKeys,
    /// The settings of the preview as they stand, read again after each write: a key pressed,
    /// a line of the wheel or a command reads them without a search of the registry.
    preview_now: PreviewSettings,
    /// Where the settings of the text of the controls lie, each with the field of the set it fills.
    text_keys: Box<[(SettingKey, FieldIndex)]>,
    /// The settings of the text of the controls as they stand, read again after each write that
    /// changed one, and how many times they changed: the text of the editor follows them.
    text_now: TextValues,
    text_version: u64,
}

impl std::fmt::Debug for EngineSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineSettings")
            .field("settings", &self.registry.len())
            .finish_non_exhaustive()
    }
}

impl EngineSettings {
    /// The registry with every set of the engine, frozen. At the opening: it allocates.
    pub(crate) fn open() -> Result<Self, String> {
        let failed = |what: &str, error: &dyn std::fmt::Display| format!("{what}: {error}");
        let mut builder = SettingsBuilder::new(&[], HostKind::Editor, HostProfile::Development);
        let inscribed = inscribed()?;
        let read_alone = inscribed.read_alone;
        for (name, keys) in &inscribed.keys {
            builder.declare_keys(name, keys);
        }
        for (module, set) in inscribed.sets {
            builder
                .add_set(module, set)
                .map_err(|error| failed(set.type_name, &error))?;
        }
        let (registry, _) = builder
            .freeze()
            .map_err(|error| failed("the registry of settings", &error))?;
        let sources = every_key(&registry)
            .map(|key| writable(&registry, key))
            .collect();
        let applied = every_key(&registry)
            .map(|key| {
                registry.decl_index().location(key).is_none_or(|(set, _)| {
                    !read_alone.iter().any(|alone| std::ptr::eq(*alone, set))
                })
            })
            .collect();
        let found = |name: &str| match registry.decl_index().lookup(name) {
            Lookup::Found { key, .. } => Ok(key),
            Lookup::ModuleAbsent(_) | Lookup::Unknown => Err(format!("{name} is not declared")),
        };
        let preview = PreviewKeys {
            most_boxes: found("preview.most_boxes")?,
            growth: found("preview.growth")?,
            wheel_rows: found("preview.wheel_rows")?,
            key_turn: found("preview.key_turn")?,
            key_steps: found("preview.key_steps")?,
            log_lines: found("preview.log_lines")?,
        };
        // Each setting with the field of the set its path names: one rank, a field of the set.
        let text_keys = TextValues::DECL
            .settings
            .iter()
            .map(|setting| {
                let field = match setting.path {
                    [rank] => u16::try_from(*rank).ok().map(FieldIndex),
                    _ => None,
                };
                let field = field.ok_or_else(|| format!("{} names no field", setting.name))?;
                Ok((found(setting.name)?, field))
            })
            .collect::<Result<_, String>>()?;
        let mut settings = Self {
            registry,
            sources,
            applied,
            batch: SettingsBatch::new(),
            out: VersionOut::new(),
            invocation: 0,
            preview,
            preview_now: PreviewSettings::default(),
            text_keys,
            text_now: TextValues::default(),
            text_version: 0,
        };
        settings.preview_now = settings.read_preview();
        settings.text_now = settings.read_text();
        Ok(settings)
    }

    /// The settings of the preview as they stand: what the commands and the keys read when
    /// they play.
    pub(crate) fn preview(&self) -> &PreviewSettings {
        &self.preview_now
    }

    /// The settings of the preview read from the registry. A value the registry would not hold
    /// (none: never) is its default.
    fn read_preview(&self) -> PreviewSettings {
        let keys = self.preview;
        let defaults = PreviewSettings::default();
        let whole = |key, default| match self.value(key) {
            Some(SettingValue::Unsigned(value)) => *value,
            _ => default,
        };
        let number = |key, default| match self.value(key) {
            Some(SettingValue::Float(value)) => *value as f32,
            _ => default,
        };
        PreviewSettings {
            most_boxes: whole(keys.most_boxes, defaults.most_boxes),
            growth: whole(keys.growth, defaults.growth),
            wheel_rows: number(keys.wheel_rows, defaults.wheel_rows),
            key_turn: number(keys.key_turn, defaults.key_turn),
            key_steps: number(keys.key_steps, defaults.key_steps),
            log_lines: u32::try_from(whole(keys.log_lines, defaults.log_lines.into()))
                .unwrap_or(defaults.log_lines),
        }
    }

    /// The settings of the text of the controls as they stand.
    pub(crate) fn text(&self) -> &TextValues {
        &self.text_now
    }

    /// How many times the settings of the text of the controls changed since the opening: the
    /// text of the editor takes them again only when it moved.
    pub(crate) fn text_version(&self) -> u64 {
        self.text_version
    }

    /// The settings of the text of the controls read from the registry, each into the field of
    /// the set its path names. A value the registry would not hold (none: never) leaves its
    /// default.
    fn read_text(&self) -> TextValues {
        let mut values = TextValues::default();
        for (key, field) in &self.text_keys {
            if let Some(value) = self.value(*key) {
                // A kind that does not fit (none: the registry holds the kind declared) leaves
                // the default.
                let written = values.write(*field, value);
                debug_assert!(written.is_ok(), "the registry holds the kind declared");
            }
        }
        values
    }

    /// How many writes were asked (each written or refused): what reads the settings reads them
    /// again only when it moved.
    pub(crate) fn version(&self) -> u64 {
        self.invocation
    }

    /// The count of settings.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.registry.len()
    }

    /// The names of every setting, in the order of the registry.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> + '_ {
        every_key(&self.registry).map(|key| self.registry.name(key))
    }

    /// The key of `name`, if the registry declares it.
    pub(crate) fn key(&self, name: &str) -> Option<SettingKey> {
        match self.registry.decl_index().lookup(name) {
            Lookup::Found { key, .. } => Some(key),
            Lookup::ModuleAbsent(_) | Lookup::Unknown => None,
        }
    }

    /// What `key` holds.
    pub(crate) fn kind(&self, key: SettingKey) -> Option<SettingKind> {
        self.registry.kind(key)
    }

    /// The bounds of the number `key` holds, if it has some.
    pub(crate) fn range(&self, key: SettingKey) -> Option<(f64, f64)> {
        Some(match self.registry.field_desc(key)?.range? {
            NumericRange::Signed { min, max } => (min as f64, max as f64),
            NumericRange::Unsigned { min, max } => (min as f64, max as f64),
            NumericRange::Float { min, max } => (min, max),
        })
    }

    /// The value of `key` now, common to every world.
    pub(crate) fn value(&self, key: SettingKey) -> Option<&SettingValue> {
        self.registry.effective(key, Address::Common)
    }

    /// Whether a source other than its default gives `key` its value: the line is « modified ».
    pub(crate) fn changed(&self, key: SettingKey) -> bool {
        !matches!(
            self.registry.position(key, Address::Common),
            Some(Position::Default { .. }) | None
        )
    }

    /// The value the words `words` give the setting `key`, read as its kind holds it (`true`,
    /// a number, the rank of a choice, a text); refused if they do not fit.
    fn parse(&self, key: SettingKey, words: &str) -> Result<SettingValue, Refusal> {
        /// Words that do not read as the kind of the setting.
        fn unfit<E>(_: E) -> Refusal {
            Refusal::Unfit
        }
        let kind = self.kind(key).ok_or(Refusal::Unknown)?;
        Ok(match kind.scalar {
            ScalarKind::Bool => SettingValue::Bool(words.parse().map_err(unfit)?),
            ScalarKind::Int { signed: false, .. } => {
                SettingValue::Unsigned(words.parse().map_err(unfit)?)
            }
            ScalarKind::Int { signed: true, .. } => {
                SettingValue::Signed(words.parse().map_err(unfit)?)
            }
            ScalarKind::Float { .. } => SettingValue::Float(words.parse().map_err(unfit)?),
            ScalarKind::Choice { .. } => SettingValue::Choice(words.parse().map_err(unfit)?),
            ScalarKind::Text => SettingValue::Text(Box::from(words)),
            _ => return Err(Refusal::Unfit),
        })
    }

    /// The words its declaration gives `key` (in English: the engine's own), or none.
    pub(crate) fn help(&self, key: SettingKey) -> &'static str {
        self.registry
            .field_desc(key)
            .and_then(|field| field.texts.doc())
            .unwrap_or_default()
    }

    /// The category its declaration gives `key` (`appearance`, `text_memory`…), or none.
    pub(crate) fn category(&self, key: SettingKey) -> Option<&'static str> {
        self.registry
            .field_desc(key)
            .and_then(|field| field.texts.category())
    }

    /// Whether the editor reads the value of `key`: false for a setting of a set inscribed for
    /// its declarations alone, which a value written changes nothing in the editor.
    pub(crate) fn applied(&self, key: SettingKey) -> bool {
        self.applied.get(key.index()).copied().unwrap_or(true)
    }

    /// The names of the variants of the choice `key` holds, in the order of their ranks.
    pub(crate) fn choices(&self, key: SettingKey) -> &'static [VariantDesc] {
        self.registry
            .field_desc(key)
            .map_or(&[], |field| field.type_desc().variants)
    }

    /// The source the window writes `key` in, if it sets it.
    pub(crate) fn source(&self, key: SettingKey) -> Option<Source> {
        self.sources.get(key.index()).copied().flatten()
    }

    /// The source the window writes `name` in; refused for a name no setting has, or for a
    /// setting the window does not set.
    fn source_of(&self, name: &str) -> Result<(SettingKey, Source), Refusal> {
        let key = self.key(name).ok_or(Refusal::Unknown)?;
        Ok((key, self.source(key).ok_or(Refusal::Fixed)?))
    }

    /// Writes the value the words `words` give `name` ([`Self::parse`]) in its source; its
    /// refusal, if any: a setting the window does not set is refused as such, whatever the words.
    pub(crate) fn set(&mut self, name: &str, words: &str) -> Result<(), Refusal> {
        let (key, source) = self.source_of(name)?;
        let value = self.parse(key, words)?;
        self.apply(
            key,
            SettingsEntry::Write(WriteRequest {
                target: SettingTarget::Name(Box::from(name)),
                value: EntryValue::Value(value),
                source,
                dry_run: false,
            }),
        )
    }

    /// Clears what was written to `name` in its source: what is under shows again.
    pub(crate) fn reset(&mut self, name: &str) -> Result<(), Refusal> {
        let (key, source) = self.source_of(name)?;
        self.apply(
            key,
            SettingsEntry::Clear(ClearRequest {
                what: ClearWhat::One(SettingTarget::Name(Box::from(name))),
                source,
            }),
        )
    }

    /// Applies one entry for `key` in one batch of the registry; refused if the registry refused
    /// it. What the batch before released (the values and the sources it replaced, its answers)
    /// is freed first: the registry keeps it until then, and a session of writes would grow
    /// without end. The settings of the text are read again only for a key of their own.
    fn apply(&mut self, key: SettingKey, entry: SettingsEntry) -> Result<(), Refusal> {
        self.out.free_released();
        self.invocation += 1;
        self.batch.push(self.invocation, entry);
        if let Some(version) = self.registry.apply_batch(&mut self.batch, &mut self.out) {
            self.batch.give_back_version(version);
        }
        self.preview_now = self.read_preview();
        if self.text_keys.iter().any(|(text, _)| *text == key) {
            let text = self.read_text();
            if text != self.text_now {
                self.text_now = text;
                self.text_version += 1;
            }
        }
        match self.out.replies.first().map(|reply| &reply.outcome) {
            Some(ReplyOutcome::Written(Err(_)) | ReplyOutcome::Cleared(Err(_))) => {
                Err(Refusal::Unfit)
            }
            _ => Ok(()),
        }
    }
}

/// Every key of `registry`, in its order.
fn every_key(registry: &SettingsRegistry) -> impl Iterator<Item = SettingKey> + '_ {
    (0..registry.len())
        .filter_map(|rank| u32::try_from(rank).ok())
        .map(SettingKey)
}

/// The source a write of `key` is taken in, tried without writing: the session, else the file
/// of the user; none when the setting takes neither.
fn writable(registry: &SettingsRegistry, key: SettingKey) -> Option<Source> {
    let mut request = WriteRequest {
        target: SettingTarget::Name(Box::from(registry.name(key))),
        value: EntryValue::Value(registry.effective(key, Address::Common)?.clone()),
        source: Source::Session,
        dry_run: true,
    };
    [Source::Session, Source::User].into_iter().find(|source| {
        request.source = *source;
        registry.try_write(&request).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_settings_freeze_and_a_write_is_read_back_then_cleared() {
        let mut settings = match EngineSettings::open() {
            Ok(settings) => settings,
            Err(error) => panic!("the registry of settings opens: {error}"),
        };
        assert!(settings.len() >= 300, "{}", settings.len());
        let set = every_key(&settings.registry)
            .filter(|key| settings.source(*key).is_some())
            .count();
        // The files of the project set the others; the session or the file of the user these.
        assert!(set > 100 && set < settings.len(), "{set}");
        let name = "history.max_steps";
        let Some(key) = settings.key(name) else {
            panic!("{name} is declared");
        };
        let before = settings.value(key).cloned();
        assert!(!settings.changed(key));
        assert_eq!(settings.set(name, "7"), Ok(()));
        assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(7)));
        assert!(settings.changed(key));
        assert_eq!(settings.reset(name), Ok(()));
        assert_eq!(settings.value(key).cloned(), before);
        assert!(!settings.changed(key));
    }

    #[test]
    fn a_refusal_says_whether_the_setting_is_unknown_set_elsewhere_or_given_a_value_that_does_not_fit()
     {
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        let unknown = "no.such.setting";
        assert_eq!(settings.set(unknown, "true"), Err(Refusal::Unknown));
        assert_eq!(settings.reset(unknown), Err(Refusal::Unknown));
        let Some(fixed) = every_key(&settings.registry).find(|key| settings.source(*key).is_none())
        else {
            panic!("a setting only the files of the project set");
        };
        let fixed = settings.registry.name(fixed).to_owned();
        assert_eq!(settings.reset(&fixed), Err(Refusal::Fixed));
        assert_eq!(
            settings.set(&fixed, "words that fit nothing"),
            Err(Refusal::Fixed),
            "set elsewhere, whatever the words"
        );
        let name = "history.max_steps";
        assert_eq!(settings.set(name, "many"), Err(Refusal::Unfit));
        assert_eq!(
            settings.set(name, &u64::MAX.to_string()),
            Err(Refusal::Unfit),
            "past its bounds"
        );
    }

    /// The settings of the preview are declared with their defaults, set like any other, and
    /// read back as they stand.
    #[test]
    fn the_settings_of_the_preview_hold_their_defaults_and_follow_a_write() {
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        assert_eq!(*settings.preview(), PreviewSettings::default());
        assert_eq!(settings.preview().most_boxes, MOST_BOXES_DEFAULT);
        assert_eq!(settings.set("preview.key_turn", "0.25"), Ok(()));
        assert_eq!(settings.set("preview.log_lines", "16"), Ok(()));
        let preview = settings.preview();
        assert_eq!((preview.key_turn, preview.log_lines), (0.25, 16));
        assert_eq!(
            settings.set("preview.most_boxes", &(SWARM_MOST + 1).to_string()),
            Err(Refusal::Unfit),
            "no more boxes than a machine holds"
        );
    }

    /// The settings of the text of the controls are the registry's: their defaults the text's,
    /// a write of one read back in the values the text takes, their version moved by it alone.
    #[test]
    fn the_settings_of_the_text_hold_their_defaults_and_follow_a_write_of_their_own() {
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        assert_eq!(*settings.text(), TextValues::default());
        let version = settings.text_version();
        assert_eq!(settings.set("preview.log_lines", "16"), Ok(()));
        assert_eq!(settings.text_version(), version, "another setting written");
        assert_eq!(settings.set("controls.text.size_body", "20"), Ok(()));
        assert_eq!(settings.text().size_body, 20.0);
        assert_eq!(settings.text_version(), version + 1);
        assert_eq!(settings.set("controls.text.mono_family", "Menlo"), Ok(()));
        assert_eq!(settings.text().mono_family, "Menlo");
        assert_eq!(settings.reset("controls.text.size_body"), Ok(()));
        assert_eq!(settings.text().size_body, TextValues::default().size_body);
        assert_eq!(settings.text_version(), version + 3);
    }

    /// The bounds of the caches of the text are bounds of the memory of the machine, not a taste
    /// of the person: one value for the whole host (the workstation), in a section of their own,
    /// « Mémoire du texte » (`text_memory`), not among the colours of the appearance (editeur.md
    /// amendment 2, point 2).
    #[test]
    fn the_bounds_of_the_caches_of_the_text_are_the_workstation_s_in_a_section_of_their_own() {
        use t3dd_reflect::Reflected;
        use t3dd_settings::Scope;
        let fields = TextValues::TYPE_DESC.fields;
        let mut caches = 0;
        for setting in TextValues::DECL.settings {
            let cache = setting.name.starts_with("controls.text.cache_");
            caches += usize::from(cache);
            let field = setting
                .path
                .first()
                .and_then(|rank| fields.get(*rank as usize));
            let category = field.and_then(|field| field.texts.category());
            assert_eq!(setting.scope == Scope::Global, cache, "{}", setting.name);
            assert_eq!(category == Some("text_memory"), cache, "{}", setting.name);
        }
        assert_eq!(caches, 9, "the nine bounds of the caches");
    }

    /// A value of the text of the controls changed in the registry changes the text made from it
    /// with no restart: a line of the body is laid again at its new size, taller and wider; the
    /// texts at the other densities follow (lot E1b, editeur.md amendment 2, point 3.3).
    #[test]
    fn changing_the_size_of_the_body_changes_the_line_with_no_restart() {
        use crate::densities::Densities;
        use t3dd_controls::text::{Style, Text};
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        let mut text = Text::load(
            Some(std::path::Path::new(crate::args::DEFAULT_FONT)),
            settings.text(),
        );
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
            settings.set("controls.text.size_body", &size.to_string()),
            Ok(())
        );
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

    /// What each write replaces (the value, the source, the answers) is freed before the next:
    /// a session of writes, as a slider dragged plays them, never makes the registry's lists of
    /// what it released grow.
    #[test]
    fn what_a_write_replaces_is_freed_before_the_next() {
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        let released = |out: &VersionOut| {
            out.released_sources.len()
                + out.released_prepared.len()
                + out.released_values.len()
                + out.released_replies.len()
                + out.released_notes.len()
        };
        let name = "history.max_steps";
        assert_eq!(settings.set(name, "1"), Ok(()));
        let after_one = released(&settings.out);
        for steps in 2..200 {
            assert_eq!(settings.set(name, &steps.to_string()), Ok(()));
        }
        assert!(
            released(&settings.out) <= after_one + 1,
            "{} released after 200 writes, {after_one} after one",
            released(&settings.out)
        );
    }
}

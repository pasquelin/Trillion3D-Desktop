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
use t3dd_controls::settings::{LookValues, TextValues};
use t3dd_engine::settings::foundation;
use t3dd_module::ModuleDefinition;
use t3dd_reflect::{NumericRange, VariantDesc};
use t3dd_settings::commands::SETTING_MODULE;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, DeclaredKey, EntryValue, FieldIndex, Lookup, Position,
    ReplyOutcome, ScalarKind, SettingKey, SettingKind, SettingSetDecl, SettingSetValue,
    SettingTarget, SettingValue, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry,
    Source, VersionOut, WriteRequest,
};

/// The modules the sets are inscribed for, as the engine inscribes them; the editor's own.
const ENGINE_MODULE: ModuleName = ModuleName("engine");
const ECS_MODULE: ModuleName = ModuleName("ecs");
const FRAME_MODULE: ModuleName = ModuleName("frame");
const CONTROLS_MODULE: ModuleName = ModuleName("controls");

/// The profile the editor opens its registry for, as a host of development: the defaults it
/// shows, and the levels of the channels of the journal.
const PROFILE: HostProfile = HostProfile::Development;

/// The module `gpu`, for its declarations alone: no realization, the editor opens no device
/// through it.
static GPU_MODULE: t3dd_gpu::GpuModule = t3dd_gpu::GpuModule::new(&[], None);

/// Fixed (structure): the modules of the engine whose declarations the editor inscribes, in the
/// order the editor inscribes them, each by the name its crate exports (`MODULE_NAME`, the name
/// its manifest gives, which the test `the_name_of_each_module_is_the_one_its_manifest_gives`
/// holds to).
static MODULES: [(ModuleName, &dyn ModuleDefinition); 5] = [
    (t3dd_gpu::MODULE_NAME, &GPU_MODULE),
    (t3dd_input::MODULE_NAME, &t3dd_input::MODULE),
    (t3dd_platform::MODULE_NAME, &t3dd_platform::MODULE),
    (t3dd_link::MODULE_NAME, &t3dd_link::MODULE),
    (t3dd_present::MODULE_NAME, &t3dd_present::MODULE),
];

/// The sets of settings the crates of the engine declare that the editor does not inscribe, each
/// by its stable name, with its reason: every other set is in [`inscribed`], which the guard
/// `every_set_a_crate_of_the_engine_declares_is_inscribed_or_left_out` holds to, the one reader.
#[cfg(test)]
pub(crate) const LEFT_OUT: [(&str, &str); 6] = [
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

/// The settings with keys whose keys the editor names none of, each by its declared name, with
/// its reason: they have no line in the window. Every other setting of a set inscribed has one
/// line per key, which the test
/// `every_setting_of_every_set_inscribed_is_in_the_registry_or_said_without_keys` holds to.
#[cfg(test)]
const WITHOUT_KEYS: [(&str, &str); 2] = [
    (
        "module.*.initial_state",
        "one key per module the project takes, its default from the manifest of the module: the \
         editor reads no manifest of modules yet (its pages of the modules, docs/design/\
         editeur-reglages.md §3.6, lot L4)",
    ),
    (
        "frame.family.*.budget_permille",
        "one key per family of systems a module declares: none of the modules the editor \
         inscribes declares one yet; the first that does gives this setting its line",
    ),
];

/// What the editor inscribes in its registry: the sets of keys of the settings per key, declared
/// first, and every set with the module it is inscribed for.
pub(crate) struct Inscribed {
    keys: Vec<(&'static str, Vec<DeclaredKey>)>,
    pub(crate) sets: Vec<(ModuleName, &'static SettingSetDecl)>,
    /// The sets whose values the editor reads: the registry's own (which applies them itself),
    /// the editor's and the controls'. Every other set is inscribed for its declarations alone:
    /// nothing in the editor reads its values (it runs no scheduler of the engine, no world of
    /// the engine's, no conductor, no history of the engine, no device of the GPU, no reading of
    /// the devices of input, no link, no server of MCP), so the window shows its lines greyed,
    /// said (the decision of the conductor of 2026-12-06 for the lot E2).
    read: Vec<&'static SettingSetDecl>,
}

/// The one list of what the editor inscribes, as the engine inscribes it at its start: the
/// sets of the crate of the registry (the registry's own settings, `setting.*`, the builder of
/// the registry declares itself, never here) and the scheduler's, the engine's, the world's, the
/// conductor's, as their crates declare them; the sets of the modules of the engine (`gpu`,
/// `input`, `window`, `link`, the host of the modules), as their declarations give them; those
/// of the program (the scene's — its documents', its loading's and its play's —, the server of
/// MCP's; not the project's, `LEFT_OUT`), each for the module its domain names; the editor's
/// own, and the text of the controls. Each list is read from its crate, never copied. At the
/// opening: it allocates.
pub(crate) fn inscribed() -> Result<Inscribed, String> {
    let each = |sets: &'static [&'static SettingSetDecl], module: ModuleName| {
        sets.iter().map(move |set| (module, *set))
    };
    // The keys of `journal.level.*` and of `frame.family.*.budget_permille`, from the
    // declarations of the modules, as the engine freezes them at its start (`journal_channels`,
    // `journal_level_keys`, `ModuleDeclarations::family_budget_keys`): the editor freezes no
    // journal of its own.
    let mut module_channels = Vec::new();
    let mut families = Vec::new();
    let mut keys = Vec::new();
    let mut sets: Vec<(ModuleName, &'static SettingSetDecl)> = each(t3dd_settings::SETTING_SETS, SETTING_MODULE)
            // The editor's own first: on the page General, its section comes first, open.
            .chain(
                crate::settings::SETTING_SETS
                    .iter()
                    .map(|(set, _)| (module_of(set), *set)),
            )
            .chain(each(t3dd_tasks::TASK_SETS, t3dd_tasks::TASK_MODULE))
            .chain(each(
                t3dd_engine::settings::memory::MEMORY_SETS,
                ENGINE_MODULE,
            ))
            .chain(each(
                foundation::FOUNDATION_SETS,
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
    for (name, module) in MODULES {
        let declared = module.declare().map_err(|error| error.to_string())?;
        declared.journal_channels_of(name, &mut module_channels);
        declared.family_budget_keys(&mut families);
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
    }
    keys.push((
        foundation::JOURNAL_CHANNELS,
        foundation::journal_level_keys(
            PROFILE,
            &foundation::journal_channels(PROFILE, &module_channels),
        ),
    ));
    keys.push((t3dd_frame::FAMILY_KEYS, families));
    // The host of the modules: one value per module the project takes (`modules`), none named
    // here (`WITHOUT_KEYS`).
    let host = t3dd_module::ModuleStateSettings::DECL;
    keys.extend(
        host.settings
            .iter()
            .filter_map(|setting| setting.keys)
            .map(|name| (name, Vec::new())),
    );
    let program = t3dd_scene::settings::SceneDocumentSettings::SETS
        .iter()
        .chain(t3dd_scene::settings::SceneLoadSettingSets::SETS)
        .copied()
        .chain([host, t3dd_mcp::McpSettings::DECL]);
    sets.extend(program.map(|set| (module_of(set), set)));
    sets.extend(each(t3dd_controls::settings::SETTING_SETS, CONTROLS_MODULE));
    let read = t3dd_settings::SETTING_SETS
        .iter()
        .copied()
        .chain(crate::settings::SETTING_SETS.iter().map(|(set, _)| *set))
        .chain(t3dd_controls::settings::SETTING_SETS.iter().copied())
        .collect();
    Ok(Inscribed { keys, sets, read })
}

/// The module a set is inscribed for when its crate names none: the first segment of its
/// domain, as the engine inscribes the sets a host passes.
fn module_of(set: &SettingSetDecl) -> ModuleName {
    ModuleName(set.domain.split('.').next().unwrap_or(set.domain))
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
    /// The name is a line of the window that shows this setting: the setting is written by its
    /// own name, never by two.
    Shown(&'static str),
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
    /// The sets the editor reads, each as it stands, read again after each write of one of its
    /// settings: a key pressed, a line of the wheel or a command reads them without a search of
    /// the registry.
    followed: FollowedSets,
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
        let mut builder = SettingsBuilder::new(&[], HostKind::Editor, PROFILE);
        let inscribed = inscribed()?;
        let read = inscribed.read;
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
                registry
                    .decl_index()
                    .location(key)
                    .is_none_or(|(set, _)| read.iter().any(|one| std::ptr::eq(*one, set)))
            })
            .collect();
        let followed = FollowedSets::of(&registry)?;
        Ok(Self {
            registry,
            sources,
            applied,
            batch: SettingsBatch::new(),
            out: VersionOut::new(),
            invocation: 0,
            followed,
        })
    }

    /// The settings of the editor of the domain `editor` as they stand: what the commands and the
    /// keys read when they play.
    pub(crate) fn editor(&self) -> &crate::settings::EditorSettings {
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

    /// The title the editor's set of the domain `domain` declares (`editor(title = …)`), or none
    /// for a domain of no set of the editor.
    pub(crate) fn set_title(domain: &str) -> Option<&'static str> {
        crate::settings::SETTING_SETS
            .iter()
            .find(|(set, _)| set.domain == domain)
            .and_then(|(_, desc)| desc.texts.title())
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

    /// Why the window of settings greys the line of `key`, if it does: only the files of the
    /// project set it; else the editor does not read it, and a value written would change nothing
    /// there. Said on the line and by `preview.unbuilt.list`, never in silence.
    pub(crate) fn greyed(&self, key: SettingKey) -> Option<crate::labels::Label> {
        if self.source(key).is_none() {
            return Some(crate::labels::Label::SetFixedByProject);
        }
        (!self.applied(key)).then_some(crate::labels::Label::SetNotAppliedYet)
    }

    /// Every setting the window of settings greys, by its name, and why ([`Self::greyed`]).
    pub(crate) fn all_greyed(&self) -> impl Iterator<Item = (&str, crate::labels::Label)> + '_ {
        every_key(&self.registry)
            .filter_map(|key| Some((self.registry.name(key), self.greyed(key)?)))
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
        self.followed.take(&self.registry, key);
        match self.out.replies.first().map(|reply| &reply.outcome) {
            Some(ReplyOutcome::Written(Err(_)) | ReplyOutcome::Cleared(Err(_))) => {
                Err(Refusal::Unfit)
            }
            _ => Ok(()),
        }
    }
}

/// A set of settings the editor follows: where its settings lie in the registry, each with the
/// field of the set it fills, its values as they stand, and how many times they changed.
#[derive(Debug)]
pub(crate) struct Followed<T> {
    keys: Box<[(SettingKey, FieldIndex)]>,
    now: T,
    version: u64,
}

impl<T: SettingSetValue + Default + PartialEq> Followed<T> {
    /// The set `decl` found in `registry`, its values read from it. At the opening: it allocates.
    fn of(registry: &SettingsRegistry, decl: &SettingSetDecl) -> Result<Self, String> {
        let keys = decl
            .settings
            .iter()
            .map(|setting| {
                let field = match setting.path {
                    [rank] => u16::try_from(*rank).ok().map(FieldIndex),
                    _ => None,
                };
                let field = field.ok_or_else(|| format!("{} names no field", setting.name))?;
                match registry.decl_index().lookup(setting.name) {
                    Lookup::Found { key, .. } => Ok((key, field)),
                    Lookup::ModuleAbsent(_) | Lookup::Unknown => {
                        Err(format!("{} is not declared", setting.name))
                    }
                }
            })
            .collect::<Result<_, String>>()?;
        let mut followed = Self {
            keys,
            now: T::default(),
            version: 0,
        };
        followed.now = followed.read(registry);
        Ok(followed)
    }

    /// The values as they stand.
    pub(crate) fn now(&self) -> &T {
        &self.now
    }

    /// How many times the values changed since the opening: what follows them takes them again
    /// only when it moved.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The values read from `registry`, each into the field of the set its path names. A value the
    /// registry would not hold (none: never) leaves its default.
    fn read(&self, registry: &SettingsRegistry) -> T {
        let mut values = T::default();
        for (key, field) in &self.keys {
            if let Some(value) = registry.effective(*key, Address::Common) {
                // A kind that does not fit (none: the registry holds the kind declared) leaves
                // the default.
                let written = values.write(*field, value);
                debug_assert!(written.is_ok(), "the registry holds the kind declared");
            }
        }
        values
    }
}

/// What every followed set does after a write, whatever its type.
trait Follow {
    /// Reads the values again if `key` is one of the set's, and counts a change.
    fn take(&mut self, registry: &SettingsRegistry, key: SettingKey);
}

impl<T: SettingSetValue + Default + PartialEq> Follow for Followed<T> {
    fn take(&mut self, registry: &SettingsRegistry, key: SettingKey) {
        if !self.keys.iter().any(|(own, _)| *own == key) {
            return;
        }
        let values = self.read(registry);
        if values != self.now {
            self.now = values;
            self.version += 1;
        }
    }
}

/// Every set the editor follows: the editor's own (`editor.*`) and the controls'
/// (`controls.look.*`, `controls.text.*`).
#[derive(Debug)]
pub(crate) struct FollowedSets {
    pub(crate) editor: Followed<crate::settings::EditorSettings>,
    pub(crate) history: Followed<crate::settings::HistorySettings>,
    pub(crate) readout: Followed<crate::settings::ReadoutSettings>,
    pub(crate) tooltip: Followed<crate::settings::TooltipSettings>,
    pub(crate) click: Followed<crate::settings::ClickSettings>,
    pub(crate) wheel: Followed<crate::settings::WheelSettings>,
    pub(crate) window: Followed<crate::settings::WindowSettings>,
    pub(crate) window_size: Followed<crate::settings::WindowSizeSettings>,
    pub(crate) project: Followed<crate::settings::ProjectSettings>,
    pub(crate) font: Followed<crate::settings::FontSettings>,
    pub(crate) present: Followed<crate::settings::PresentSettings>,
    pub(crate) view: Followed<crate::settings::ViewSettings>,
    pub(crate) measure: Followed<crate::settings::MeasureSettings>,
    pub(crate) navigation: Followed<crate::settings::NavigationSettings>,
    pub(crate) camera: Followed<crate::settings::CameraSettings>,
    pub(crate) full_screen: Followed<crate::settings::FullScreenSettings>,
    pub(crate) system_buttons: Followed<crate::settings::SystemButtonsSettings>,
    pub(crate) chart: Followed<crate::settings::ChartValues>,
    pub(crate) chart_light: Followed<crate::settings::ChartLightValues>,
    pub(crate) chart_compact: Followed<crate::settings::ChartCompactValues>,
    pub(crate) appearance: Followed<crate::settings::LookSettings>,
    pub(crate) look: Followed<LookValues>,
    pub(crate) light: Followed<t3dd_controls::variants::LightValues>,
    pub(crate) compact: Followed<t3dd_controls::variants::CompactValues>,
    pub(crate) text: Followed<TextValues>,
}

impl FollowedSets {
    /// Every set found in `registry`. At the opening: it allocates.
    fn of(registry: &SettingsRegistry) -> Result<Self, String> {
        use crate::settings as own;
        Ok(Self {
            editor: Followed::of(registry, own::EditorSettings::DECL)?,
            history: Followed::of(registry, own::HistorySettings::DECL)?,
            readout: Followed::of(registry, own::ReadoutSettings::DECL)?,
            tooltip: Followed::of(registry, own::TooltipSettings::DECL)?,
            click: Followed::of(registry, own::ClickSettings::DECL)?,
            wheel: Followed::of(registry, own::WheelSettings::DECL)?,
            window: Followed::of(registry, own::WindowSettings::DECL)?,
            window_size: Followed::of(registry, own::WindowSizeSettings::DECL)?,
            project: Followed::of(registry, own::ProjectSettings::DECL)?,
            font: Followed::of(registry, own::FontSettings::DECL)?,
            present: Followed::of(registry, own::PresentSettings::DECL)?,
            view: Followed::of(registry, own::ViewSettings::DECL)?,
            measure: Followed::of(registry, own::MeasureSettings::DECL)?,
            navigation: Followed::of(registry, own::NavigationSettings::DECL)?,
            camera: Followed::of(registry, own::CameraSettings::DECL)?,
            full_screen: Followed::of(registry, own::FullScreenSettings::DECL)?,
            system_buttons: Followed::of(registry, own::SystemButtonsSettings::DECL)?,
            chart: Followed::of(registry, own::ChartValues::DECL)?,
            chart_light: Followed::of(registry, own::ChartLightValues::DECL)?,
            chart_compact: Followed::of(registry, own::ChartCompactValues::DECL)?,
            appearance: Followed::of(registry, own::LookSettings::DECL)?,
            look: Followed::of(registry, LookValues::DECL)?,
            light: Followed::of(registry, t3dd_controls::variants::LightValues::DECL)?,
            compact: Followed::of(registry, t3dd_controls::variants::CompactValues::DECL)?,
            text: Followed::of(registry, TextValues::DECL)?,
        })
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
        self.appearance.now().density == crate::settings::Density::Compact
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

    /// Reads again the set `key` belongs to, after a write of it.
    fn take(&mut self, registry: &SettingsRegistry, key: SettingKey) {
        let every: [&mut dyn Follow; _] = [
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
            &mut self.navigation,
            &mut self.camera,
            &mut self.full_screen,
            &mut self.system_buttons,
            &mut self.chart,
            &mut self.chart_light,
            &mut self.chart_compact,
            &mut self.appearance,
            &mut self.look,
            &mut self.light,
            &mut self.compact,
            &mut self.text,
        ];
        for followed in every {
            followed.take(registry, key);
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

    /// The settings of the editor are declared with their defaults, set like any other, and
    /// read back as they stand.
    #[test]
    fn the_settings_of_the_editor_hold_their_defaults_and_follow_a_write() {
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        assert_eq!(
            *settings.editor(),
            crate::settings::EditorSettings::default()
        );
        assert_eq!(
            settings.editor().most_boxes,
            crate::settings::EditorSettings::MOST_BOXES_DEFAULT
        );
        assert_eq!(settings.set("editor.key_turn", "0.25"), Ok(()));
        assert_eq!(settings.set("editor.log_lines", "16"), Ok(()));
        let editor = settings.editor();
        assert_eq!((editor.key_turn, editor.log_lines), (0.25, 16));
        assert_eq!(
            settings.set(
                "editor.most_boxes",
                &(crate::settings::EditorSettings::MOST_BOXES_RANGE.end() + 1).to_string()
            ),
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
        assert_eq!(settings.set("editor.log_lines", "16"), Ok(()));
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

    /// The look of the controls follows its settings: a write of one moves their version alone,
    /// and the look made from them again shows it, with no restart.
    #[test]
    fn the_look_of_the_controls_follows_a_write_of_its_settings() {
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        assert_eq!(*settings.followed().look.now(), LookValues::default());
        let version = settings.followed().look.version();
        assert_eq!(settings.set("editor.log_lines", "16"), Ok(()));
        assert_eq!(settings.followed().look.version(), version, "another set");
        assert_eq!(settings.set("controls.look.accent", "16711680"), Ok(()));
        assert_eq!(settings.followed().look.version(), version + 1);
        let system = t3dd_controls::widgets::SystemLook::default();
        let look =
            t3dd_controls::widgets::Look::chart(settings.followed().look.now(), &system, 1.0);
        let chart = t3dd_controls::widgets::Look::chart(&LookValues::default(), &system, 1.0);
        assert_ne!(look.accent, chart.accent, "the accent written");
    }

    /// The appearance of the window chooses the variants of the look: the light theme (or the
    /// system's appearance under `system`), the compact density; the motions are cut as the
    /// system says, unless set by hand, which wins.
    #[test]
    fn the_theme_the_density_and_the_motions_follow_the_appearance_of_the_window() {
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        let chart = LookValues::default();
        let followed = settings.followed();
        assert_eq!(followed.look_values(true), chart, "dark by default");
        assert!(followed.reduce_motion(true) && !followed.reduce_motion(false));
        let version = followed.look_version();
        assert_eq!(settings.set("editor.look.theme", "2"), Ok(()));
        let followed = settings.followed();
        assert!(followed.look_version() > version);
        assert_eq!(followed.look_values(true), chart, "a dark system");
        let light = t3dd_controls::variants::LightValues::default();
        assert_eq!(
            followed.look_values(false).panel,
            light.panel,
            "a light system"
        );
        assert_eq!(settings.set("editor.look.density", "1"), Ok(()));
        let compact = t3dd_controls::variants::CompactValues::default();
        assert_eq!(
            settings.followed().look_values(true).control,
            compact.control
        );
        assert_eq!(settings.set("editor.look.reduce_motion", "2"), Ok(()));
        assert!(!settings.followed().reduce_motion(true), "off by hand wins");
    }

    /// Option is a choice of the key of the boost (§9); the margin before the deadline
    /// of an image, the wait of the end of the device, the looks while the full screen settles
    /// and the calls of the pointer are settings, written like any other (finding 37).
    #[test]
    fn the_boost_takes_option_and_the_values_of_the_presentation_are_settings() {
        let Ok(mut settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        assert_eq!(settings.set("editor.navigation.boost_key", "0"), Ok(()));
        assert_eq!(
            settings.set("editor.navigation.boost_key", "1"),
            Ok(()),
            "Option is a choice (editeur.md §9)"
        );
        assert_eq!(
            settings.followed().navigation.now().boost_key,
            crate::settings::BoostKey::Alt
        );
        for (name, words) in [
            ("editor.present.display_margin_ms", "6"),
            ("editor.present.close_wait_ms", "3000"),
            ("editor.system_buttons.settle_looks", "20"),
            ("editor.system_buttons.settle_every_ms", "50"),
            ("editor.system_buttons.pointer_recalls", "3"),
        ] {
            assert_eq!(settings.set(name, words), Ok(()), "{name}");
        }
        let head = crate::system_buttons::FullScreenSettings::of(
            settings.followed().full_screen.now(),
            settings.followed().system_buttons.now(),
        );
        assert_eq!((head.settle_looks, head.pointer_recalls), (20, 3));
        assert_eq!(head.settle_every, std::time::Duration::from_millis(50));
        assert_eq!(settings.followed().present.now().display_margin_ms, 6);
    }

    /// Each setting of each set the editor inscribes is in its registry, so the window has a line
    /// for it: a setting with keys has one per key; one whose keys the editor names none of is
    /// said, with its reason, in `WITHOUT_KEYS`, never left out in silence. An entry of that list
    /// that has a key since, or that no set declares, fails too.
    #[test]
    fn every_setting_of_every_set_inscribed_is_in_the_registry_or_said_without_keys() {
        let Ok(settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        let inscribed = match inscribed() {
            Ok(inscribed) => inscribed,
            Err(message) => panic!("{message}"),
        };
        let index = settings.registry.decl_index();
        let own = t3dd_settings::RegistrySettings::DECL;
        let mut missing = Vec::new();
        let mut declared = 0;
        for set in inscribed.sets.iter().map(|(_, set)| *set).chain([own]) {
            for (rank, setting) in set.settings.iter().enumerate() {
                declared += 1;
                let lines = every_key(&settings.registry)
                    .filter(|key| {
                        index.location(*key).is_some_and(|(held, field)| {
                            std::ptr::eq(held, set) && field.index() == rank
                        })
                    })
                    .count();
                let said = WITHOUT_KEYS.iter().find(|(name, _)| *name == setting.name);
                if let Some((_, why)) = said {
                    assert!(
                        lines == 0,
                        "{} has a line: it leaves WITHOUT_KEYS, where it was said because {why}",
                        setting.name
                    );
                } else if lines == 0 {
                    missing.push(setting.name);
                }
            }
        }
        // The registry holds the settings of these sets and no other: each setting declared has
        // its keys there, but those said without any.
        let mut located: Vec<(usize, usize)> = every_key(&settings.registry)
            .filter_map(|key| index.location(key))
            .map(|(set, field)| (set.address(), field.index()))
            .collect();
        located.sort_unstable();
        located.dedup();
        assert_eq!(
            located.len() + WITHOUT_KEYS.len(),
            declared,
            "the settings of the registry against those the sets inscribed declare"
        );
        assert!(
            missing.is_empty(),
            "settings the editor inscribes with no line in its window, and not said: {missing:?}"
        );
        for (name, why) in WITHOUT_KEYS {
            let still = inscribed
                .sets
                .iter()
                .any(|(_, set)| set.settings.iter().any(|setting| setting.name == name));
            assert!(
                still,
                "{name} is said without keys for nothing (said because {why})"
            );
        }
    }

    /// The keys of `journal.level.*` are the channels of the foundation, in their order, then
    /// those the modules the editor inscribes declare, in theirs: one line per channel, nine
    /// today (the eight of the foundation and the GPU's).
    #[test]
    fn the_levels_of_the_journal_are_the_channels_of_the_foundation_and_of_the_modules() {
        let Ok(settings) = EngineSettings::open() else {
            panic!("the registry of settings opens");
        };
        let mut expected: Vec<String> = foundation::FOUNDATION_CHANNELS
            .iter()
            .map(|(channel, _)| format!("journal.level.{channel}"))
            .collect();
        for (name, module) in MODULES {
            let Ok(declared) = module.declare() else {
                panic!("the module {} declares itself", name.0);
            };
            expected.extend(
                declared
                    .channels()
                    .iter()
                    .map(|channel| format!("journal.level.{}", channel.name)),
            );
        }
        let found: Vec<&str> = settings
            .names()
            .filter(|name| name.starts_with("journal.level."))
            .collect();
        assert_eq!(found, expected);
    }

    /// The name the editor gives each module it inscribes (its crate's `MODULE_NAME`) is the one
    /// its manifest gives (`name` of `[package.metadata.t3dd.module]`), which a project takes it
    /// under. The manifests are read as text: the editor links no reader of the catalog.
    #[test]
    fn the_name_of_each_module_is_the_one_its_manifest_gives() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let manifests = [
            ("t3dd_gpu_module", t3dd_gpu::MODULE_NAME),
            ("t3dd_input", t3dd_input::MODULE_NAME),
            ("t3dd_platform", t3dd_platform::MODULE_NAME),
            ("t3dd_link", t3dd_link::MODULE_NAME),
            ("t3dd_present", t3dd_present::MODULE_NAME),
        ];
        assert_eq!(
            manifests.map(|(_, name)| name),
            MODULES.map(|(name, _)| name),
            "one manifest per module inscribed"
        );
        for (folder, name) in manifests {
            let path = crates.join(folder).join("Cargo.toml");
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) => panic!("{}: {error}", path.display()),
            };
            let given = text
                .lines()
                .skip_while(|line| line.trim() != "[package.metadata.t3dd.module]")
                .skip(1)
                .take_while(|line| !line.trim_start().starts_with('['))
                .find_map(|line| line.trim().strip_prefix("name = \""))
                .and_then(|rest| rest.strip_suffix('"'));
            assert_eq!(given, Some(name.0), "{}", path.display());
        }
    }
}

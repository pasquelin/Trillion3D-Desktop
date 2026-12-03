//! The engine's settings, as the window of settings shows them: the registry of settings
//! (`t3dd_settings`) with every set the engine's crates declare, inscribed as the engine
//! inscribes them at its start (the registry's own, the scheduler's, the engine's, the world's,
//! the conductor's, then the project's and the scene's as a host passes them), frozen once at the opening. A line of the window reads a setting here by its
//! name, and the commands `preview.setting.set` and `preview.setting.reset` write it here, in the
//! source of the session, through one batch of the registry.

use t3dd_base::{HostKind, HostProfile, ModuleName};
use t3dd_reflect::{NumericRange, VariantDesc};
use t3dd_settings::commands::SETTING_MODULE;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, EntryValue, Lookup, Position, ReplyOutcome, ScalarKind,
    SettingKey, SettingKind, SettingTarget, SettingValue, SettingsBatch, SettingsBuilder,
    SettingsEntry, SettingsRegistry, Source, VersionOut, WriteRequest,
};

/// The modules the sets are inscribed for, as the engine inscribes them.
const ENGINE_MODULE: ModuleName = ModuleName("engine");
const ECS_MODULE: ModuleName = ModuleName("ecs");
const FRAME_MODULE: ModuleName = ModuleName("frame");

/// The engine's settings and what a write answered last.
pub(crate) struct EngineSettings {
    registry: SettingsRegistry,
    /// For each setting, by its key, the source the window writes it in: the session where the
    /// setting takes it, else the file of the user; none for a setting only the files of the
    /// project set, or only the build: the window shows it and does not set it.
    sources: Vec<Option<Source>>,
    batch: SettingsBatch,
    out: VersionOut,
    /// The number of the next write, for its answer.
    invocation: u64,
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
        for set in t3dd_settings::SETTING_SETS {
            builder
                .add_set(SETTING_MODULE, set)
                .map_err(|error| failed(set.type_name, &error))?;
        }
        t3dd_tasks::declare_sets(&mut builder).map_err(|error| failed("task.*", &error))?;
        builder.declare_keys(
            t3dd_engine::settings::foundation::JOURNAL_CHANNELS,
            &t3dd_engine::settings::foundation::journal_channel_keys(),
        );
        let engine = t3dd_engine::settings::memory::MEMORY_SETS
            .iter()
            .chain(t3dd_engine::settings::foundation::FOUNDATION_SETS)
            .chain(t3dd_engine::settings::build::BUILD_SETS)
            .chain(t3dd_engine::settings::command::COMMAND_SETS);
        for set in engine {
            builder
                .add_set(ENGINE_MODULE, set)
                .map_err(|error| failed(set.type_name, &error))?;
        }
        for set in t3dd_ecs::settings::EcsSettings::SETS {
            builder
                .add_set(ECS_MODULE, set)
                .map_err(|error| failed(set.type_name, &error))?;
        }
        // Every set `frame.*`, as the engine's facade inscribes them: the families of systems of
        // the host first, none yet.
        builder.declare_keys(t3dd_frame::FAMILY_KEYS, &[]);
        for set in t3dd_frame::SETTING_SETS {
            builder
                .add_set(FRAME_MODULE, set)
                .map_err(|error| failed(set.type_name, &error))?;
        }
        // The sets of the program, each for the module its domain names, as the engine
        // inscribes the sets a host passes.
        for set in t3dd_project::SETTING_SETS
            .iter()
            .chain(t3dd_scene::settings::SceneDocumentSettings::SETS)
        {
            let module = set.domain.split('.').next().unwrap_or(set.domain);
            builder
                .add_set(ModuleName(module), set)
                .map_err(|error| failed(set.type_name, &error))?;
        }
        let (registry, _) = builder
            .freeze()
            .map_err(|error| failed("the registry of settings", &error))?;
        let sources = (0..registry.len())
            .filter_map(|rank| u32::try_from(rank).ok())
            .map(|rank| writable(&registry, SettingKey(rank)))
            .collect();
        Ok(Self {
            registry,
            sources,
            batch: SettingsBatch::new(),
            out: VersionOut::new(),
            invocation: 0,
        })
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
        (0..self.registry.len())
            .filter_map(|rank| u32::try_from(rank).ok())
            .map(|rank| self.registry.name(SettingKey(rank)))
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

    /// The value the words `words` give the setting `name`, read as its kind holds it (`true`,
    /// a number, the rank of a choice, a text); the refusal, said, if they do not fit.
    pub(crate) fn parse(&self, name: &str, words: &str) -> Result<SettingValue, String> {
        let refused = || format!("{words:?} does not fit {name}");
        let kind = self
            .key(name)
            .and_then(|key| self.kind(key))
            .ok_or_else(|| format!("{name} is not a setting of the engine"))?;
        Ok(match kind.scalar {
            ScalarKind::Bool => SettingValue::Bool(words.parse().map_err(|_| refused())?),
            ScalarKind::Int { signed: false, .. } => {
                SettingValue::Unsigned(words.parse().map_err(|_| refused())?)
            }
            ScalarKind::Int { signed: true, .. } => {
                SettingValue::Signed(words.parse().map_err(|_| refused())?)
            }
            ScalarKind::Float { .. } => SettingValue::Float(words.parse().map_err(|_| refused())?),
            ScalarKind::Choice { .. } => {
                SettingValue::Choice(words.parse().map_err(|_| refused())?)
            }
            ScalarKind::Text => SettingValue::Text(Box::from(words)),
            _ => return Err(refused()),
        })
    }

    /// The words its declaration gives `key` (in English: the engine's own), or none.
    pub(crate) fn help(&self, key: SettingKey) -> &'static str {
        self.registry
            .field_desc(key)
            .and_then(|field| field.texts.doc())
            .unwrap_or_default()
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

    /// The source the window writes `name` in; the refusal, said, if it does not set it.
    fn source_of(&self, name: &str) -> Result<Source, String> {
        self.key(name)
            .and_then(|key| self.source(key))
            .ok_or_else(|| format!("{name} is set by the files of the project, not here"))
    }

    /// Writes `value` to `name` in its source; the refusal, said, if any.
    pub(crate) fn write(&mut self, name: &str, value: SettingValue) -> Result<(), String> {
        let source = self.source_of(name)?;
        self.apply(SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Name(Box::from(name)),
            value: EntryValue::Value(value),
            source,
            dry_run: false,
        }))
    }

    /// Clears what was written to `name` in its source: what is under shows again.
    pub(crate) fn reset(&mut self, name: &str) -> Result<(), String> {
        let source = self.source_of(name)?;
        self.apply(SettingsEntry::Clear(ClearRequest {
            what: ClearWhat::One(SettingTarget::Name(Box::from(name))),
            source,
        }))
    }

    /// Applies one entry in one batch of the registry; its refusal, said, if any.
    fn apply(&mut self, entry: SettingsEntry) -> Result<(), String> {
        self.invocation += 1;
        self.batch.push(self.invocation, entry);
        self.out.replies.clear();
        if let Some(version) = self.registry.apply_batch(&mut self.batch, &mut self.out) {
            self.batch.give_back_version(version);
        }
        match self.out.replies.first().map(|reply| &reply.outcome) {
            Some(ReplyOutcome::Written(Err(refusal))) => Err(format!("{refusal:?}")),
            Some(ReplyOutcome::Cleared(Err(refusal))) => Err(format!("{refusal:?}")),
            _ => Ok(()),
        }
    }
}

/// The source a write of `key` is taken in, tried without writing: the session, else the file
/// of the user; none when the setting takes neither.
fn writable(registry: &SettingsRegistry, key: SettingKey) -> Option<Source> {
    let value = registry.effective(key, Address::Common)?.clone();
    let name: Box<str> = Box::from(registry.name(key));
    [Source::Session, Source::User].into_iter().find(|source| {
        registry
            .try_write(&WriteRequest {
                target: SettingTarget::Name(name.clone()),
                value: EntryValue::Value(value.clone()),
                source: *source,
                dry_run: true,
            })
            .is_ok()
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
        let set = (0..settings.len())
            .filter_map(|rank| u32::try_from(rank).ok())
            .filter(|rank| settings.source(SettingKey(*rank)).is_some())
            .count();
        // The files of the project set the others; the session or the file of the user these.
        assert!(set > 100 && set < settings.len(), "{set}");
        let name = "history.max_steps";
        let Some(key) = settings.key(name) else {
            panic!("{name} is declared");
        };
        let before = settings.value(key).cloned();
        assert!(!settings.changed(key));
        assert_eq!(settings.write(name, SettingValue::Unsigned(7)), Ok(()));
        assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(7)));
        assert!(settings.changed(key));
        assert_eq!(settings.reset(name), Ok(()));
        assert_eq!(settings.value(key).cloned(), before);
        assert!(!settings.changed(key));
        assert!(
            settings
                .write("no.such.setting", SettingValue::Bool(true))
                .is_err()
        );
    }
}

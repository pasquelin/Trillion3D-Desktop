//! The settings of the registry itself, `setting.*`, those its own code reads
//! (`docs/design/reglages.md` §9, table « Réglages »). Declared by hand, as a crate may
//! declare a set without the derivation: the same static data, the same `match` by rank.
//! The registry resolves them like any other set and reads their values from its own
//! resolution.

use t3dd_reflect::{
    FieldDesc, FieldTexts, NumericRange, Reflect, ReflectError, Reflected, TypeDesc, Unit,
    ValueKind, ValueVisitor, VariantDesc, boxed_default, copy_value, value_as, visit_composite,
};

use crate::decl::{
    DefaultContext, DefaultOrigin, DefaultRule, FieldIndex, GroupName, MachineRule, OnlyIn,
    ReloadTarget, Scope, SettingDecl, SettingSetDecl, SettingSetValue, Source, SourceSet,
    TakesEffect, Writer,
};
use crate::value::{KindMismatch, SettingType, SettingValue, choice_rank, choice_value};

/// What happens to a value of a profile beyond a limit of the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ProfileLimitPolicy {
    /// Brought to the limit, with the warning `setting.clamped`.
    #[default]
    Clamp,
    /// Not applied: the next position gives the value.
    Refuse,
}

const POLICY_VARIANTS: &[VariantDesc] = &[VariantDesc::unit("clamp"), VariantDesc::unit("refuse")];

impl Reflected for ProfileLimitPolicy {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
        "setting.profile_limit_policy",
        1,
        POLICY_VARIANTS,
        Some(boxed_default::<ProfileLimitPolicy>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for ProfileLimitPolicy {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }
    fn field(&self, _index: usize) -> Option<&dyn Reflect> {
        None
    }
    fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
        None
    }
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        Ok(())
    }
    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
    fn variant_rank(&self) -> Option<usize> {
        Some(match self {
            Self::Clamp => 0,
            Self::Refuse => 1,
        })
    }
    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        *self = match rank {
            0 => Self::Clamp,
            1 => Self::Refuse,
            _ => return Err(ReflectError::NoSuchField),
        };
        Ok(())
    }
}

impl SettingType for ProfileLimitPolicy {
    fn to_value(&self) -> SettingValue {
        choice_value(self.variant_rank().unwrap_or_default())
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        match choice_rank(value, POLICY_VARIANTS.len())? {
            0 => Ok(Self::Clamp),
            _ => Ok(Self::Refuse),
        }
    }
}

/// The settings the registry reads.
#[derive(Clone, PartialEq, Debug)]
pub struct RegistrySettings {
    /// `setting.author_files`: whether this build reads and edits the files of the author
    /// (the Cargo option `author-files`). A setting of the build.
    pub author_files: bool,
    /// `setting.max_text_bytes`: the longest text of a setting.
    pub max_text_bytes: u32,
    /// `setting.max_list_items`: the longest list of a setting.
    pub max_list_items: u32,
    /// `setting.max_profile_depth`: the longest chain of parents of a profile.
    pub max_profile_depth: u32,
    /// `setting.profile_limit_policy`: a value of a profile beyond a limit of the device.
    pub profile_limit_policy: ProfileLimitPolicy,
    /// `setting.suggestions`: the names an unknown name is answered with, at most.
    pub suggestions: u32,
    /// `setting.suggestion_max_distance`: the edits that still make a name a typo.
    pub suggestion_max_distance: u32,
    /// `setting.fact_settle_ms`: how long a fact that gives means back stays before it
    /// applies.
    pub fact_settle_ms: u32,
    /// `setting.delta_capacity`: the fields of a version held for one track without growing.
    pub delta_capacity: u32,
    /// `setting.freeze_warn_ms`: past it, the freeze says which of its steps were slow.
    pub freeze_warn_ms: u32,
    /// `setting.event_values`: whether `setting.changed` carries the former and the new
    /// value of a scalar.
    pub event_values: bool,
}

/// The defaults, written once: the `Default` of the set.
impl Default for RegistrySettings {
    fn default() -> Self {
        Self {
            author_files: cfg!(feature = "author-files"),
            max_text_bytes: 4_096,
            max_list_items: 1_024,
            max_profile_depth: 8,
            profile_limit_policy: ProfileLimitPolicy::Clamp,
            suggestions: 3,
            suggestion_max_distance: 2,
            fact_settle_ms: 2_000,
            delta_capacity: 4_096,
            freeze_warn_ms: 100,
            event_values: true,
        }
    }
}

const fn bounded_u32(name: &'static str, min: u64, max: u64, unit: Unit) -> FieldDesc {
    FieldDesc::of::<u32>(name)
        .with_range(NumericRange::Unsigned { min, max })
        .with_unit(unit)
}

const REGISTRY_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<bool>("author_files").with_texts(&FieldTexts::documented(
        "Whether this build reads and edits the author's TOML files. Off in a shipped game, \
         which reads only its prepared table and the player's file.",
    )),
    bounded_u32("max_text_bytes", 16, 1_048_576, Unit::Byte).with_texts(&FieldTexts::documented(
        "The longest text a setting holds; a longer text is data, not a setting.",
    )),
    bounded_u32("max_list_items", 1, 1_048_576, Unit::Count("count(items)")).with_texts(
        &FieldTexts::documented(
            "The longest list a setting holds; a longer list is data, not a setting.",
        ),
    ),
    bounded_u32("max_profile_depth", 1, 64, Unit::Count("count(profiles)")).with_texts(
        &FieldTexts::documented("The longest chain of parents of a profile."),
    ),
    FieldDesc::of::<ProfileLimitPolicy>("profile_limit_policy").with_texts(
        &FieldTexts::documented(
            "What happens to a profile value beyond a device limit: brought to the limit with a \
             warning, or refused.",
        ),
    ),
    bounded_u32(
        "suggestions",
        0,
        crate::index::SUGGESTIONS_MAX as u64,
        Unit::Count("count(names)"),
    )
    .with_texts(&FieldTexts::documented(
        "How many names close to an unknown name an answer proposes, at most.",
    )),
    bounded_u32("suggestion_max_distance", 0, 8, Unit::Count("count(edits)")).with_texts(
        &FieldTexts::documented(
            "How many edits of one letter still make a name a typo of another.",
        ),
    ),
    bounded_u32("fact_settle_ms", 0, 60_000, Unit::Millisecond).with_texts(
        &FieldTexts::documented(
            "How long a fact that gives back resources (more cores, more memory) must hold \
             before it applies; a fact that takes resources away applies at once.",
        ),
    ),
    bounded_u32(
        "delta_capacity",
        64,
        1_048_576,
        Unit::Count("count(fields)"),
    )
    .with_texts(&FieldTexts::documented(
        "How many changed fields the buffer of one world holds without growing.",
    )),
    bounded_u32("freeze_warn_ms", 1, 60_000, Unit::Millisecond).with_texts(
        &FieldTexts::documented(
            "Past this time, the journal names the slow steps of building the settings registry. \
             A warning threshold, not a budget.",
        ),
    ),
    FieldDesc::of::<bool>("event_values").with_texts(&FieldTexts::documented(
        "Whether `setting.changed` carries the former and the new value of a scalar.",
    )),
];

impl Reflected for RegistrySettings {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        "setting.registry_settings",
        1,
        REGISTRY_FIELDS,
        Some(boxed_default::<RegistrySettings>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for RegistrySettings {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        let field = FieldIndex(u16::try_from(index).ok()?);
        self.setting(field).map(|setting| setting as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        let field = FieldIndex(u16::try_from(index).ok()?);
        self.setting_mut(field)
            .map(|setting| setting as &mut dyn Reflect)
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

impl RegistrySettings {
    /// The field at `field`, as a setting to read.
    fn setting(&self, field: FieldIndex) -> Option<&dyn SettingField> {
        Some(match field.0 {
            0 => &self.author_files,
            1 => &self.max_text_bytes,
            2 => &self.max_list_items,
            3 => &self.max_profile_depth,
            4 => &self.profile_limit_policy,
            5 => &self.suggestions,
            6 => &self.suggestion_max_distance,
            7 => &self.fact_settle_ms,
            8 => &self.delta_capacity,
            9 => &self.freeze_warn_ms,
            10 => &self.event_values,
            _ => return None,
        })
    }

    /// The field at `field`, as a setting to write.
    fn setting_mut(&mut self, field: FieldIndex) -> Option<&mut dyn SettingField> {
        Some(match field.0 {
            0 => &mut self.author_files,
            1 => &mut self.max_text_bytes,
            2 => &mut self.max_list_items,
            3 => &mut self.max_profile_depth,
            4 => &mut self.profile_limit_policy,
            5 => &mut self.suggestions,
            6 => &mut self.suggestion_max_distance,
            7 => &mut self.fact_settle_ms,
            8 => &mut self.delta_capacity,
            9 => &mut self.freeze_warn_ms,
            10 => &mut self.event_values,
            _ => return None,
        })
    }
}

/// A field of a set, as an object: what lets one `match` serve every way of reaching a field
/// by rank, the reflection included.
trait SettingField: Reflect {
    fn value(&self) -> SettingValue;
    fn write(&mut self, value: &SettingValue) -> Result<(), KindMismatch>;
    fn swap(&mut self, value: &mut SettingValue) -> Result<(), KindMismatch>;
}

impl<T: SettingType + Reflect> SettingField for T {
    fn value(&self) -> SettingValue {
        self.to_value()
    }
    fn write(&mut self, value: &SettingValue) -> Result<(), KindMismatch> {
        self.assign(value)
    }
    fn swap(&mut self, value: &mut SettingValue) -> Result<(), KindMismatch> {
        self.swap_value(value)
    }
}

impl SettingSetValue for RegistrySettings {
    fn decl(&self) -> &'static SettingSetDecl {
        &REGISTRY_SET
    }

    fn read(&self, field: FieldIndex) -> SettingValue {
        self.setting(field)
            .map_or(SettingValue::Empty, |setting| setting.value())
    }

    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch> {
        self.setting_mut(field).ok_or(KindMismatch)?.write(value)
    }

    fn swap(&mut self, field: FieldIndex, value: &mut SettingValue) -> Result<(), KindMismatch> {
        self.setting_mut(field).ok_or(KindMismatch)?.swap(value)
    }

    fn clone_set(&self) -> Box<dyn SettingSetValue> {
        Box::new(self.clone())
    }
}

fn new_registry_settings(_context: &DefaultContext) -> Box<dyn SettingSetValue> {
    Box::new(RegistrySettings::default())
}

/// A setting of the registry: global, no group, `machine = none`, written by the author in
/// the project and the session, effective at the next boundary.
const fn registry_setting(
    name: &'static str,
    path: &'static [u32],
    origin: DefaultOrigin,
) -> SettingDecl {
    SettingDecl {
        name,
        path,
        default: DefaultRule::Fixed,
        machine: MachineRule::None,
        origin,
        sources: SourceSet::of(&[Source::Project, Source::Session]),
        writer: Writer::Author,
        scope: Scope::Global,
        simulation: false,
        takes_effect: TakesEffect::NextBoundary,
        group: None,
        selects: None,
        keys: None,
        rebuilds: &[],
        since: None,
        renamed_from: &[],
        deprecated: None,
        only_in: OnlyIn::All,
    }
}

/// The reason the settings of the registry give for their reloads.
const FILES_RELOAD: &str = "read when the files of settings are loaded";

const REGISTRY_SETTINGS: &[SettingDecl] = &[
    SettingDecl {
        takes_effect: TakesEffect::Build {
            reason: "the reader of the files of the author is compiled in or left out",
        },
        // Fixed by the build: no file gives it a value.
        sources: SourceSet::NONE,
        ..registry_setting(
            "setting.author_files",
            &[0],
            DefaultOrigin::Measure(
                "reading the author's TOML files against reading the prepared table \
                 (bench/resultats/P1/prep-reglages-formats.json)",
            ),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::Project]),
        ..registry_setting(
            "setting.max_text_bytes",
            &[1],
            DefaultOrigin::Standard(
                "PATH_MAX of Linux, 4096 bytes: the longest path of the systems aimed at",
            ),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::Project]),
        ..registry_setting(
            "setting.max_list_items",
            &[2],
            DefaultOrigin::Reasoning("past a thousand items a list is data, not a setting"),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::Project]),
        takes_effect: TakesEffect::Reload {
            target: ReloadTarget::Resource("settings_files"),
            reason: FILES_RELOAD,
        },
        ..registry_setting(
            "setting.max_profile_depth",
            &[3],
            DefaultOrigin::Reasoning("past eight parents an author no longer reads a chain"),
        )
    },
    SettingDecl {
        takes_effect: TakesEffect::Reload {
            target: ReloadTarget::Resource("settings_files"),
            reason: FILES_RELOAD,
        },
        ..registry_setting(
            "setting.profile_limit_policy",
            &[4],
            DefaultOrigin::Reasoning(
                "a profile written for a big machine stays usable on a small one, and says so",
            ),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::User, Source::Session]),
        writer: Writer::Player,
        ..registry_setting(
            "setting.suggestions",
            &[5],
            DefaultOrigin::Reasoning("enough for a typo and a rename, read at a glance"),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::User, Source::Session]),
        writer: Writer::Player,
        ..registry_setting(
            "setting.suggestion_max_distance",
            &[6],
            DefaultOrigin::Reasoning("one forgotten letter and one swap of two neighbours"),
        )
    },
    registry_setting(
        "setting.fact_settle_ms",
        &[7],
        DefaultOrigin::ToMeasure("prep-ordonnanceur, part E"),
    ),
    SettingDecl {
        sources: SourceSet::of(&[Source::Project]),
        takes_effect: TakesEffect::Reload {
            target: ReloadTarget::Host,
            reason: "the buffers of the versions are made at the start",
        },
        ..registry_setting(
            "setting.delta_capacity",
            &[8],
            DefaultOrigin::ToMeasure("bench/reglages, scenario profile"),
        )
    },
    SettingDecl {
        takes_effect: TakesEffect::Reload {
            target: ReloadTarget::Host,
            reason: "read when the registry freezes",
        },
        ..registry_setting(
            "setting.freeze_warn_ms",
            &[9],
            DefaultOrigin::Reasoning("what a person perceives as immediate"),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::Session]),
        ..registry_setting(
            "setting.event_values",
            &[10],
            DefaultOrigin::Reasoning(
                "a client that follows the changes need not read each value again",
            ),
        )
    },
];

/// The declaration of the settings of the registry.
pub static REGISTRY_SET: SettingSetDecl = SettingSetDecl {
    domain: "setting",
    type_name: "setting.registry_settings",
    group: GroupName::None,
    settings: REGISTRY_SETTINGS,
    new_default: new_registry_settings,
    check: None,
};

//! The settings `setting.*` that the files and the player's profiles read
//! (`docs/design/reglages.md` §9, table « Réglages »; amendments 3 point 8, 13 point 4, 14
//! points 9 and 13, 16 point 12): declared by hand, as `own.rs` declares the settings of the
//! registry, with the same static data and the same `match` by rank. Two sets: the files
//! (domain `setting`, global) and the user profiles (domain `setting.user`, one value per
//! profile).
//!
//! Every default is written once: in the `Default` of its set, or as a rule on the facts.
//! The defaults of `setting.file_max_depth` and `setting.file_max_bytes` are those of
//! `FileLimits::default()`, which the readers of the files take when no registry is there.

use t3dd_base::ModuleName;
use t3dd_reflect::{
    FieldDesc, FieldTexts, NumericRange, Reflect, ReflectError, Reflected, TypeDesc, Unit,
    ValueKind, ValueVisitor, boxed_default, copy_value, visit_composite,
};

use crate::decl::{
    DefaultContext, DefaultOrigin, DefaultRule, FieldIndex, GroupName, MachineRule, OnlyIn,
    ReloadTarget, Scope, SettingDecl, SettingSetDecl, SettingSetValue, Source, SourceSet,
    TakesEffect, Writer,
};
use crate::fact::FactView;
use crate::file::{FileLimits, PLAYER_FILE_NAME};
use crate::registry::{SettingsBuilder, SettingsError};
use crate::value::{KindMismatch, SettingType, SettingValue};

/// The module that declares the settings of the registry and of its files: the foundation's
/// domain `setting`, as `SettingsBuilder::new` declares the registry's own set.
pub const SETTING_MODULE: ModuleName = ModuleName("setting");

/// The folder, in the storage of the user, that holds one file of settings per project for a
/// host of development (`setting.dev_user_dir`): the tool's own folder. A name of format: the
/// files already written there are found by it.
pub const DEV_USER_FOLDER: &str = "t3dd/projects";

/// The fact the places of the files of the user follow: the folder of configuration the system
/// gives, absent when it gives none.
const USER_CONFIG_DIR: &str = "os.user_config_dir";

/// Declares the sets of this module in `builder`: the settings of the files and of the user
/// profiles. The facade calls it next to the sets of the modules.
pub fn declare_sets(builder: &mut SettingsBuilder) -> Result<(), SettingsError> {
    builder.add_set(SETTING_MODULE, &FILE_SET)?;
    builder.add_set(SETTING_MODULE, &USER_SET)
}

// ----- the files ---------------------------------------------------------------------------

/// The entries of a page at most: the bound of `setting.list_page_size` and of the `limit` of
/// the calls that page.
pub(crate) const PAGE_SIZE_MAX: u32 = 10_000;

/// The settings the reading and the writing of the files of settings take.
#[derive(Clone, PartialEq, Debug)]
pub struct FileSettings {
    /// `setting.strict_files`: whether a wrong line refuses the start.
    pub strict_files: bool,
    /// `setting.schema_directive`: whether a file the engine writes names its schema.
    pub schema_directive: bool,
    /// `setting.dev_user_dir`: the folder of the files of the user of a host of development.
    pub dev_user_dir: String,
    /// `setting.user_file`: the file of the player, in the storage of the user.
    pub user_file: String,
    /// `setting.user_save_delay_ms`: how long a profile stays unchanged before its file is
    /// written.
    pub user_save_delay_ms: u32,
    /// `setting.unreadable_user_file_suffix`: what an unreadable file of the user is renamed
    /// with.
    pub unreadable_user_file_suffix: String,
    /// `setting.list_page_size`: the entries of a page of a list when a call gives no limit.
    pub list_page_size: u32,
    /// `setting.facts_override`: a file of facts given instead of those read on the machine.
    pub facts_override: String,
    /// `setting.queue_capacity`: the entries that wait for the settings task, past which a
    /// caller is told to wait.
    pub queue_capacity: u32,
    /// `setting.file_max_depth`: the most objects and lists nested in a file.
    pub file_max_depth: u32,
    /// `setting.file_max_bytes`: the most bytes of a file.
    pub file_max_bytes: u32,
}

impl FileSettings {
    /// The limits a reader of a file takes from these settings.
    pub fn file_limits(&self) -> FileLimits {
        FileLimits {
            max_depth: usize::try_from(self.file_max_depth).unwrap_or(usize::MAX),
            max_bytes: usize::try_from(self.file_max_bytes).unwrap_or(usize::MAX),
        }
    }
}

/// The defaults, written once: the `Default` of the set. A derived setting holds the value of
/// its rule on a machine without facts.
impl Default for FileSettings {
    fn default() -> Self {
        let limits = FileLimits::default();
        Self {
            strict_files: false,
            schema_directive: true,
            dev_user_dir: String::new(),
            user_file: String::new(),
            user_save_delay_ms: 500,
            unreadable_user_file_suffix: String::from(".unreadable"),
            list_page_size: 100,
            facts_override: String::new(),
            queue_capacity: 1_024,
            file_max_depth: u32::try_from(limits.max_depth).unwrap_or(u32::MAX),
            file_max_bytes: u32::try_from(limits.max_bytes).unwrap_or(u32::MAX),
        }
    }
}

/// `setting.dev_user_dir`: the tool's folder in the storage of the user when the system gives
/// a folder of configuration; nothing otherwise, and then no file of the user is written.
fn dev_user_dir_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Text(Box::from(
        view.text(USER_CONFIG_DIR).map_or("", |_| DEV_USER_FOLDER),
    ))
}

/// `setting.user_file`: the file of the player at the root of the storage of the user, which
/// the host maps to the folder of configuration the system gives; nothing when it gives none.
fn user_file_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Text(Box::from(
        view.text(USER_CONFIG_DIR).map_or("", |_| PLAYER_FILE_NAME),
    ))
}

const fn bounded_u32(
    name: &'static str,
    min: u64,
    max: u64,
    unit: Unit,
    texts: &'static FieldTexts,
) -> FieldDesc {
    FieldDesc::of::<u32>(name)
        .with_range(NumericRange::Unsigned { min, max })
        .with_unit(unit)
        .with_texts(texts)
}

const FILE_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<bool>("strict_files").with_texts(&FieldTexts::documented(
        "Whether a wrong line in a settings file stops the start. Off for a game, which starts \
         with the other lines; the CI turns it on with `--set`.",
    )),
    FieldDesc::of::<bool>("schema_directive").with_texts(&FieldTexts::documented(
        "Whether an author's file (TOML) the engine writes names its schema on its first line, \
         so that any TOML editor colours, completes and checks it. The player's file, in JSON, \
         has no such line.",
    )),
    FieldDesc::of::<String>("dev_user_dir").with_texts(&FieldTexts::documented(
        "The folder, in the user's storage, that holds one user file per project for a \
         development host, never inside the project. Empty when the system has no \
         configuration folder.",
    )),
    FieldDesc::of::<String>("user_file").with_texts(&FieldTexts::documented(
        "The player's file, in JSON, a path in the user's storage. Empty when the system has \
         no configuration folder: nothing of the player is then written.",
    )),
    bounded_u32(
        "user_save_delay_ms",
        0,
        60_000,
        Unit::Millisecond,
        &FieldTexts::documented(
            "How long the player's values stay unchanged before their file is written: dragging a \
             slider writes once, at the end of the gesture.",
        ),
    ),
    FieldDesc::of::<String>("unreadable_user_file_suffix")
        .with_length(1, 32)
        .with_pattern("^[^/:]+$")
        .with_texts(&FieldTexts::documented(
            "What an unreadable user file is renamed with, before the date: it is set aside, \
             never read again, never removed.",
        )),
    bounded_u32(
        "list_page_size",
        1,
        PAGE_SIZE_MAX as u64,
        Unit::Count("count(entries)"),
        &FieldTexts::documented(
            "How many entries a page of `setting.list` and `setting.search` holds when a call \
             gives no limit.",
        ),
    ),
    FieldDesc::of::<String>("facts_override").with_texts(&FieldTexts::documented(
        "A file of facts read instead of the machine (tests, another kind of machine); empty \
         to read the machine.",
    )),
    bounded_u32(
        "queue_capacity",
        16,
        65_536,
        Unit::Count("count(entries)"),
        &FieldTexts::documented(
            "How many entries (facts, reloads) may wait for the settings task between two \
             service batches; past it, a caller is told to try again.",
        ),
    ),
    bounded_u32(
        "file_max_depth",
        16,
        1_024,
        Unit::Count("count(levels)"),
        &FieldTexts::documented(
            "How deep objects and lists may nest in a settings file, checked before any value is \
             read.",
        ),
    ),
    bounded_u32(
        "file_max_bytes",
        65_536,
        1 << 30,
        Unit::Byte,
        &FieldTexts::documented("The largest settings file, checked before its text is parsed."),
    ),
];

impl Reflected for FileSettings {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        "setting.file_settings",
        1,
        FILE_FIELDS,
        Some(boxed_default::<FileSettings>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for FileSettings {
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

impl FileSettings {
    /// The field at `field`, as a setting to read.
    fn setting(&self, field: FieldIndex) -> Option<&dyn SettingField> {
        Some(match field.0 {
            0 => &self.strict_files,
            1 => &self.schema_directive,
            2 => &self.dev_user_dir,
            3 => &self.user_file,
            4 => &self.user_save_delay_ms,
            5 => &self.unreadable_user_file_suffix,
            6 => &self.list_page_size,
            7 => &self.facts_override,
            8 => &self.queue_capacity,
            9 => &self.file_max_depth,
            10 => &self.file_max_bytes,
            _ => return None,
        })
    }

    /// The field at `field`, as a setting to write.
    fn setting_mut(&mut self, field: FieldIndex) -> Option<&mut dyn SettingField> {
        Some(match field.0 {
            0 => &mut self.strict_files,
            1 => &mut self.schema_directive,
            2 => &mut self.dev_user_dir,
            3 => &mut self.user_file,
            4 => &mut self.user_save_delay_ms,
            5 => &mut self.unreadable_user_file_suffix,
            6 => &mut self.list_page_size,
            7 => &mut self.facts_override,
            8 => &mut self.queue_capacity,
            9 => &mut self.file_max_depth,
            10 => &mut self.file_max_bytes,
            _ => return None,
        })
    }
}

impl SettingSetValue for FileSettings {
    fn decl(&self) -> &'static SettingSetDecl {
        &FILE_SET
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

fn new_file_settings(_context: &DefaultContext) -> Box<dyn SettingSetValue> {
    Box::new(FileSettings::default())
}

/// A setting of the files: global, no group, `machine = none`, written by the author in the
/// project and the session, effective at the next boundary.
const fn file_setting(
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

/// Read when the files of settings are loaded.
const FILES_RELOAD: TakesEffect = TakesEffect::Reload {
    target: ReloadTarget::Resource("settings_files"),
    reason: "read when the files of settings are loaded",
};

/// Read once, when the host starts.
const HOST_RELOAD: TakesEffect = TakesEffect::Reload {
    target: ReloadTarget::Host,
    reason: "read when the host starts, before the registry freezes",
};

const FILE_SETTINGS: &[SettingDecl] = &[
    SettingDecl {
        takes_effect: FILES_RELOAD,
        ..file_setting(
            "setting.strict_files",
            &[0],
            DefaultOrigin::Reasoning(
                "a game must not refuse to start for one wrong line; the CI must refuse it",
            ),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::Project]),
        ..file_setting(
            "setting.schema_directive",
            &[1],
            DefaultOrigin::Reasoning("one line of comment gives the schema to any editor of TOML"),
        )
    },
    SettingDecl {
        default: DefaultRule::Derived {
            rule: dev_user_dir_rule,
            reads: &[USER_CONFIG_DIR],
        },
        machine: MachineRule::Unstated,
        sources: SourceSet::of(&[Source::Session]),
        takes_effect: FILES_RELOAD,
        ..file_setting(
            "setting.dev_user_dir",
            &[2],
            DefaultOrigin::Fact("os.user_config_dir: outside the project, one file per project"),
        )
    },
    SettingDecl {
        default: DefaultRule::Derived {
            rule: user_file_rule,
            reads: &[USER_CONFIG_DIR],
        },
        machine: MachineRule::Unstated,
        takes_effect: HOST_RELOAD,
        ..file_setting(
            "setting.user_file",
            &[3],
            DefaultOrigin::Standard(
                "the folder of configuration of the user each system defines (Application \
                 Support on macOS, the known folder APPDATA on Windows, XDG_CONFIG_HOME of \
                 the XDG Base Directory specification on Linux)",
            ),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::Project, Source::User, Source::Session]),
        writer: Writer::Player,
        ..file_setting(
            "setting.user_save_delay_ms",
            &[4],
            DefaultOrigin::ToMeasure("bench/reglages, scenario burst"),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::Project]),
        ..file_setting(
            "setting.unreadable_user_file_suffix",
            &[5],
            DefaultOrigin::Reasoning(
                "the name of a file set aside says why: never read again, never removed",
            ),
        )
    },
    SettingDecl {
        sources: SourceSet::of(&[Source::Project, Source::User, Source::Session]),
        writer: Writer::Player,
        ..file_setting(
            "setting.list_page_size",
            &[6],
            DefaultOrigin::Reasoning(
                "a page an agent reads in one call without filling its context",
            ),
        )
    },
    SettingDecl {
        takes_effect: HOST_RELOAD,
        ..file_setting(
            "setting.facts_override",
            &[7],
            DefaultOrigin::Reasoning("the facts are read on the machine unless a file is given"),
        )
    },
    SettingDecl {
        takes_effect: HOST_RELOAD,
        ..file_setting(
            "setting.queue_capacity",
            &[8],
            DefaultOrigin::ToMeasure("bench/reglages, scenario burst"),
        )
    },
    SettingDecl {
        takes_effect: FILES_RELOAD,
        ..file_setting(
            "setting.file_max_depth",
            &[9],
            DefaultOrigin::Standard(
                "the depth serde_json accepts by default, 128, with which the commands read \
                 their arguments",
            ),
        )
    },
    SettingDecl {
        takes_effect: FILES_RELOAD,
        ..file_setting(
            "setting.file_max_bytes",
            &[10],
            DefaultOrigin::Reasoning(
                "a file of the player holds some hundreds of settings, tens of kibibytes; 16 MiB \
                 is past any file of settings and keeps a task from parsing without end",
            ),
        )
    },
];

/// The declaration of the settings of the files.
pub static FILE_SET: SettingSetDecl = SettingSetDecl {
    domain: "setting",
    type_name: "setting.file_settings",
    group: GroupName::None,
    settings: FILE_SETTINGS,
    new_default: new_file_settings,
    check: None,
};

// ----- the user profiles -------------------------------------------------------------------

/// The settings of a user profile itself.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct UserSettings {
    /// `setting.user.follow_platform`: whether the settings of the profile that read the
    /// facts of the platform follow them while nothing is posed for them.
    pub follow_platform: bool,
}

const USER_FIELDS: &[FieldDesc] =
    &[
        FieldDesc::of::<bool>("follow_platform").with_texts(&FieldTexts::documented(
            "Whether the accessibility settings of a profile follow the platform while the \
         person has chosen nothing. Off, they are written into the profile when it is made, \
         then stay as they are; turned off by the person, the values of the moment are kept.",
        )),
    ];

impl Reflected for UserSettings {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        "setting.user_settings",
        1,
        USER_FIELDS,
        Some(boxed_default::<UserSettings>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for UserSettings {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        (index == 0).then_some(&self.follow_platform as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        (index == 0).then_some(&mut self.follow_platform as &mut dyn Reflect)
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

impl SettingSetValue for UserSettings {
    fn decl(&self) -> &'static SettingSetDecl {
        &USER_SET
    }

    fn read(&self, field: FieldIndex) -> SettingValue {
        match field.0 {
            0 => self.follow_platform.to_value(),
            _ => SettingValue::Empty,
        }
    }

    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            0 => self.follow_platform.assign(value),
            _ => Err(KindMismatch),
        }
    }

    fn swap(&mut self, field: FieldIndex, value: &mut SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            0 => self.follow_platform.swap_value(value),
            _ => Err(KindMismatch),
        }
    }

    fn clone_set(&self) -> Box<dyn SettingSetValue> {
        Box::new(self.clone())
    }
}

fn new_user_settings(_context: &DefaultContext) -> Box<dyn SettingSetValue> {
    Box::new(UserSettings::default())
}

const USER_SETTINGS: &[SettingDecl] = &[SettingDecl {
    sources: SourceSet::of(&[Source::Platform, Source::User, Source::Session]),
    writer: Writer::Player,
    scope: Scope::User,
    ..file_setting(
        "setting.user.follow_platform",
        &[0],
        DefaultOrigin::Reasoning(
            "a value of accessibility that changes alone during a game surprises: the platform \
             gives the starting values, then the person decides",
        ),
    )
}];

/// The declaration of the settings of a user profile.
pub static USER_SET: SettingSetDecl = SettingSetDecl {
    domain: "setting.user",
    type_name: "setting.user_settings",
    group: GroupName::None,
    settings: USER_SETTINGS,
    new_default: new_user_settings,
    check: None,
};

/// The declaration of `setting.user.follow_platform`, by which the registry knows it without
/// a name.
pub(crate) fn follow_platform_decl() -> &'static SettingDecl {
    // Through the static, the address the registry holds: two uses of a `const` slice are not
    // promised the same address.
    &USER_SET.settings[0]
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

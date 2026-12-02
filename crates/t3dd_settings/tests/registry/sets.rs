//! Sets of settings declared by hand, as the derivation would write them: their reflection,
//! their `match` by rank, their static declarations. They cover every scope, a selector of
//! each kind, a derived default on facts and on a setting, a check of combination.

use t3dd_base::{ColorSpace, NameKey, Rate};
use t3dd_collections::{NameId, intern};
use t3dd_reflect::{FieldDesc, NumericRange, Unit};
use t3dd_settings::{
    CombinationError, DefaultOrigin, DefaultRule, FactView, FieldIndex, GroupName, MachineRule,
    OnlyIn, ReloadTarget, Scope, Selects, SettingDecl, SettingSetDecl, SettingSetValue,
    SettingValue, Source, SourceSet, TakesEffect, Writer,
};

/// Implements the reflection and the set of a structure of settings: each rank reaches its
/// field by a `match`, as the derivation writes it. Its paths are whole, so any module of the
/// tests may call it.
macro_rules! settings_set {
    ($ty:ident, $decl:ident, $name:literal, $fields:ident, [$($rank:literal => $field:ident),* $(,)?]) => {
        impl ::t3dd_reflect::Reflected for $ty {
            const VALUE_KIND: ::t3dd_reflect::ValueKind = ::t3dd_reflect::ValueKind::Composite;
            const TYPE_DESC: &'static ::t3dd_reflect::TypeDesc = &::t3dd_reflect::TypeDesc::structure(
                $name,
                1,
                $fields,
                Some(::t3dd_reflect::boxed_default::<$ty>),
            );

            fn starting() -> Option<Self> {
                Some(Self::default())
            }
        }

        impl ::t3dd_reflect::Reflect for $ty {
            fn type_desc(&self) -> &'static ::t3dd_reflect::TypeDesc {
                <Self as ::t3dd_reflect::Reflected>::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn ::t3dd_reflect::Reflect> {
                match index {
                    $($rank => Some(&self.$field),)*
                    _ => None,
                }
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn ::t3dd_reflect::Reflect> {
                match index {
                    $($rank => Some(&mut self.$field),)*
                    _ => None,
                }
            }

            fn set_from(
                &mut self,
                other: &dyn ::t3dd_reflect::Reflect,
            ) -> Result<(), ::t3dd_reflect::ReflectError> {
                ::t3dd_reflect::copy_value(self, other)
            }

            fn visit(&self, visitor: &mut dyn ::t3dd_reflect::ValueVisitor) {
                ::t3dd_reflect::visit_composite(self, visitor);
            }
        }

        impl ::t3dd_settings::SettingSetValue for $ty {
            fn decl(&self) -> &'static ::t3dd_settings::SettingSetDecl {
                &$decl
            }

            fn read(&self, field: ::t3dd_settings::FieldIndex) -> ::t3dd_settings::SettingValue {
                match field.0 {
                    $($rank => ::t3dd_settings::SettingType::to_value(&self.$field),)*
                    _ => ::t3dd_settings::SettingValue::Empty,
                }
            }

            fn write(
                &mut self,
                field: ::t3dd_settings::FieldIndex,
                value: &::t3dd_settings::SettingValue,
            ) -> Result<(), ::t3dd_settings::KindMismatch> {
                match field.0 {
                    $($rank => ::t3dd_settings::SettingType::assign(&mut self.$field, value),)*
                    _ => Err(::t3dd_settings::KindMismatch),
                }
            }

            fn swap(
                &mut self,
                field: ::t3dd_settings::FieldIndex,
                value: &mut ::t3dd_settings::SettingValue,
            ) -> Result<(), ::t3dd_settings::KindMismatch> {
                match field.0 {
                    $($rank => ::t3dd_settings::SettingType::swap_value(&mut self.$field, value),)*
                    _ => Err(::t3dd_settings::KindMismatch),
                }
            }

            fn clone_set(&self) -> Box<dyn ::t3dd_settings::SettingSetValue> {
                Box::new(self.clone())
            }
        }
    };
}

pub(crate) use settings_set;

/// A setting with every default of the tests: fixed, `machine = none`, global, written by
/// the player in every source but the scene.
pub const fn base(name: &'static str, path: &'static [u32]) -> SettingDecl {
    SettingDecl {
        name,
        path,
        default: DefaultRule::Fixed,
        machine: MachineRule::None,
        origin: DefaultOrigin::Reasoning("a value of the tests"),
        sources: SourceSet::of(&[
            Source::Project,
            Source::Platform,
            Source::User,
            Source::Session,
        ]),
        writer: Writer::Player,
        scope: Scope::Global,
        simulation: false,
        admin: false,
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

/// The interned name `text`.
pub fn name(text: &str) -> NameId {
    match intern(text) {
        Ok(id) => id,
        Err(error) => panic!("the name {text} interns: {error:?}"),
    }
}

/// The key `text`.
pub fn key(text: &str) -> NameKey {
    match NameKey::new(text) {
        Ok(key) => key,
        Err(error) => panic!("the key {text} is valid: {error:?}"),
    }
}

/// Bytes in a mebibyte.
const MIB: u64 = 1 << 20;

// ----- shadow: a group of render levels, a derived default, a value per world ----------

/// The settings of shadows.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowSettings {
    pub atlas_size: u32,
    pub cascades: u8,
    pub softness: f32,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        Self {
            atlas_size: 2_048,
            cascades: 4,
            softness: 0.5,
        }
    }
}

/// The edge of the atlas: one pixel per mebibyte the process may use, within its bounds;
/// 2048 when the machine does not say.
fn atlas_edge_rule(view: &FactView<'_>) -> SettingValue {
    let edge = view
        .unsigned("memory.allowed_bytes")
        .map_or(2_048, |bytes| (bytes / MIB).clamp(256, 16_384));
    SettingValue::Unsigned(edge)
}

const SHADOW_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<u32>("atlas_size")
        .with_range(NumericRange::Unsigned {
            min: 256,
            max: 16_384,
        })
        .with_unit(Unit::Pixel),
    FieldDesc::of::<u8>("cascades")
        .with_range(NumericRange::Unsigned { min: 1, max: 8 })
        .with_unit(Unit::Count("count(cascades)")),
    FieldDesc::of::<f32>("softness")
        .with_range(NumericRange::Float { min: 0.0, max: 1.0 })
        .with_unit(Unit::None),
];

pub static SHADOW_SET: SettingSetDecl = SettingSetDecl {
    domain: "shadow",
    type_name: "shadow.settings",
    group: GroupName::Named("shadow_budget"),
    settings: &[
        SettingDecl {
            default: DefaultRule::Derived {
                rule: atlas_edge_rule,
                reads: &["memory.allowed_bytes"],
            },
            machine: MachineRule::Unstated,
            origin: DefaultOrigin::Fact("memory.allowed_bytes"),
            takes_effect: TakesEffect::Reload {
                target: ReloadTarget::Module,
                reason: "the atlas is allocated when the module starts",
            },
            ..base("shadow.atlas_size", &[0])
        },
        SettingDecl {
            scope: Scope::Track,
            sources: SourceSet::of(&[
                Source::Project,
                Source::Platform,
                Source::Scene,
                Source::User,
                Source::Session,
            ]),
            ..base("shadow.cascades", &[1])
        },
        base("shadow.softness", &[2]),
    ],
    new_default: |_| Box::new(ShadowSettings::default()),
    check: None,
};

settings_set!(ShadowSettings, SHADOW_SET, "shadow.settings", SHADOW_FIELDS, [
    0 => atlas_size,
    1 => cascades,
    2 => softness,
]);

// ----- render: a global selector, a group selector, a free selector ---------------------

/// The selectors of the render levels.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelSettings {
    pub level: NameId,
    pub shadow_budget: NameId,
    pub demo: bool,
    pub bench: bool,
}

impl Default for LevelSettings {
    fn default() -> Self {
        Self {
            level: name("high"),
            shadow_budget: name("mid"),
            demo: false,
            bench: false,
        }
    }
}

const LEVEL_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<NameId>("level"),
    FieldDesc::of::<NameId>("shadow_budget"),
    FieldDesc::of::<bool>("demo"),
    FieldDesc::of::<bool>("bench"),
];

pub static LEVEL_SET: SettingSetDecl = SettingSetDecl {
    domain: "render",
    type_name: "render.levels",
    group: GroupName::None,
    settings: &[
        SettingDecl {
            selects: Some(Selects::Group("render_level")),
            ..base("render.level", &[0])
        },
        SettingDecl {
            selects: Some(Selects::Group("shadow_budget")),
            group: Some(GroupName::Named("render_level")),
            ..base("render.shadow_budget", &[1])
        },
        SettingDecl {
            selects: Some(Selects::Free("demo")),
            ..base("render.demo", &[2])
        },
        SettingDecl {
            selects: Some(Selects::Free("bench")),
            ..base("render.bench", &[3])
        },
    ],
    new_default: |_| Box::new(LevelSettings::default()),
    check: None,
};

settings_set!(LevelSettings, LEVEL_SET, "render.levels", LEVEL_FIELDS, [
    0 => level,
    1 => shadow_budget,
    2 => demo,
    3 => bench,
]);

// ----- frame: rates, a value per world and per output, a rule on a setting ---------------

/// The settings of the frame.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameSettings {
    pub rate_hz: Rate,
    pub time_scale: f64,
    pub catchup_span_ms: u32,
    pub max_ticks_per_job: u32,
    pub output_rate_hz: Option<Rate>,
    pub color_space: ColorSpace,
    pub max_per_second: u32,
    pub log_label: String,
}

impl Default for FrameSettings {
    fn default() -> Self {
        Self {
            rate_hz: Rate::new_const(120, 1),
            time_scale: 1.0,
            catchup_span_ms: 250,
            max_ticks_per_job: 30,
            output_rate_hz: None,
            color_space: ColorSpace::Srgb,
            max_per_second: 600,
            log_label: String::from("frame"),
        }
    }
}

/// The steps of a catch-up: its span times the rate of the world, at least one.
fn max_ticks_rule(view: &FactView<'_>) -> SettingValue {
    let span = view
        .setting("frame.catchup_span_ms")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or(250);
    let ticks = match view.setting("frame.sim.rate_hz") {
        Some(SettingValue::Rate(rate)) => {
            span * u64::from(rate.num()) / (u64::from(rate.den()) * 1_000)
        }
        _ => 1,
    };
    SettingValue::Unsigned(ticks.clamp(1, 4_096))
}

const FRAME_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<Rate>("rate_hz").with_unit(Unit::Hertz),
    FieldDesc::of::<f64>("time_scale")
        .with_range(NumericRange::Float {
            min: 0.0,
            max: 64.0,
        })
        .with_unit(Unit::Ratio),
    FieldDesc::of::<u32>("catchup_span_ms")
        .with_range(NumericRange::Unsigned {
            min: 1,
            max: 10_000,
        })
        .with_unit(Unit::Millisecond),
    FieldDesc::of::<u32>("max_ticks_per_job")
        .with_range(NumericRange::Unsigned { min: 1, max: 4_096 })
        .with_unit(Unit::Tick),
    FieldDesc::of::<Option<Rate>>("output_rate_hz").with_unit(Unit::Hertz),
    FieldDesc::of::<ColorSpace>("color_space"),
    FieldDesc::of::<u32>("max_per_second")
        .with_range(NumericRange::Unsigned {
            min: 1,
            max: 100_000,
        })
        .with_unit(Unit::Count("count(actions)")),
    FieldDesc::of::<String>("log_label").with_length(1, 32),
];

/// The sources of a setting per world, written by the author.
const WORLD_SOURCES: SourceSet = SourceSet::of(&[
    Source::Project,
    Source::Platform,
    Source::Scene,
    Source::Session,
]);

pub static FRAME_SET: SettingSetDecl = SettingSetDecl {
    domain: "frame",
    type_name: "frame.settings",
    group: GroupName::None,
    settings: &[
        SettingDecl {
            scope: Scope::Track,
            simulation: true,
            sources: WORLD_SOURCES,
            writer: Writer::Author,
            takes_effect: TakesEffect::Reload {
                target: ReloadTarget::Resource("track_clock"),
                reason: "the step duration changes only with a new anchor",
            },
            ..base("frame.sim.rate_hz", &[0])
        },
        SettingDecl {
            scope: Scope::Track,
            sources: WORLD_SOURCES,
            ..base("frame.time_scale", &[1])
        },
        base("frame.catchup_span_ms", &[2]),
        SettingDecl {
            default: DefaultRule::Derived {
                rule: max_ticks_rule,
                reads: &["frame.catchup_span_ms", "frame.sim.rate_hz"],
            },
            machine: MachineRule::None,
            scope: Scope::Track,
            simulation: true,
            sources: WORLD_SOURCES,
            writer: Writer::Author,
            ..base("frame.sim.max_ticks_per_job", &[3])
        },
        SettingDecl {
            scope: Scope::Output,
            ..base("frame.output.rate_hz", &[4])
        },
        base("frame.color_space", &[5]),
        SettingDecl {
            scope: Scope::Track,
            simulation: true,
            sources: WORLD_SOURCES,
            writer: Writer::Author,
            ..base("frame.play.max_per_second", &[6])
        },
        SettingDecl {
            takes_effect: TakesEffect::Reload {
                target: ReloadTarget::Host,
                reason: "read when the journal opens",
            },
            ..base("frame.log_label", &[7])
        },
    ],
    new_default: |_| Box::new(FrameSettings::default()),
    check: None,
};

settings_set!(FrameSettings, FRAME_SET, "frame.settings", FRAME_FIELDS, [
    0 => rate_hz,
    1 => time_scale,
    2 => catchup_span_ms,
    3 => max_ticks_per_job,
    4 => output_rate_hz,
    5 => color_space,
    6 => max_per_second,
    7 => log_label,
]);

// ----- task: a combination checked, a setting of the author, a rule per host ---------------

/// Two thresholds that must stay ordered.
#[derive(Clone, Debug, PartialEq)]
pub struct ThrottleSettings {
    pub slowdown_factor: f64,
    pub release_factor: f64,
    pub service_workers: u32,
}

impl Default for ThrottleSettings {
    fn default() -> Self {
        Self {
            slowdown_factor: 1.25,
            release_factor: 1.1,
            service_workers: 2,
        }
    }
}

/// The release threshold stays under the slowdown threshold.
fn throttle_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let slowdown = set.read(FieldIndex(0)).as_float();
    let release = set.read(FieldIndex(1)).as_float();
    match (slowdown, release) {
        (Some(slowdown), Some(release)) if release >= slowdown => Err(CombinationError {
            settings: &[
                "task.throttle.release_factor",
                "task.throttle.slowdown_factor",
            ],
            reason: "the release factor must stay under the slowdown factor",
        }),
        _ => Ok(()),
    }
}

const THROTTLE_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<f64>("slowdown_factor")
        .with_range(NumericRange::Float {
            min: 1.0,
            max: 50.0,
        })
        .with_unit(Unit::Ratio),
    FieldDesc::of::<f64>("release_factor")
        .with_range(NumericRange::Float {
            min: 1.0,
            max: 50.0,
        })
        .with_unit(Unit::Ratio),
    FieldDesc::of::<u32>("service_workers")
        .with_range(NumericRange::Unsigned { min: 1, max: 64 })
        .with_unit(Unit::Count("count(workers)")),
];

pub static THROTTLE_SET: SettingSetDecl = SettingSetDecl {
    domain: "task",
    type_name: "task.throttle",
    group: GroupName::None,
    settings: &[
        base("task.throttle.slowdown_factor", &[0]),
        base("task.throttle.release_factor", &[1]),
        SettingDecl {
            writer: Writer::Author,
            ..base("task.service_workers", &[2])
        },
    ],
    new_default: |_| Box::new(ThrottleSettings::default()),
    check: Some(throttle_valid),
};

settings_set!(ThrottleSettings, THROTTLE_SET, "task.throttle", THROTTLE_FIELDS, [
    0 => slowdown_factor,
    1 => release_factor,
    2 => service_workers,
]);

// ----- ui: the scope of the person, read from the platform at the creation of a profile ---

/// The accessibility of a person.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessSettings {
    pub text_scale: f64,
    pub high_contrast: bool,
}

impl Default for AccessSettings {
    fn default() -> Self {
        Self {
            text_scale: 1.0,
            high_contrast: false,
        }
    }
}

fn text_scale_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Float(view.float("platform.a11y.text_scale").unwrap_or(1.0))
}

fn high_contrast_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Bool(view.boolean("platform.a11y.high_contrast").unwrap_or(false))
}

const ACCESS_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<f64>("text_scale")
        .with_range(NumericRange::Float { min: 0.5, max: 4.0 })
        .with_unit(Unit::Ratio),
    FieldDesc::of::<bool>("high_contrast"),
];

pub static ACCESS_SET: SettingSetDecl = SettingSetDecl {
    domain: "ui_access",
    type_name: "ui_access.settings",
    group: GroupName::None,
    settings: &[
        SettingDecl {
            default: DefaultRule::Derived {
                rule: text_scale_rule,
                reads: &["platform.a11y.text_scale"],
            },
            machine: MachineRule::Unstated,
            origin: DefaultOrigin::Fact("platform.a11y.text_scale"),
            scope: Scope::User,
            ..base("ui_access.text_scale", &[0])
        },
        SettingDecl {
            default: DefaultRule::Derived {
                rule: high_contrast_rule,
                reads: &["platform.a11y.high_contrast"],
            },
            machine: MachineRule::Unstated,
            origin: DefaultOrigin::Fact("platform.a11y.high_contrast"),
            scope: Scope::User,
            ..base("ui_access.high_contrast", &[1])
        },
    ],
    new_default: |_| Box::new(AccessSettings::default()),
    check: None,
};

settings_set!(AccessSettings, ACCESS_SET, "ui_access.settings", ACCESS_FIELDS, [
    0 => text_scale,
    1 => high_contrast,
]);

// ----- audio: a block read from the device (the form of `docs/design/reglages.md` §3.18) --

/// The block of the sound device.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioSettings {
    pub start_frames: u32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self { start_frames: 512 }
    }
}

/// The smallest period the device declares when it stays under its default one, otherwise
/// the default one; 512 samples when the device says nothing.
fn audio_start_block(view: &FactView<'_>) -> SettingValue {
    let minimum = view.unsigned("audio.device.min_period_frames");
    let default = view.unsigned("audio.device.default_period_frames");
    let frames = match (minimum, default) {
        (Some(minimum), Some(default)) if minimum <= default => minimum,
        (_, Some(default)) => default,
        (Some(minimum), None) => minimum,
        (None, None) => 512,
    };
    SettingValue::Unsigned(frames)
}

const AUDIO_FIELDS: &[FieldDesc] = &[FieldDesc::of::<u32>("start_frames")
    .with_range(NumericRange::Unsigned {
        min: 16,
        max: 8_192,
    })
    .with_unit(Unit::Sample)];

pub static AUDIO_SET: SettingSetDecl = SettingSetDecl {
    domain: "audio",
    type_name: "audio.settings",
    group: GroupName::None,
    settings: &[SettingDecl {
        default: DefaultRule::Derived {
            rule: audio_start_block,
            reads: &[
                "audio.device.min_period_frames",
                "audio.device.default_period_frames",
            ],
        },
        machine: MachineRule::Unstated,
        origin: DefaultOrigin::Fact("audio.device.min_period_frames"),
        ..base("audio.block.start_frames", &[0])
    }],
    new_default: |_| Box::new(AudioSettings::default()),
    check: None,
};

settings_set!(AudioSettings, AUDIO_SET, "audio.settings", AUDIO_FIELDS, [
    0 => start_frames,
]);

/// Every test set, with its module.
pub const ALL_SETS: &[(&str, &SettingSetDecl)] = &[
    ("shadow", &SHADOW_SET),
    ("render", &LEVEL_SET),
    ("frame", &FRAME_SET),
    ("task", &THROTTLE_SET),
    ("ui_access", &ACCESS_SET),
    ("audio", &AUDIO_SET),
    ("kit", &crate::kit::KIT_SET),
];

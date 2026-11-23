//! The containers a set may hold: a setting per key, resolved key by key; the small vectors
//! of the maths; a list moved to a world without conversion. And a cycle between derived
//! defaults, refused with its own code.

use t3dd_base::{HostKind, HostProfile, ModuleName, TrackId};
use t3dd_math::{Vec3, Vec4};
use t3dd_reflect::{
    FieldDesc, NumericRange, Reflect, ReflectError, Reflected, TypeDesc, Unit, ValueKind,
    ValueVisitor, boxed_default, copy_value, visit_composite,
};
use t3dd_settings::{
    DefaultRule, FactView, FieldIndex, GroupName, KeyedSetting, KindMismatch, MachineRule,
    PublishTarget, SettingList, SettingSetDecl, SettingSetValue, SettingType, SettingValue,
    SettingsBuilder, SettingsError, SettingsPublisher, codes,
};

use crate::sets::{base, key as name_key};
use crate::{builder, file, freeze, key, run, set, value, write};

/// The set of keys of the kit's levels.
pub const KIT_CHANNELS: &str = "kit_channels";

/// The keys of [`KIT_CHANNELS`] the tests declare, in their order.
pub const KIT_KEYS: [&str; 2] = ["audio", "render"];

/// A set with a setting per key, two vectors and a list.
#[derive(Clone, Debug, PartialEq)]
pub struct KitSettings {
    pub levels: KeyedSetting<u8>,
    pub tint: Vec3,
    pub gain: Vec4,
    pub steps: SettingList<u32>,
}

impl Default for KitSettings {
    fn default() -> Self {
        Self {
            levels: KeyedSetting::new(2),
            tint: Vec3::new(1.0, 0.5, 0.25),
            gain: Vec4::new(1.0, 1.0, 1.0, 1.0),
            steps: SettingList::of(&[1, 2, 4]),
        }
    }
}

const KIT_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<KeyedSetting<u8>>("levels")
        .with_range(NumericRange::Unsigned { min: 0, max: 5 })
        .with_unit(Unit::None),
    FieldDesc::of::<Vec3>("tint").with_unit(Unit::None),
    FieldDesc::of::<Vec4>("gain").with_unit(Unit::None),
    FieldDesc::of::<SettingList<u32>>("steps")
        .with_range(NumericRange::Unsigned { min: 1, max: 64 })
        .with_length(0, 8)
        .with_unit(Unit::Tick),
];

pub static KIT_SET: SettingSetDecl = SettingSetDecl {
    domain: "kit",
    type_name: "kit.settings",
    group: GroupName::None,
    settings: &[
        t3dd_settings::SettingDecl {
            keys: Some(KIT_CHANNELS),
            ..base("kit.level.*", &[0])
        },
        base("kit.tint", &[1]),
        base("kit.gain", &[2]),
        t3dd_settings::SettingDecl {
            scope: t3dd_settings::Scope::Track,
            ..base("kit.steps", &[3])
        },
    ],
    new_default: |_| Box::new(KitSettings::default()),
    check: None,
};

impl Reflected for KitSettings {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        "kit.settings",
        1,
        KIT_FIELDS,
        Some(boxed_default::<KitSettings>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for KitSettings {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match index {
            0 => Some(&self.levels),
            1 => Some(&self.tint),
            2 => Some(&self.gain),
            3 => Some(&self.steps),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.levels),
            1 => Some(&mut self.tint),
            2 => Some(&mut self.gain),
            3 => Some(&mut self.steps),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

impl SettingSetValue for KitSettings {
    fn decl(&self) -> &'static SettingSetDecl {
        &KIT_SET
    }

    fn read(&self, field: FieldIndex) -> SettingValue {
        match field.0 {
            1 => self.tint.to_value(),
            2 => self.gain.to_value(),
            3 => self.steps.to_value(),
            _ => SettingValue::Empty,
        }
    }

    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            1 => self.tint.assign(value),
            2 => self.gain.assign(value),
            3 => self.steps.assign(value),
            _ => Err(KindMismatch),
        }
    }

    fn swap(&mut self, field: FieldIndex, value: &mut SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            1 => self.tint.swap_value(value),
            2 => self.gain.swap_value(value),
            3 => self.steps.swap_value(value),
            _ => Err(KindMismatch),
        }
    }

    fn clone_set(&self) -> Box<dyn SettingSetValue> {
        Box::new(self.clone())
    }

    fn read_keyed(&self, field: FieldIndex, key: usize) -> SettingValue {
        match field.0 {
            0 => self.levels.read(key),
            _ => SettingValue::Empty,
        }
    }

    fn write_keyed(
        &mut self,
        field: FieldIndex,
        key: usize,
        value: &SettingValue,
    ) -> Result<(), KindMismatch> {
        match field.0 {
            0 => self.levels.write(key, value),
            _ => Err(KindMismatch),
        }
    }
}

#[test]
fn vectors_and_lists_round_trip() {
    let tint = Vec3::new(0.25, -1.5, 8.0);
    assert_eq!(
        tint.to_value(),
        SettingValue::Vector([0.25, -1.5, 8.0, 0.0])
    );
    assert_eq!(Vec3::from_value(&tint.to_value()), Ok(tint));
    let gain = Vec4::new(1.0, 2.0, 3.0, 4.0);
    assert_eq!(Vec4::from_value(&gain.to_value()), Ok(gain));
    assert_eq!(
        Vec3::from_value(&SettingValue::Vector([f32::INFINITY, 0.0, 0.0, 0.0])),
        Err(KindMismatch)
    );
    assert_eq!(
        Vec3::from_value(&SettingValue::Float(1.0)),
        Err(KindMismatch)
    );
    let steps = SettingList::<u32>::of(&[3, 5]);
    assert_eq!(SettingList::<u32>::from_value(&steps.to_value()), Ok(steps));
    let keyed = {
        let mut keyed = KeyedSetting::new(1_u8);
        assert_eq!(keyed.write(1, &SettingValue::Unsigned(4)), Ok(()));
        keyed
    };
    assert_eq!(keyed.read(0), SettingValue::Unsigned(1));
    assert_eq!(keyed.read(1), SettingValue::Unsigned(4));
    assert_eq!(
        SettingValue::Vector([1.0, 2.0, 3.0, 0.0]).to_string(),
        "[1.0, 2.0, 3.0, 0.0]"
    );
}

#[test]
fn a_setting_per_key_resolves_key_by_key() {
    let mut builder = builder(HostProfile::Development);
    let parsed = file(
        builder.decl_index(),
        t3dd_settings::FileLayer::Project,
        "project.settings",
        &[("kit.level.render", SettingValue::Unsigned(4))],
    );
    builder.add_source_file(parsed);
    let mut registry = freeze(builder);
    // One setting per key, named with its key.
    assert_eq!(
        registry.name(key(&registry, "kit.level.audio")),
        "kit.level.audio"
    );
    assert_eq!(
        value(&registry, "kit.level.audio"),
        SettingValue::Unsigned(2)
    );
    assert_eq!(
        value(&registry, "kit.level.render"),
        SettingValue::Unsigned(4)
    );
    assert!(matches!(
        registry.decl_index().lookup("kit.level.other"),
        t3dd_settings::Lookup::Unknown
    ));
    // A write of one key leaves the other; its bounds are those of the field.
    assert!(write(&mut registry, "kit.level.audio", SettingValue::Unsigned(5)).is_ok());
    assert_eq!(
        value(&registry, "kit.level.audio"),
        SettingValue::Unsigned(5)
    );
    assert_eq!(
        value(&registry, "kit.level.render"),
        SettingValue::Unsigned(4)
    );
    assert!(write(&mut registry, "kit.level.render", SettingValue::Unsigned(6)).is_err());
    assert!(write(&mut registry, "kit.level.render", SettingValue::Float(1.0)).is_err());
    // A world reads every key of its copy.
    let world = registry.track_born(TrackId::from_raw(0), None, None);
    let Some(copy) = world.get(&KIT_SET) else {
        panic!("a copy of the kit");
    };
    assert_eq!(copy.read_keyed(FieldIndex(0), 0), SettingValue::Unsigned(5));
    assert_eq!(copy.read_keyed(FieldIndex(0), 1), SettingValue::Unsigned(4));
    // A change of one key reaches the world.
    let (_, version, _) = run(
        &mut registry,
        vec![set("kit.level.render", SettingValue::Unsigned(1))],
        0,
    );
    let Some(mut version) = version else {
        panic!("a change is published");
    };
    let mut world = world;
    let Some(mut delta) = version.take_delta(PublishTarget::Track(TrackId::from_raw(0))) else {
        panic!("the world has a buffer");
    };
    world.apply_delta(&mut delta);
    let Some(copy) = world.get(&KIT_SET) else {
        panic!("a copy of the kit");
    };
    assert_eq!(copy.read_keyed(FieldIndex(0), 0), SettingValue::Unsigned(5));
    assert_eq!(copy.read_keyed(FieldIndex(0), 1), SettingValue::Unsigned(1));
}

#[test]
fn vectors_and_lists_are_written_without_conversion() {
    let mut registry = freeze(builder(HostProfile::Development));
    let tint = SettingValue::Vector([0.0, 0.5, 1.0, 0.0]);
    assert!(write(&mut registry, "kit.tint", tint.clone()).is_ok());
    assert_eq!(value(&registry, "kit.tint"), tint);
    // A vector of three lanes refuses a fourth, and a float is no vector.
    assert!(
        write(
            &mut registry,
            "kit.tint",
            SettingValue::Vector([0.0, 0.0, 0.0, 1.0])
        )
        .is_err()
    );
    assert!(write(&mut registry, "kit.gain", SettingValue::Float(1.0)).is_err());
    let steps = SettingValue::List(Box::new([SettingValue::Unsigned(8)]));
    assert!(write(&mut registry, "kit.steps", steps.clone()).is_ok());
    assert_eq!(value(&registry, "kit.steps"), steps);
    let past = SettingValue::List(Box::new([SettingValue::Unsigned(65)]));
    assert!(write(&mut registry, "kit.steps", past).is_err());
}

#[test]
fn a_setting_per_key_needs_its_keys() {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    assert!(matches!(
        builder.add_set(ModuleName("kit"), &KIT_SET),
        Err(SettingsError::UnknownKeySet("kit.level.*"))
    ));
    builder.declare_keys(KIT_CHANNELS, &[name_key("audio")]);
    assert!(builder.add_set(ModuleName("kit"), &KIT_SET).is_ok());
}

// ----- a cycle between two derived defaults, without a derived fact ----------------------

/// Twice the other loop setting.
fn twice_b(view: &FactView<'_>) -> SettingValue {
    SettingValue::Float(
        view.setting("loop.b")
            .and_then(SettingValue::as_float)
            .unwrap_or(1.0)
            * 2.0,
    )
}

/// Half the other loop setting.
fn half_a(view: &FactView<'_>) -> SettingValue {
    SettingValue::Float(
        view.setting("loop.a")
            .and_then(SettingValue::as_float)
            .unwrap_or(1.0)
            / 2.0,
    )
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct LoopSettings {
    pub a: f64,
    pub b: f64,
}

const LOOP_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<f64>("a").with_unit(Unit::Ratio),
    FieldDesc::of::<f64>("b").with_unit(Unit::Ratio),
];

static LOOP_SET: SettingSetDecl = SettingSetDecl {
    domain: "loop",
    type_name: "loop.settings",
    group: GroupName::None,
    settings: &[
        t3dd_settings::SettingDecl {
            default: DefaultRule::Derived {
                rule: twice_b,
                reads: &["loop.b"],
            },
            machine: MachineRule::Unstated,
            ..base("loop.a", &[0])
        },
        t3dd_settings::SettingDecl {
            default: DefaultRule::Derived {
                rule: half_a,
                reads: &["loop.a"],
            },
            machine: MachineRule::Unstated,
            ..base("loop.b", &[1])
        },
    ],
    new_default: |_| Box::new(LoopSettings::default()),
    check: None,
};

impl Reflected for LoopSettings {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        "loop.settings",
        1,
        LOOP_FIELDS,
        Some(boxed_default::<LoopSettings>),
    );
}

impl Reflect for LoopSettings {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match index {
            0 => Some(&self.a),
            1 => Some(&self.b),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.a),
            1 => Some(&mut self.b),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

impl SettingSetValue for LoopSettings {
    fn decl(&self) -> &'static SettingSetDecl {
        &LOOP_SET
    }

    fn read(&self, field: FieldIndex) -> SettingValue {
        match field.0 {
            0 => self.a.to_value(),
            1 => self.b.to_value(),
            _ => SettingValue::Empty,
        }
    }

    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            0 => self.a.assign(value),
            1 => self.b.assign(value),
            _ => Err(KindMismatch),
        }
    }

    fn swap(&mut self, field: FieldIndex, value: &mut SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            0 => self.a.swap_value(value),
            1 => self.b.swap_value(value),
            _ => Err(KindMismatch),
        }
    }

    fn clone_set(&self) -> Box<dyn SettingSetValue> {
        Box::new(self.clone())
    }
}

#[test]
fn a_cycle_of_defaults_has_its_own_code() {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    assert!(builder.add_set(ModuleName("loop"), &LOOP_SET).is_ok());
    let Err(error) = builder.freeze() else {
        panic!("a cycle of defaults is refused");
    };
    let SettingsError::DefaultCycle(names) = &error else {
        panic!("a cycle of defaults, not {error}");
    };
    assert!(
        names.contains(&"loop.a") && names.contains(&"loop.b"),
        "{names:?}"
    );
    assert_eq!(error.code(), Some(codes::DEFAULT_CYCLE));
    assert_ne!(codes::DEFAULT_CYCLE, codes::FACT_CYCLE);
}

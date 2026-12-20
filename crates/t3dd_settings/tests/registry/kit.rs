//! The containers a set may hold: a setting per key, resolved key by key; the small vectors
//! of the maths; a list moved to a world without conversion. And a cycle between derived
//! defaults, refused with its own code.

use t3dd_base::{ColorSpace, HostKind, HostProfile, ModuleName, TrackId};
use t3dd_math::{Vec3, Vec4};
use t3dd_reflect::{
    FieldDesc, NumericRange, Reflect, ReflectError, Reflected, TypeDesc, Unit, ValueKind,
    ValueVisitor, boxed_default, copy_value, visit_composite,
};
use t3dd_settings::{
    DefaultRule, FactView, FieldIndex, GroupName, KeyedSetting, KindMismatch, MachineRule,
    SettingList, SettingSetDecl, SettingSetValue, SettingType, SettingValue, SettingsBuilder,
    SettingsError, SettingsPublisher, codes,
};

use crate::sets::base;
use crate::{builder, file, freeze, key, main_delta, run, set, value, write};
use t3dd_base::test_support::name_key;
use t3dd_settings::test_support::frees_counted;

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
    pub loudest: u8,
    pub label: String,
    pub note: Option<String>,
    pub title: String,
    pub space: Option<ColorSpace>,
}

/// The loudest of the levels of the kit: a rule that reads a family of settings.
fn loudest_rule(view: &FactView<'_>) -> SettingValue {
    // Names written out: a rule runs in the settings task, which frees nothing.
    let loudest = ["kit.level.audio", "kit.level.render"]
        .iter()
        .filter_map(|name| view.setting(name))
        .filter_map(SettingValue::as_unsigned)
        .max()
        .unwrap_or_default();
    SettingValue::Unsigned(loudest)
}

impl Default for KitSettings {
    fn default() -> Self {
        Self {
            levels: KeyedSetting::new(2),
            tint: Vec3::new(1.0, 0.5, 0.25),
            gain: Vec4::new(1.0, 1.0, 1.0, 1.0),
            steps: SettingList::of(&[1, 2, 4]),
            loudest: 0,
            label: String::from("kit"),
            note: None,
            title: String::from("kit"),
            space: None,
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
    FieldDesc::of::<u8>("loudest")
        .with_range(NumericRange::Unsigned { min: 0, max: 5 })
        .with_unit(Unit::None),
    FieldDesc::of::<String>("label").with_length(1, 32),
    FieldDesc::of::<Option<String>>("note").with_length(1, 32),
    FieldDesc::of::<String>("title").with_length(1, 32),
    FieldDesc::of::<Option<ColorSpace>>("space"),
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
        t3dd_settings::SettingDecl {
            renamed_from: &["kit.tone"],
            ..base("kit.tint", &[1])
        },
        base("kit.gain", &[2]),
        t3dd_settings::SettingDecl {
            scope: t3dd_settings::Scope::Track,
            ..base("kit.steps", &[3])
        },
        t3dd_settings::SettingDecl {
            default: DefaultRule::Derived {
                rule: loudest_rule,
                reads: &["kit.level.*"],
            },
            ..base("kit.level.max", &[4])
        },
        base("kit.label", &[5]),
        base("kit.note", &[6]),
        base("kit.title", &[7]),
        base("kit.space", &[8]),
    ],
    new_default: |_| Box::new(KitSettings::default()),
    check: None,
    outweighs: None,
};

impl Reflected for KitSettings {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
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
            4 => Some(&self.loudest),
            5 => Some(&self.label),
            6 => Some(&self.note),
            7 => Some(&self.title),
            8 => Some(&self.space),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.levels),
            1 => Some(&mut self.tint),
            2 => Some(&mut self.gain),
            3 => Some(&mut self.steps),
            4 => Some(&mut self.loudest),
            5 => Some(&mut self.label),
            6 => Some(&mut self.note),
            7 => Some(&mut self.title),
            8 => Some(&mut self.space),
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
            4 => self.loudest.to_value(),
            5 => self.label.to_value(),
            6 => self.note.to_value(),
            7 => self.title.to_value(),
            8 => self.space.to_value(),
            _ => SettingValue::Empty,
        }
    }

    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            1 => self.tint.assign(value),
            2 => self.gain.assign(value),
            3 => self.steps.assign(value),
            4 => self.loudest.assign(value),
            5 => self.label.assign(value),
            6 => self.note.assign(value),
            7 => self.title.assign(value),
            8 => self.space.assign(value),
            _ => Err(KindMismatch),
        }
    }

    fn swap(&mut self, field: FieldIndex, value: &mut SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            1 => self.tint.swap_value(value),
            2 => self.gain.swap_value(value),
            3 => self.steps.swap_value(value),
            4 => self.loudest.swap_value(value),
            5 => self.label.swap_value(value),
            6 => self.note.swap_value(value),
            7 => self.title.swap_value(value),
            8 => self.space.swap_value(value),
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
    let mut world = registry.track_born(TrackId::MAIN, None, None);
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
    let mut delta = main_delta(version);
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
    builder.declare_keys(KIT_CHANNELS, &[name_key("audio").into()]);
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
    pub c: f64,
}

const LOOP_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<f64>("a").with_unit(Unit::Ratio),
    FieldDesc::of::<f64>("b").with_unit(Unit::Ratio),
    FieldDesc::of::<f64>("c").with_unit(Unit::Ratio),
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
        // Reads the cycle without being in it.
        t3dd_settings::SettingDecl {
            default: DefaultRule::Derived {
                rule: half_a,
                reads: &["loop.a"],
            },
            machine: MachineRule::Unstated,
            ..base("loop.c", &[2])
        },
    ],
    new_default: |_| Box::new(LoopSettings::default()),
    check: None,
    outweighs: None,
};

crate::sets::settings_set!(LoopSettings, LOOP_SET, "loop.settings", LOOP_FIELDS, [
    0 => a,
    1 => b,
    2 => c,
]);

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
    // The cycle is named, and only it: `loop.c` reads it without being in it.
    let mut named = names.clone();
    named.sort_unstable();
    assert_eq!(named, ["loop.a", "loop.b"], "{names:?}");
    assert!(error.to_string().contains("loop.a"));
    assert_eq!(error.code(), Some(codes::DEFAULT_CYCLE));
    assert_ne!(codes::DEFAULT_CYCLE, codes::FACT_CYCLE);
}

#[test]
fn a_rule_that_reads_a_family_follows_each_member() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert_eq!(value(&registry, "kit.level.max"), SettingValue::Unsigned(2));
    assert!(write(&mut registry, "kit.level.render", SettingValue::Unsigned(5)).is_ok());
    assert_eq!(value(&registry, "kit.level.max"), SettingValue::Unsigned(5));
    assert!(write(&mut registry, "kit.level.render", SettingValue::Unsigned(1)).is_ok());
    assert_eq!(value(&registry, "kit.level.max"), SettingValue::Unsigned(2));
}

#[test]
fn a_setting_near_by_two_names_is_proposed_once() {
    let registry = freeze(builder(HostProfile::Development));
    // `kit.tine` is one letter from `kit.tint` and from its former name `kit.tone`.
    let suggestions = registry.decl_index().suggest("kit.tine", 8, 2);
    let tint = key(&registry, "kit.tint");
    assert_eq!(suggestions.iter().filter(|held| *held == tint).count(), 1);
}

#[test]
fn an_optional_color_space_a_project_names_is_written_and_applied() {
    let mut registry = freeze(builder(HostProfile::Development));
    let mut world = registry.track_born(TrackId::MAIN, None, None);
    let named = |text: &str| ColorSpace::Named(name_key(text)).to_value();
    let studio = named("studio");
    assert!(write(&mut registry, "kit.space", studio.clone()).is_ok());
    assert_eq!(value(&registry, "kit.space"), studio);
    let (_, version, _) = run(&mut registry, vec![set("kit.space", named("stage"))], 0);
    assert_eq!(value(&registry, "kit.space"), named("stage"));
    let mut delta = main_delta(version);
    // The first buffer (the studio) was never applied: this one carries the stage. Step 1c
    // frees nothing.
    let counted = allocation_counter::measure(|| world.apply_delta(&mut delta));
    let freed = frees_counted(counted.count_total, counted.count_current);
    assert_eq!(freed, 0);
    let Some(copy) = world.get(&KIT_SET) else {
        panic!("a copy of the kit");
    };
    assert_eq!(copy.read(FieldIndex(8)), named("stage"));
    // Present to empty: nothing is freed either.
    let (_, version, _) = run(
        &mut registry,
        vec![set("kit.space", SettingValue::Empty)],
        0,
    );
    let mut delta = main_delta(version);
    let counted = allocation_counter::measure(|| world.apply_delta(&mut delta));
    assert_eq!((counted.count_total, counted.count_current), (0, 0));
}

#[test]
fn a_family_read_by_one_of_its_members_is_no_cycle() {
    // `kit.level.max` reads `kit.level.*`, of which it is a member: the freeze holds.
    let registry = freeze(builder(HostProfile::Development));
    assert_eq!(value(&registry, "kit.level.max"), SettingValue::Unsigned(2));
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct BoundSettings {
    pub low: i32,
    pub odd: f64,
}

/// Bounds written by hand that hold no value: the least above the greatest, and a bound that
/// is not a number. The derivation never writes them; a declaration by hand can.
const BOUND_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<i32>("low")
        .with_range(NumericRange::Signed { min: 5, max: 1 })
        .with_unit(Unit::None),
    FieldDesc::of::<f64>("odd")
        .with_range(NumericRange::Float {
            min: f64::NAN,
            max: 1.0,
        })
        .with_unit(Unit::Ratio),
];

static BOUND_LOW_SET: SettingSetDecl = SettingSetDecl {
    domain: "bound",
    type_name: "bound.settings",
    group: GroupName::None,
    settings: &[base("bound.low", &[0])],
    new_default: |_| Box::new(BoundSettings::default()),
    check: None,
    outweighs: None,
};

static BOUND_ODD_SET: SettingSetDecl = SettingSetDecl {
    domain: "bound",
    type_name: "bound.settings",
    group: GroupName::None,
    settings: &[base("bound.odd", &[1])],
    new_default: |_| Box::new(BoundSettings::default()),
    check: None,
    outweighs: None,
};

crate::sets::settings_set!(BoundSettings, BOUND_LOW_SET, "bound.settings", BOUND_FIELDS, [
    0 => low,
    1 => odd,
]);

#[test]
fn bounds_that_hold_no_value_are_refused_at_the_freeze() {
    for (set, name) in [(&BOUND_LOW_SET, "bound.low"), (&BOUND_ODD_SET, "bound.odd")] {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(builder.add_set(ModuleName("bound"), set).is_ok());
        // Without the check, the clamp of the first resolution panics.
        let Err(error) = builder.freeze() else {
            panic!("`{name}` has bounds that hold no value");
        };
        assert_eq!(error, SettingsError::BadBounds(name), "{error}");
        assert!(error.to_string().contains(name));
    }
}

#[test]
fn the_value_of_a_key_takes_the_form_of_its_field() {
    let mut registry = freeze(builder(HostProfile::Development));
    // A signed number for an unsigned key: kept as the field gives it back.
    assert!(write(&mut registry, "kit.level.audio", SettingValue::Signed(3)).is_ok());
    assert_eq!(
        value(&registry, "kit.level.audio"),
        SettingValue::Unsigned(3)
    );
    // The same number written unsigned changes nothing: no version.
    let (_, version, _) = run(
        &mut registry,
        vec![set("kit.level.audio", SettingValue::Unsigned(3))],
        0,
    );
    assert!(version.is_none(), "the same value makes no version");
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct FormSettings {
    pub steps: SettingList<u32>,
    pub ratio: f32,
}

/// Items of an unsigned list given signed.
fn signed_steps(_: &FactView<'_>) -> SettingValue {
    SettingValue::List(Box::new([SettingValue::Signed(1), SettingValue::Signed(2)]))
}

/// A whole number for a float, above its bound.
fn whole_ratio(_: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(3)
}

const FORM_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<SettingList<u32>>("steps").with_unit(Unit::None),
    FieldDesc::of::<f32>("ratio")
        .with_range(NumericRange::Float { min: 0.0, max: 2.0 })
        .with_unit(Unit::Ratio),
];

static FORM_SET: SettingSetDecl = SettingSetDecl {
    domain: "form",
    type_name: "form.settings",
    group: GroupName::None,
    settings: &[
        t3dd_settings::SettingDecl {
            default: DefaultRule::Derived {
                rule: signed_steps,
                reads: &[],
            },
            machine: MachineRule::Unstated,
            ..base("form.steps", &[0])
        },
        t3dd_settings::SettingDecl {
            default: DefaultRule::Derived {
                rule: whole_ratio,
                reads: &[],
            },
            machine: MachineRule::Unstated,
            ..base("form.ratio", &[1])
        },
    ],
    new_default: |_| Box::new(FormSettings::default()),
    check: None,
    outweighs: None,
};

crate::sets::settings_set!(FormSettings, FORM_SET, "form.settings", FORM_FIELDS, [
    0 => steps,
    1 => ratio,
]);

#[test]
fn a_derived_default_takes_the_form_of_its_field() {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    assert!(builder.add_set(ModuleName("form"), &FORM_SET).is_ok());
    let registry = freeze(builder);
    assert_eq!(
        value(&registry, "form.steps"),
        SettingValue::List(Box::new([
            SettingValue::Unsigned(1),
            SettingValue::Unsigned(2)
        ]))
    );
    // A float, so that its bound holds it.
    assert_eq!(value(&registry, "form.ratio"), SettingValue::Float(2.0));
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct LengthSettings {
    pub steps: SettingList<u32>,
}

/// A length whose least is above its greatest.
const LENGTH_FIELDS: &[FieldDesc] = &[FieldDesc::of::<SettingList<u32>>("steps")
    .with_length(4, 1)
    .with_unit(Unit::None)];

static LENGTH_SET: SettingSetDecl = SettingSetDecl {
    domain: "length",
    type_name: "length.settings",
    group: GroupName::None,
    settings: &[base("length.steps", &[0])],
    new_default: |_| Box::new(LengthSettings::default()),
    check: None,
    outweighs: None,
};

crate::sets::settings_set!(LengthSettings, LENGTH_SET, "length.settings", LENGTH_FIELDS, [
    0 => steps,
]);

#[test]
fn a_length_that_holds_no_value_is_refused() {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    assert!(builder.add_set(ModuleName("length"), &LENGTH_SET).is_ok());
    let Err(error) = builder.freeze() else {
        panic!("a length that holds no value is refused");
    };
    assert_eq!(error, SettingsError::BadBounds("length.steps"), "{error}");
}

/// A former name outside the grammar.
static FORMER_PLAIN_SET: SettingSetDecl = SettingSetDecl {
    domain: "former",
    type_name: "former.settings",
    group: GroupName::None,
    settings: &[t3dd_settings::SettingDecl {
        renamed_from: &["former bad"],
        ..base("former.steps", &[0])
    }],
    new_default: |_| Box::new(LengthSettings::default()),
    check: None,
    outweighs: None,
};

/// A former name of a setting per key without its `*`.
static FORMER_KEYED_SET: SettingSetDecl = SettingSetDecl {
    domain: "former",
    type_name: "former.settings",
    group: GroupName::None,
    settings: &[t3dd_settings::SettingDecl {
        keys: Some(KIT_CHANNELS),
        renamed_from: &["former.old_level"],
        ..base("former.level.*", &[0])
    }],
    new_default: |_| Box::new(LengthSettings::default()),
    check: None,
    outweighs: None,
};

#[test]
fn a_former_name_outside_the_grammar_is_refused() {
    for (set, name) in [
        (&FORMER_PLAIN_SET, "former.steps"),
        (&FORMER_KEYED_SET, "former.level.*"),
    ] {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        builder.declare_keys(
            KIT_CHANNELS,
            &KIT_KEYS.map(name_key).map(t3dd_settings::DeclaredKey::from),
        );
        assert_eq!(
            builder.add_set(ModuleName("former"), set),
            Err(SettingsError::BadName(name))
        );
    }
}

//! The settings of the tests: one value per world and one per output stage, declared by hand
//! as their derivation would write them, and a registry that makes their versions.

use t3dd_base::{HostKind, HostProfile, ModuleName, NameKey, TrackId};
use t3dd_reflect::{
    FieldDesc, NumericRange, Reflect, ReflectError, Reflected, TypeDesc, Unit, ValueKind,
    ValueVisitor, boxed_default, copy_value, visit_composite,
};
use t3dd_settings::{
    DefaultOrigin, DefaultRule, EntryValue, FieldIndex, GroupName, KindMismatch, MachineRule,
    OnlyIn, PublishedCopies, Scope, SettingDecl, SettingSetDecl, SettingSetValue, SettingTarget,
    SettingType, SettingValue, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry,
    SettingsVersion, Source, SourceSet, TakesEffect, VersionOut, WriteRequest, Writer,
};

/// Declares a set of one `u32` setting `$name` of scope `$scope`, its type `$ty`.
macro_rules! one_value_set {
    ($ty:ident, $decl:ident, $fields:ident, $type_name:literal, $name:literal, $scope:expr) => {
        /// A set of the tests: one value.
        #[derive(Clone, Debug, PartialEq, Default)]
        pub struct $ty {
            value: u32,
        }

        const $fields: &[FieldDesc] = &[FieldDesc::of::<u32>("value")
            .with_range(NumericRange::Unsigned {
                min: 0,
                max: 1_000_000,
            })
            .with_unit(Unit::None)];

        /// Its declaration.
        pub static $decl: SettingSetDecl = SettingSetDecl {
            domain: "trial",
            type_name: $type_name,
            group: GroupName::None,
            settings: &[SettingDecl {
                name: $name,
                path: &[0],
                default: DefaultRule::Fixed,
                machine: MachineRule::None,
                origin: DefaultOrigin::Reasoning("a value of the tests"),
                sources: SourceSet::of(&[Source::Project, Source::Session]),
                writer: Writer::Author,
                scope: $scope,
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
            }],
            new_default: |_| Box::new($ty::default()),
            check: None,
        };

        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::Composite;
            const TYPE_DESC: &'static TypeDesc =
                &TypeDesc::structure($type_name, 1, $fields, Some(boxed_default::<$ty>));

            fn starting() -> Option<Self> {
                Some(Self::default())
            }
        }

        impl Reflect for $ty {
            fn type_desc(&self) -> &'static TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn Reflect> {
                (index == 0).then_some(&self.value as &dyn Reflect)
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
                (index == 0).then_some(&mut self.value as &mut dyn Reflect)
            }

            fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                copy_value(self, other)
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visit_composite(self, visitor);
            }
        }

        impl SettingSetValue for $ty {
            fn decl(&self) -> &'static SettingSetDecl {
                &$decl
            }

            fn read(&self, field: FieldIndex) -> SettingValue {
                match field.0 {
                    0 => self.value.to_value(),
                    _ => SettingValue::Empty,
                }
            }

            fn write(
                &mut self,
                field: FieldIndex,
                value: &SettingValue,
            ) -> Result<(), KindMismatch> {
                match field.0 {
                    0 => self.value.assign(value),
                    _ => Err(KindMismatch),
                }
            }

            fn swap(
                &mut self,
                field: FieldIndex,
                value: &mut SettingValue,
            ) -> Result<(), KindMismatch> {
                match field.0 {
                    0 => self.value.swap_value(value),
                    _ => Err(KindMismatch),
                }
            }

            fn clone_set(&self) -> Box<dyn SettingSetValue> {
                Box::new(self.clone())
            }
        }
    };
}

one_value_set!(
    TrialTrack,
    TRIAL_TRACK_SET,
    TRIAL_TRACK_FIELDS,
    "trial.track",
    "trial.track.weight",
    Scope::Track
);
one_value_set!(
    TrialOutput,
    TRIAL_OUTPUT_SET,
    TRIAL_OUTPUT_FIELDS,
    "trial.output",
    "trial.output.rate",
    Scope::Output
);

/// A key of a name, known to be valid.
pub fn key(text: &str) -> NameKey {
    NameKey::new(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

/// The registry of the tests, and what it needs to make versions.
pub struct TrialSettings {
    registry: SettingsRegistry,
    batch: SettingsBatch,
    out: VersionOut,
    invocation: u64,
}

impl TrialSettings {
    /// A registry with the two sets of the tests.
    pub fn new() -> Self {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        for set in [&TRIAL_TRACK_SET, &TRIAL_OUTPUT_SET] {
            if let Err(error) = builder.add_set(ModuleName("trial"), set) {
                panic!("a set of the tests is declared: {error}");
            }
        }
        let registry = match builder.freeze() {
            Ok((registry, _)) => registry,
            Err(error) => panic!("the registry freezes: {error}"),
        };
        Self {
            registry,
            batch: SettingsBatch::new(),
            out: VersionOut::new(),
            invocation: 0,
        }
    }

    /// The world of `track` is born, named `name`.
    pub fn track_born(&mut self, track: TrackId, name: &str) -> PublishedCopies {
        self.registry.track_born(track, Some(key(name)), None)
    }

    /// The output stage `name` is born: its copies.
    pub fn output_born(&mut self, name: &str) -> PublishedCopies {
        self.registry.output_born(key(name))
    }

    /// Writes `value` to the setting `name` (with its address), in the session: the version.
    pub fn write(&mut self, name: &str, value: u64) -> Option<SettingsVersion> {
        self.invocation += 1;
        self.batch.push(
            self.invocation,
            SettingsEntry::Write(WriteRequest {
                target: SettingTarget::Name(Box::from(name)),
                value: EntryValue::Value(SettingValue::Unsigned(value)),
                source: Source::Session,
                dry_run: false,
            }),
        );
        self.registry.apply_batch(&mut self.batch, &mut self.out)
    }

    /// A buffer applied comes back.
    pub fn give_back(&mut self, delta: t3dd_settings::TrackDelta) {
        self.batch.give_back(delta);
    }

    /// The shell of a version comes back.
    pub fn give_back_version(&mut self, version: SettingsVersion) {
        self.batch.give_back_version(version);
    }
}

/// The value a set of the tests holds in `copies`.
pub fn value_of(copies: &PublishedCopies, set: &'static SettingSetDecl) -> SettingValue {
    copies
        .get(set)
        .map_or(SettingValue::Empty, |set| set.read(FieldIndex(0)))
}

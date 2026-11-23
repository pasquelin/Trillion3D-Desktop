//! The facts of the machine (DEC-105): every default resolves within its bounds on every
//! synthetic machine; a fact that changes resolves again what reads it, and only that; a
//! cycle through a derived fact is refused.

use t3dd_base::{HostKind, HostProfile, ModuleName};
use t3dd_reflect::{Reflect, check_bounds, resolve};
use t3dd_settings::{
    Address, FactSet, FactValue, FactsOutcome, ReplyOutcome, SettingKey, SettingValue,
    SettingsBuilder, SettingsEntry, SettingsError, SettingsRegistry, codes, synthetic_machines,
};

use crate::sets::base;
use crate::{builder, registry_with, run, value};

/// Every field of every set of `registry` within its bounds.
fn all_within_bounds(registry: &SettingsRegistry, machine: &str) {
    for (_, set) in crate::sets::ALL_SETS
        .iter()
        .chain(&[("setting", &t3dd_settings::REGISTRY_SET)])
    {
        let Some(current) = registry.current(set, None) else {
            panic!("{} is present", set.type_name);
        };
        let reflected: &dyn Reflect = current;
        for (rank, field) in reflected.type_desc().fields.iter().enumerate() {
            let mut path = t3dd_base::FieldPath::EMPTY;
            assert!(path.push(u32::try_from(rank).unwrap_or(u32::MAX)).is_ok());
            let Ok(leaf) = resolve(reflected, &path) else {
                panic!("{} has its field {rank}", set.type_name);
            };
            assert_eq!(
                check_bounds(field, leaf),
                Ok(()),
                "{machine}: {}.{}",
                set.type_name,
                field.name
            );
        }
    }
}

#[test]
fn resolves_on_synthetic_machines() {
    for machine in synthetic_machines() {
        for profile in [HostProfile::Development, HostProfile::ShippedGame] {
            let mut second = builder(profile);
            second.add_facts(machine.facts.clone());
            let (registry, report) = match second.freeze() {
                Ok(frozen) => frozen,
                Err(error) => panic!("{}: {error}", machine.name),
            };
            assert!(
                !report
                    .notes
                    .iter()
                    .any(|note| note.code == codes::warnings::DERIVED_OUT_OF_BOUNDS),
                "{}: {:?}",
                machine.name,
                report.notes
            );
            all_within_bounds(&registry, machine.name);
        }
    }
}

#[test]
fn audio_block_follows_the_device() {
    for (machine, expected) in [
        ("one core", 32),
        ("four cores, one level", 480),
        ("two cores", 128),
    ] {
        let Some(found) = synthetic_machines()
            .into_iter()
            .find(|candidate| candidate.name == machine)
        else {
            panic!("the machine {machine}");
        };
        let registry = registry_with(found.facts);
        assert_eq!(
            value(&registry, "audio.block.start_frames"),
            SettingValue::Unsigned(expected)
        );
    }
}

#[test]
fn unknown_machine_gets_rules() {
    let Some(unknown) = synthetic_machines()
        .into_iter()
        .find(|candidate| candidate.name == "unknown system")
    else {
        panic!("the unknown system");
    };
    let registry = registry_with(unknown.facts);
    // Its rules take their named fallbacks, never an empty profile.
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(2_048)
    );
    assert_eq!(
        value(&registry, "audio.block.start_frames"),
        SettingValue::Unsigned(512)
    );
}

/// The facts of the machine named `name`.
fn facts_of(name: &str) -> FactSet {
    match synthetic_machines()
        .into_iter()
        .find(|candidate| candidate.name == name)
    {
        Some(machine) => machine.facts,
        None => panic!("the machine {name}"),
    }
}

/// Every effective common value of `registry`.
fn all_values(registry: &SettingsRegistry) -> Vec<Option<SettingValue>> {
    (0..registry.len())
        .filter_map(|at| u32::try_from(at).ok())
        .map(|number| {
            registry
                .effective(SettingKey(number), Address::Common)
                .cloned()
        })
        .collect()
}

#[test]
fn fact_change_equals_direct_start() {
    let pairs = [
        ("two cores", "64 cores"),
        ("64 cores", "little memory"),
        ("the machine of measure", "narrow container"),
    ];
    for (from, to) in pairs {
        let mut moved = registry_with(facts_of(from));
        // Far past the wait of the facts that give means back.
        let (replies, _, _) = run(&mut moved, vec![SettingsEntry::Facts(facts_of(to))], 0);
        assert!(matches!(&replies[..], [ReplyOutcome::Facts(_)]));
        run(&mut moved, vec![], 1_000_000_000_000);
        let direct = registry_with(facts_of(to));
        assert_eq!(all_values(&moved), all_values(&direct), "{from} -> {to}");
    }
}

#[test]
fn a_fact_that_gives_means_back_waits() {
    let mut registry =
        registry_with(FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(4 << 30)));
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(4_096)
    );
    // Less memory applies at once.
    let less = FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(1 << 30));
    let (replies, _, _) = run(&mut registry, vec![SettingsEntry::Facts(less)], 0);
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Facts(FactsOutcome {
            applied: 1,
            waiting: 0,
            ..
        })]
    ));
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(1_024)
    );
    // More memory waits `setting.fact_settle_ms`.
    let more = FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(8 << 30));
    let (replies, _, _) = run(&mut registry, vec![SettingsEntry::Facts(more)], 1_000);
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Facts(FactsOutcome {
            applied: 0,
            waiting: 1,
            ..
        })]
    ));
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(1_024)
    );
    let Some(due) = registry.next_fact_due() else {
        panic!("a fact waits");
    };
    run(&mut registry, vec![], due.0 - 1);
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(1_024)
    );
    run(&mut registry, vec![], due.0);
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(8_192)
    );
    assert_eq!(registry.next_fact_due(), None);
}

#[test]
fn fact_change_reresolves_only_affected() {
    let mut registry = registry_with(facts_of("two cores"));
    let less = FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(1 << 30));
    let (_, version, out) = run(&mut registry, vec![SettingsEntry::Facts(less)], 0);
    let changed: Vec<&str> = out
        .events
        .iter()
        .map(|event| registry.name(event.key))
        .collect();
    assert_eq!(changed, ["shadow.atlas_size"]);
    // The atlas waits for the reload of its module: nothing is published yet.
    assert!(version.is_none());
    // An unknown fact is said.
    let unknown = FactSet::new().with("cpu.made_up", FactValue::Bool(true));
    let (replies, _, _) = run(&mut registry, vec![SettingsEntry::Facts(unknown)], 0);
    assert!(matches!(&replies[..], [ReplyOutcome::Facts(outcome)] if outcome.unknown.len() == 1));
}

/// A setting whose rule reads the derived fact `cpu.throttled`.
fn reads_throttled(view: &t3dd_settings::FactView<'_>) -> SettingValue {
    SettingValue::Float(if view.boolean("cpu.throttled") == Some(true) {
        2.0
    } else {
        1.0
    })
}

#[derive(Clone, Debug, PartialEq, Default)]
struct CycleSettings {
    factor: f64,
}

const CYCLE_FIELDS: &[t3dd_reflect::FieldDesc] = &[t3dd_reflect::FieldDesc::of::<f64>("factor")
    .with_range(t3dd_reflect::NumericRange::Float {
        min: 0.0,
        max: 10.0,
    })
    .with_unit(t3dd_reflect::Unit::Ratio)];

static CYCLE_SET: t3dd_settings::SettingSetDecl = t3dd_settings::SettingSetDecl {
    domain: "cyc",
    type_name: "cyc.settings",
    group: t3dd_settings::GroupName::None,
    settings: &[t3dd_settings::SettingDecl {
        default: t3dd_settings::DefaultRule::Derived {
            rule: reads_throttled,
            reads: &["cpu.throttled"],
        },
        machine: t3dd_settings::MachineRule::Unstated,
        ..base("cyc.factor", &[0])
    }],
    new_default: |_| Box::new(CycleSettings::default()),
    check: None,
};

impl t3dd_reflect::Reflected for CycleSettings {
    const VALUE_KIND: t3dd_reflect::ValueKind = t3dd_reflect::ValueKind::Composite;
    const TYPE_DESC: &'static t3dd_reflect::TypeDesc = &t3dd_reflect::TypeDesc::structure(
        "cyc.settings",
        1,
        CYCLE_FIELDS,
        Some(t3dd_reflect::boxed_default::<CycleSettings>),
    );
}

impl Reflect for CycleSettings {
    fn type_desc(&self) -> &'static t3dd_reflect::TypeDesc {
        <Self as t3dd_reflect::Reflected>::TYPE_DESC
    }
    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        (index == 0).then_some(&self.factor as &dyn Reflect)
    }
    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        (index == 0).then_some(&mut self.factor as &mut dyn Reflect)
    }
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), t3dd_reflect::ReflectError> {
        t3dd_reflect::copy_value(self, other)
    }
    fn visit(&self, visitor: &mut dyn t3dd_reflect::ValueVisitor) {
        t3dd_reflect::visit_composite(self, visitor);
    }
}

impl t3dd_settings::SettingSetValue for CycleSettings {
    fn decl(&self) -> &'static t3dd_settings::SettingSetDecl {
        &CYCLE_SET
    }
    fn read(&self, _field: t3dd_settings::FieldIndex) -> SettingValue {
        SettingValue::Float(self.factor)
    }
    fn write(
        &mut self,
        _field: t3dd_settings::FieldIndex,
        value: &SettingValue,
    ) -> Result<(), t3dd_settings::KindMismatch> {
        t3dd_settings::SettingType::assign(&mut self.factor, value)
    }
    fn swap(
        &mut self,
        _field: t3dd_settings::FieldIndex,
        value: &mut SettingValue,
    ) -> Result<(), t3dd_settings::KindMismatch> {
        t3dd_settings::SettingType::swap_value(&mut self.factor, value)
    }
    fn clone_set(&self) -> Box<dyn t3dd_settings::SettingSetValue> {
        Box::new(self.clone())
    }
}

#[test]
fn derived_fact_cycle_refused() {
    let cyclic = |reads: &'static [&'static str]| {
        let mut second = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(second.add_set(ModuleName("cyc"), &CYCLE_SET).is_ok());
        second.declare_derived_fact("cpu.throttled", reads);
        second.freeze()
    };
    let Err(SettingsError::FactCycle(names)) = cyclic(&["cyc.factor"]) else {
        panic!("a cycle is refused");
    };
    assert!(
        names.contains(&"cpu.throttled") && names.contains(&"cyc.factor"),
        "{names:?}"
    );
    assert_eq!(
        SettingsError::FactCycle(names).code(),
        Some(codes::FACT_CYCLE)
    );
    // A derived fact that reads another setting is no cycle.
    assert!(cyclic(&["setting.fact_settle_ms"]).is_ok());
}

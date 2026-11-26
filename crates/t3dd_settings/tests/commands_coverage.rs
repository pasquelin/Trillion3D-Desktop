//! C-9, the coverage of the settings (`docs/design/reglages.md` §3.15, §12): every setting
//! declared has the origin of its default, bounds and a unit for a number, a description, a
//! group of levels or `group = none`, a source besides its default, a reason for a moment of
//! effect that waits, and says whether it depends on the machine; on every profile of host
//! and every synthetic machine, its default lies within its bounds and its length. Here on
//! the declarations present in this crate (the registry itself, its files, its user
//! profiles); the round trip through the terminal, MCP and UTCP and `setting.describe` come
//! with the commands.
//!
//! Run by the step `settings-coverage` of `tools/check.sh` (`dev.settings_coverage.check`),
//! which a later lot adds; until then, by hand, at each check of a lot that declares settings:
//! `cargo test -p t3dd_settings --test commands_coverage -- --ignored`.

use std::collections::BTreeSet;

use t3dd_base::{HostKind, HostProfile};
use t3dd_reflect::NumericRange;
use t3dd_settings::commands::{declaration_lacks, declare_sets};
use t3dd_settings::{
    DefaultOrigin, MachineRule, ScalarKind, SettingKey, SettingKind, SettingValue, SettingsBuilder,
    SettingsRegistry, Shape, codes, synthetic_machines,
};

/// Whether `value`, of `kind`, lies within `range`, as the registry bounds it: a float of 32
/// bits or the lane of a vector against the range narrowed to what such a float holds, a
/// number of another kind than its bounds by its value, the empty value only for an optional
/// setting. `None` for a value no bounds apply to, which the check reports instead of passing
/// over it.
fn within(value: &SettingValue, kind: SettingKind, range: NumericRange) -> Option<bool> {
    let range = match kind.scalar {
        ScalarKind::Float { bits: 32 } | ScalarKind::Vector { .. } => range.narrowed_to_f32(),
        _ => range,
    };
    match value {
        SettingValue::Empty => Some(kind.shape == Shape::Optional),
        SettingValue::Signed(value) => Some(range.contains_signed(*value)),
        SettingValue::Unsigned(value) => Some(range.contains_unsigned(*value)),
        SettingValue::Float(value) => Some(range.contains_float(*value)),
        // The lanes a vector uses, each within the bounds.
        SettingValue::Vector(lanes) => {
            let ScalarKind::Vector { lanes: used } = kind.scalar else {
                return None;
            };
            Some(
                lanes
                    .iter()
                    .take(usize::from(used))
                    .all(|lane| range.contains_float(f64::from(*lane))),
            )
        }
        SettingValue::List(items) => {
            let item = SettingKind {
                shape: Shape::One,
                ..kind
            };
            items
                .iter()
                .map(|value| within(value, item, range))
                .try_fold(true, |all, one| one.map(|one| all && one))
        }
        _ => None,
    }
}

/// What the default of `key` on this machine lacks: to lie within its bounds and its length.
fn default_lacks(registry: &SettingsRegistry, key: SettingKey) -> Vec<&'static str> {
    let mut lacks = Vec::new();
    let (Some(kind), Some(leaf), Some(value)) = (
        registry.kind(key),
        registry.field_desc(key),
        registry.effective(key, t3dd_settings::Address::Common),
    ) else {
        return lacks;
    };
    if let Some(range) = leaf.range {
        match within(value, kind, range) {
            Some(true) => {}
            Some(false) => lacks.push("a default within its bounds"),
            None => lacks.push("bounds of the kind of its value"),
        }
    }
    let length = match (value, kind.shape) {
        (SettingValue::Text(text), Shape::One | Shape::Optional) => Some(text.chars().count()),
        (SettingValue::List(items), Shape::List) => Some(items.len()),
        _ => None,
    };
    if let (Some(length), Some(bounds)) = (length, leaf.length)
        && !(bounds.min..=bounds.max).contains(&u32::try_from(length).unwrap_or(u32::MAX))
    {
        lacks.push("a default within its length");
    }
    lacks
}

#[test]
#[ignore = "run by the settings-coverage step"]
fn settings_coverage() {
    // The one rule asks a description only where the texts of the reflection are built in:
    // this check is built with them, or C-9 would weaken without a word.
    assert!(
        t3dd_command::texts_present(),
        "the coverage of the settings runs with the texts of the reflection (feature `descriptions`)"
    );
    let mut incomplete = BTreeSet::new();
    let mut checked = BTreeSet::new();
    let mut to_measure = BTreeSet::new();
    let mut measured_without_machine = BTreeSet::new();
    for profile in HostProfile::ALL {
        for machine in synthetic_machines() {
            let name_of_machine = machine.name;
            let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
            if let Err(error) = declare_sets(&mut builder) {
                panic!("the sets of the files are taken: {error}");
            }
            builder.add_facts(machine.facts);
            let (registry, report) = match builder.freeze() {
                Ok(frozen) => frozen,
                Err(error) => panic!("{} on {name_of_machine}: {error}", profile.as_str()),
            };
            for note in &report.notes {
                if note.code == codes::warnings::DERIVED_OUT_OF_BOUNDS {
                    incomplete.insert(format!(
                        "{} on {name_of_machine}, {}: its rule gives a value out of its bounds",
                        note.message,
                        profile.as_str()
                    ));
                }
            }
            let index = registry.decl_index();
            for key in (0..index.len()).filter_map(|at| u32::try_from(at).ok().map(SettingKey)) {
                let (Some(decl), Some((set, _))) = (index.decl(key), index.location(key)) else {
                    continue;
                };
                let name = index.name(key);
                // The declaration once per setting: it is the same on every machine.
                if checked.insert(name.to_owned()) {
                    let lacks = declaration_lacks(&registry, key);
                    if !lacks.is_empty() {
                        incomplete.insert(format!(
                            "{name} (set {}): lacks {}",
                            set.type_name,
                            lacks.join(", ")
                        ));
                    }
                    if let DefaultOrigin::ToMeasure(bench) = decl.origin {
                        to_measure.insert(format!("{name}: {bench}"));
                    }
                    if let (DefaultOrigin::Measure(result), MachineRule::None) =
                        (decl.origin, decl.machine)
                    {
                        measured_without_machine.insert(format!("{name}: {result}"));
                    }
                }
                let lacks = default_lacks(&registry, key);
                if !lacks.is_empty() {
                    incomplete.insert(format!(
                        "{name}, {} on {name_of_machine}: lacks {}",
                        profile.as_str(),
                        lacks.join(", ")
                    ));
                }
            }
        }
    }
    // What the report of each lot copies.
    println!(
        "settings checked: {}, each default on {} profiles of host and {} machines",
        checked.len(),
        HostProfile::ALL.len(),
        synthetic_machines().len()
    );
    println!("to measure:\n  {}", joined(&to_measure, "\n  "));
    println!(
        "machine = none from a measure on the machine of measure, to read again (DEC-105):\n  {}",
        joined(&measured_without_machine, "\n  ")
    );
    assert!(!checked.is_empty());
    assert!(
        incomplete.is_empty(),
        "settings incomplete:\n{}",
        joined(&incomplete, "\n")
    );
}

/// The lines of `lines`, in order, joined by `separator`.
fn joined(lines: &BTreeSet<String>, separator: &str) -> String {
    lines
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(separator)
}

#[test]
fn coverage_reads_every_kind() {
    // The kinds of values the check bounds: a pair it does not know is reported, never passed.
    let unsigned = SettingKind {
        scalar: ScalarKind::Int {
            bits: 32,
            signed: false,
        },
        shape: Shape::One,
    };
    let range = NumericRange::Unsigned { min: 1, max: 4 };
    assert_eq!(
        within(&SettingValue::Unsigned(2), unsigned, range),
        Some(true)
    );
    assert_eq!(
        within(&SettingValue::Unsigned(9), unsigned, range),
        Some(false)
    );
    // A number of another kind than its bounds, by its value, as the registry reads it.
    assert_eq!(
        within(&SettingValue::Float(2.0), unsigned, range),
        Some(true)
    );
    assert_eq!(
        within(&SettingValue::Float(9.0), unsigned, range),
        Some(false)
    );
    assert_eq!(
        within(&SettingValue::Text(Box::from("2")), unsigned, range),
        None
    );
    // The empty value only for an optional setting.
    assert_eq!(within(&SettingValue::Empty, unsigned, range), Some(false));
    let optional = SettingKind {
        shape: Shape::Optional,
        ..unsigned
    };
    assert_eq!(within(&SettingValue::Empty, optional, range), Some(true));
    // A float of 32 bits against the bounds as such a float holds them: the value of 0.1 in
    // 32 bits lies past 0.1 in 64.
    let narrow = SettingKind {
        scalar: ScalarKind::Float { bits: 32 },
        shape: Shape::One,
    };
    let tenth = NumericRange::Float { min: 0.0, max: 0.1 };
    assert_eq!(
        within(&SettingValue::Float(f64::from(0.1_f32)), narrow, tenth),
        Some(true)
    );
    let vector = SettingKind {
        scalar: ScalarKind::Vector { lanes: 3 },
        shape: Shape::One,
    };
    let unit = NumericRange::Float { min: 0.0, max: 1.0 };
    // The fourth lane is unused: out of the bounds, it is not read.
    assert_eq!(
        within(&SettingValue::Vector([0.5, 0.5, 0.5, 7.0]), vector, unit),
        Some(true)
    );
    assert_eq!(
        within(&SettingValue::Vector([0.5, 1.5, 0.5, 0.0]), vector, unit),
        Some(false)
    );
    let list = SettingKind {
        shape: Shape::List,
        ..unsigned
    };
    let items = SettingValue::List(Box::new([
        SettingValue::Unsigned(1),
        SettingValue::Unsigned(5),
    ]));
    assert_eq!(within(&items, list, range), Some(false));
}

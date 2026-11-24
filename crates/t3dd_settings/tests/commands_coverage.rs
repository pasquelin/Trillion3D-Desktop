//! C-9, the coverage of the settings (`docs/design/reglages.md` §3.15, §12): every setting
//! declared, on every profile of host and every synthetic machine, has its default within its
//! bounds and the origin of that default, bounds and a unit for a number, a description, a
//! source besides its default, a reason for a moment of effect that waits, and says whether it
//! depends on the machine. Here on the declarations present in this crate (the registry
//! itself, its files, its user profiles); the round trip through the terminal, MCP and UTCP
//! and `setting.describe` come with the commands.
//!
//! Run by the step `settings-coverage` of `tools/check.sh` (`dev.settings_coverage.check`),
//! not a second time by the step `test`.

use t3dd_base::{HostKind, HostProfile};
use t3dd_reflect::NumericRange;
use t3dd_settings::commands::declare_sets;
use t3dd_settings::{
    Address, DefaultOrigin, DefaultRule, MachineRule, ScalarKind, SettingValue, SettingsBuilder,
    Shape, TakesEffect, codes, synthetic_machines,
};

/// Whether `value` lies within `range`.
fn within(value: &SettingValue, range: NumericRange) -> bool {
    match (value, range) {
        (SettingValue::Signed(value), NumericRange::Signed { min, max }) => {
            (min..=max).contains(value)
        }
        (SettingValue::Unsigned(value), NumericRange::Unsigned { min, max }) => {
            (min..=max).contains(value)
        }
        (SettingValue::Float(value), NumericRange::Float { min, max }) => {
            (min..=max).contains(value)
        }
        (SettingValue::List(items), range) => items.iter().all(|item| within(item, range)),
        _ => true,
    }
}

/// The text of an origin.
fn origin_text(origin: DefaultOrigin) -> &'static str {
    match origin {
        DefaultOrigin::Measure(text)
        | DefaultOrigin::Trillion3d(text)
        | DefaultOrigin::Standard(text)
        | DefaultOrigin::Fact(text)
        | DefaultOrigin::Reasoning(text)
        | DefaultOrigin::ToMeasure(text) => text,
    }
}

#[test]
#[ignore = "run by the settings-coverage step"]
fn settings_coverage() {
    let mut incomplete = Vec::new();
    let mut to_measure = Vec::new();
    let mut measured_without_machine = Vec::new();
    let mut checked = 0_usize;
    for profile in HostProfile::ALL {
        for machine in synthetic_machines() {
            let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
            if let Err(error) = declare_sets(&mut builder) {
                panic!("the sets of the files are taken: {error}");
            }
            builder.add_facts(machine.facts);
            let (registry, report) = match builder.freeze() {
                Ok(frozen) => frozen,
                Err(error) => panic!("{} on {}: {error}", profile.as_str(), machine.name),
            };
            for note in &report.notes {
                if note.code == codes::warnings::DERIVED_OUT_OF_BOUNDS {
                    incomplete.push(format!(
                        "{} on {}, {}: its rule gives a value out of its bounds",
                        note.message,
                        machine.name,
                        profile.as_str()
                    ));
                }
            }
            let index = registry.decl_index();
            for key in (0..index.len()).filter_map(|at| u32::try_from(at).ok()) {
                let key = t3dd_settings::SettingKey(key);
                let (Some(decl), Some((set, _))) = (index.decl(key), index.location(key)) else {
                    continue;
                };
                checked += 1;
                let name = index.name(key);
                let mut lacks = Vec::new();
                let leaf = registry_leaf(&registry, key);
                let kind = registry_kind(&registry, key);
                let numeric = matches!(
                    kind.map(|kind| kind.scalar),
                    Some(ScalarKind::Int { .. } | ScalarKind::Float { .. })
                );
                if origin_text(decl.origin).trim().is_empty() {
                    lacks.push("the origin of its default");
                }
                if numeric && leaf.and_then(|leaf| leaf.range).is_none() {
                    lacks.push("bounds");
                }
                if numeric && leaf.and_then(|leaf| leaf.unit).is_none() {
                    lacks.push("a unit");
                }
                if leaf
                    .and_then(|leaf| leaf.texts.doc())
                    .is_none_or(|doc| doc.trim().is_empty())
                {
                    lacks.push("a description");
                }
                if !decl.sources.has_writable_source() {
                    lacks.push("a source besides its default");
                }
                let reason = match decl.takes_effect {
                    TakesEffect::NextBoundary => "immediate",
                    TakesEffect::Reload { reason, .. } | TakesEffect::Build { reason } => reason,
                };
                if reason.trim().is_empty() {
                    lacks.push("the reason of its moment of effect");
                }
                let derived = matches!(decl.default, DefaultRule::Derived { .. });
                if !derived && decl.machine != MachineRule::None {
                    lacks.push("`machine = none` or a derived default");
                }
                let value = registry.effective(key, Address::Common);
                if let (Some(value), Some(range)) = (value, leaf.and_then(|leaf| leaf.range))
                    && !within(value, range)
                {
                    lacks.push("a default within its bounds");
                }
                if let (Some(SettingValue::Text(text)), Some(length)) =
                    (value, leaf.and_then(|leaf| leaf.length))
                    && kind.is_some_and(|kind| kind.shape == Shape::One)
                    && !(length.min..=length.max)
                        .contains(&u32::try_from(text.chars().count()).unwrap_or(u32::MAX))
                {
                    lacks.push("a default within its length");
                }
                if !lacks.is_empty() {
                    incomplete.push(format!(
                        "{name} (set {}, {} on {}): lacks {}",
                        set.type_name,
                        profile.as_str(),
                        machine.name,
                        lacks.join(", ")
                    ));
                }
                if let DefaultOrigin::ToMeasure(bench) = decl.origin {
                    to_measure.push(format!("{name}: {bench}"));
                }
                if let (DefaultOrigin::Measure(result), MachineRule::None) =
                    (decl.origin, decl.machine)
                {
                    measured_without_machine.push(format!("{name}: {result}"));
                }
            }
        }
    }
    to_measure.sort();
    to_measure.dedup();
    measured_without_machine.sort();
    measured_without_machine.dedup();
    // The report the report of a work package copies.
    println!("settings checked: {checked}");
    println!("to measure:\n  {}", to_measure.join("\n  "));
    println!(
        "machine = none from a measure on the machine of measure, to read again (DEC-105):\n  {}",
        measured_without_machine.join("\n  ")
    );
    assert!(checked > 0);
    assert!(
        incomplete.is_empty(),
        "settings incomplete:\n{}",
        incomplete.join("\n")
    );
}

/// The descriptor of the field of `key`.
fn registry_leaf(
    registry: &t3dd_settings::SettingsRegistry,
    key: t3dd_settings::SettingKey,
) -> Option<&'static t3dd_reflect::FieldDesc> {
    let (set, field) = registry.decl_index().location(key)?;
    let decl = set.settings.get(usize::from(field.0))?;
    let mut desc = registry.current(set, None)?.type_desc();
    let mut leaf = None;
    for &rank in decl.path {
        let found = desc.fields.get(usize::try_from(rank).ok()?)?;
        desc = found.type_desc();
        leaf = Some(found);
    }
    leaf
}

/// The kind of `key`.
fn registry_kind(
    registry: &t3dd_settings::SettingsRegistry,
    key: t3dd_settings::SettingKey,
) -> Option<t3dd_settings::SettingKind> {
    let leaf = registry_leaf(registry, key)?;
    let desc = leaf.type_desc();
    let scalar = |desc: &t3dd_reflect::TypeDesc| match desc.value_kind {
        t3dd_reflect::ValueKind::Bool => Some(ScalarKind::Bool),
        t3dd_reflect::ValueKind::Int { bits, signed } => Some(ScalarKind::Int { bits, signed }),
        t3dd_reflect::ValueKind::Float { bits } => Some(ScalarKind::Float { bits }),
        _ => None,
    };
    let (scalar, shape) = match desc.value_kind {
        t3dd_reflect::ValueKind::Optional => (
            desc.item().and_then(|item| scalar(item.type_desc())),
            Shape::Optional,
        ),
        t3dd_reflect::ValueKind::List { fixed: None } => (
            desc.item().and_then(|item| scalar(item.type_desc())),
            Shape::List,
        ),
        _ => (scalar(desc), Shape::One),
    };
    Some(t3dd_settings::SettingKind {
        scalar: scalar.unwrap_or(ScalarKind::Text),
        shape,
    })
}

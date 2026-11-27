//! A setting per key whose key is in the middle of its name (`name = "…"` of the derivation,
//! `docs/design/reglages.md`, amendment 20, point 4), compiled against the registry: each key
//! has its name, read from a file, found by a former name, read by a rule through the family
//! of its prefix, read and written by rank.

use t3dd_base::{HostKind, HostProfile, ModuleName, NameKey};
use t3dd_collections::ContentHash;
use t3dd_reflect::Reflect;
use t3dd_settings::{
    Address, DeclaredKey, EntryValue, FactView, FieldIndex, FileLayer, FileOrigin, FilePosition,
    KeyedSetting, Lookup, ParsedSettingsFile, SettingSetValue, SettingValue, Settings,
    SettingsBuilder, SettingsRegistry,
};

/// The keys of `demo_families`.
const FAMILIES: &[&str] = &["physics", "npc"];

/// The budget of every family: the sum of each `demo.family.<family>.budget_permille` the
/// rule sees through the family `demo.family.*`.
fn total_budget_rule(view: &FactView<'_>) -> SettingValue {
    let total = FAMILIES
        .iter()
        .filter_map(
            |family| match view.setting(&format!("demo.family.{family}.budget_permille")) {
                Some(SettingValue::Unsigned(budget)) => Some(*budget),
                _ => None,
            },
        )
        .sum();
    SettingValue::Unsigned(total)
}

/// The budget of each family, its key in the middle of its name, beside a level per family
/// whose key stays at the end, and the budget of every family, a rule that reads them all.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "demo.family_budgets", version = 1, default)]
#[settings(domain = "demo", group = none)]
pub struct FamilyBudgets {
    /// The budget of one family, per mille of the step.
    #[reflect(range(1..=1000), unit = "none")]
    #[setting(default = 250, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, keys = "demo_families",
              name = "demo.family.*.budget_permille", renamed_from = ["demo.family_budget.*"])]
    pub budget_permille: KeyedSetting<u32>,
    /// The level of one family.
    #[reflect(range(0..=5), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, keys = "demo_families")]
    pub level: KeyedSetting<u8>,
    /// The budget of every family, per mille of the step.
    #[reflect(range(0..=2000), unit = "none")]
    #[setting(default = derived(total_budget_rule, reads = ["demo.family.*"]),
              origin = "reasoning: a test", sources = "project, session", writer = author)]
    pub total_budget_permille: u32,
}

/// A registry of a development host with the budgets, the families `physics` and `npc`, and a
/// project file that sets `values`, each by the name written.
fn registry_with_file(values: &[(&str, SettingValue)]) -> SettingsRegistry {
    let families: Vec<DeclaredKey> = FAMILIES
        .iter()
        .map(|text| match NameKey::new(text) {
            Ok(key) => DeclaredKey::plain(key),
            Err(error) => panic!("{text} is a key: {error:?}"),
        })
        .collect();
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.declare_keys("demo_families", &families);
    if let Err(error) = builder.add_set(ModuleName("demo"), FamilyBudgets::DECL) {
        panic!("the derived set is taken: {error}");
    }
    let path = "settings/project.toml";
    let mut parsed = ParsedSettingsFile::new(FileOrigin {
        layer: FileLayer::Project,
        path: Box::from(path),
        content: ContentHash::of(path.as_bytes()),
    });
    for (line, (name, value)) in (1..).zip(values) {
        parsed.push_value(
            builder.decl_index(),
            name,
            EntryValue::Value(value.clone()),
            FilePosition { line, column: 1 },
        );
    }
    builder.add_source_file(parsed);
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// The effective common value of `name`.
fn value(registry: &SettingsRegistry, name: &str) -> SettingValue {
    let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
        panic!("{name} is declared");
    };
    match registry.effective(key, Address::Common) {
        Some(value) => value.clone(),
        None => panic!("{name} has a value"),
    }
}

#[test]
fn keyed_name_with_the_key_in_the_middle() {
    // The declaration holds the name as written: a text of a static table.
    let names: Vec<&str> = FamilyBudgets::DECL
        .settings
        .iter()
        .map(|setting| setting.name)
        .collect();
    assert_eq!(
        names,
        [
            "demo.family.*.budget_permille",
            "demo.level.*",
            "demo.total_budget_permille"
        ]
    );
    assert_eq!(FamilyBudgets::BUDGET_PERMILLE.field, FieldIndex(0));
    // Each key takes the place of the `*`: read from a file by that name, or by the former
    // name whose key was at the end.
    let registry = registry_with_file(&[
        (
            "demo.family.npc.budget_permille",
            SettingValue::Unsigned(400),
        ),
        ("demo.family_budget.physics", SettingValue::Unsigned(600)),
    ]);
    assert_eq!(
        value(&registry, "demo.family.npc.budget_permille"),
        SettingValue::Unsigned(400)
    );
    assert_eq!(
        value(&registry, "demo.family.physics.budget_permille"),
        SettingValue::Unsigned(600)
    );
    // A rule that reads the family `demo.family.*` sees each key of the name.
    assert_eq!(
        value(&registry, "demo.total_budget_permille"),
        SettingValue::Unsigned(1000)
    );
    assert!(matches!(
        registry.decl_index().lookup("demo.family_budget.npc"),
        Lookup::Found { renamed: true, .. }
    ));
    // The key at the end is not a name of the setting; the level keeps its key at the end.
    assert!(matches!(
        registry.decl_index().lookup("demo.budget_permille.npc"),
        Lookup::Unknown
    ));
    assert_eq!(
        value(&registry, "demo.level.npc"),
        SettingValue::Unsigned(2)
    );
    // By rank and key, as any setting per key: the name plays no part.
    let mut set = FamilyBudgets::default();
    assert_eq!(
        set.read_keyed(FieldIndex(0), 1),
        SettingValue::Unsigned(250)
    );
    assert!(
        set.write_keyed(FieldIndex(0), 1, &SettingValue::Unsigned(300))
            .is_ok()
    );
    assert_eq!(
        set.read_keyed(FieldIndex(0), 1),
        SettingValue::Unsigned(300)
    );
}

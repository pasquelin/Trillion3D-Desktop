//! A setting per key whose key is in the middle of its name (`name = "…"` of the derivation,
//! `docs/design/reglages.md`, amendment 20, point 4), compiled against the registry: each key
//! has its name, read from a file, found by a former name, read by a rule through the family
//! of its prefix, read and written by rank; a key given a default by its module, explained,
//! and refused at the freeze when the default breaks the bounds.

mod derive_common;

use derive_common::{registry_with_file, value};
use t3dd_base::{HostKind, HostProfile, ModuleName, NameKey};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::SettingsCatalog;
use t3dd_settings::{
    DeclaredKey, FactView, FieldIndex, KeyDefault, KeyedSetting, Lookup, SettingSetValue,
    SettingValue, Settings, SettingsBuilder, SettingsError, key_default,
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
/// whose key stays at the end (keys of their own: a set of keys that gives defaults serves one
/// setting), and the budget of every family, a rule that reads them all.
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
              sources = "project, session", writer = author, keys = "demo_levels")]
    pub level: KeyedSetting<u8>,
    /// The budget of every family, per mille of the step.
    #[reflect(range(0..=2000), unit = "none")]
    #[setting(default = derived(total_budget_rule, reads = ["demo.family.*"]),
              origin = "reasoning: a test", sources = "project, session", writer = author)]
    pub total_budget_permille: u32,
}

/// The set of keys of the budgets of the families.
const FAMILY_KEYS: &str = "demo_families";

/// The set of keys of the levels of the families.
const LEVEL_KEYS: &str = "demo_levels";

/// The key of the family `text`.
fn family(text: &str) -> NameKey {
    match NameKey::new(text) {
        Ok(key) => key,
        Err(error) => panic!("{text} is a key: {error:?}"),
    }
}

/// The families `physics` and `npc`, each without a default of its own.
fn families() -> Vec<DeclaredKey> {
    FAMILIES
        .iter()
        .map(|text| DeclaredKey::plain(family(text)))
        .collect()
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
    let registry = registry_with_file(
        ("demo", FamilyBudgets::DECL),
        &[
            (FAMILY_KEYS, families().as_slice()),
            (LEVEL_KEYS, families().as_slice()),
        ],
        &[
            (
                "demo.family.npc.budget_permille",
                SettingValue::Unsigned(400),
            ),
            ("demo.family_budget.physics", SettingValue::Unsigned(600)),
        ],
    );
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

/// The module that gives the family `npc` its budget.
const NPC_MODULE: ModuleName = ModuleName("npc");

/// Setting default (demo.family.npc.budget_permille): the characters of the world think more
/// than the other families compute.
const NPC_BUDGET_PERMILLE: u32 = 400;

/// The families, `physics` without a default of its own, then `npc` with the default `npc`
/// its module gives it.
fn families_with(npc: KeyDefault) -> [DeclaredKey; 2] {
    [
        DeclaredKey::plain(family("physics")),
        DeclaredKey::with_default(family("npc"), npc),
    ]
}

#[test]
fn keyed_default_of_a_key_in_the_middle_is_given_and_explained() {
    let registry = registry_with_file(
        ("demo", FamilyBudgets::DECL),
        &[
            (
                FAMILY_KEYS,
                &families_with(key_default!(NPC_MODULE, NPC_BUDGET_PERMILLE)),
            ),
            (LEVEL_KEYS, families().as_slice()),
        ],
        &[],
    );
    // Each key runs its own default: the module's, or the declaration's.
    assert_eq!(
        value(&registry, "demo.family.npc.budget_permille"),
        SettingValue::Unsigned(u64::from(NPC_BUDGET_PERMILLE))
    );
    assert_eq!(
        value(&registry, "demo.family.physics.budget_permille"),
        SettingValue::Unsigned(u64::from(FamilyBudgets::BUDGET_PERMILLE_DEFAULT))
    );
    // The schema, which `setting.describe` reads back, says the constant that gives the
    // default of the key, and the reason of the declaration for the other one.
    let catalog = SettingsCatalog::freeze(&registry);
    let schema: serde_json::Value = match serde_json::from_slice(&catalog.schema().full) {
        Ok(schema) => schema,
        Err(error) => panic!("the schema reads: {error}"),
    };
    let origin = |name: &str| {
        let def = &schema["$defs"][name];
        (
            def["x-t3dd-default-origin"].as_str().map(String::from),
            def["x-t3dd-default-origin-kind"].as_str().map(String::from),
        )
    };
    assert_eq!(
        origin("demo.family.npc.budget_permille"),
        (
            Some(String::from("NPC_BUDGET_PERMILLE")),
            Some(String::from("constant"))
        )
    );
    assert_eq!(
        origin("demo.family.physics.budget_permille"),
        (
            Some(String::from("a test.")),
            Some(String::from("reasoning"))
        )
    );
}

#[test]
fn keyed_default_of_a_key_in_the_middle_is_refused_at_freeze() {
    let past = SettingValue::Unsigned(u64::from(*FamilyBudgets::BUDGET_PERMILLE_RANGE.end()) + 1);
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.declare_keys(
        FAMILY_KEYS,
        &families_with(KeyDefault {
            value: past,
            module: NPC_MODULE,
            text: "NPC_BUDGET_PERMILLE",
        }),
    );
    builder.declare_keys(LEVEL_KEYS, &families());
    if let Err(error) = builder.add_set(ModuleName("demo"), FamilyBudgets::DECL) {
        panic!("the derived set is taken: {error}");
    }
    let Err(error) = builder.freeze() else {
        panic!("a default past the bounds of its setting is refused");
    };
    assert!(
        matches!(
            &error,
            SettingsError::KeyDefaultRefused { setting, key, module, .. }
                if *setting == "demo.family.*.budget_permille"
                    && *key == family("npc")
                    && *module == NPC_MODULE
        ),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "the default the module `npc` gives the key `npc` of `demo.family.*.budget_permille` is \
         refused: setting.out_of_range: out of its bounds; it admits 1 to 1000"
    );
}

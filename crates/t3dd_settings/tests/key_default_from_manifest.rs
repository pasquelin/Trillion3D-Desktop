//! The default a module gives a key from its manifest (docs/design/reglages.md §3.3, §3.15):
//! the schema says its origin is the manifest, and the check of the coverage names no
//! constant for it, while a default given by a constant keeps its line. Such a default is told
//! by the beginning of its text, `manifest:` (`commands::MANIFEST_ORIGIN_PREFIX`), on which a
//! module builds its text (`manifest: initial-state`): this test writes that beginning as text,
//! so that a change of it is seen.

mod derive_common;

use derive_common::{registry_with_file, value};
use t3dd_base::{ModuleName, NameKey};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{SettingsCatalog, SettingsSearch};
use t3dd_settings::{DeclaredKey, KeyDefault, KeyedSetting, SettingValue, Settings, key_default};

/// The keys of the test.
const UNITS: &str = "demo_units";

/// The module that gives the defaults of the keys.
const UNIT_MODULE: ModuleName = ModuleName("demo");

/// Setting default (demo.unit.paced.share): the paced unit takes a share of its own.
const PACED_SHARE: u32 = 30;

/// A share per unit of the test, the key in the middle of its name.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "demo.unit_shares", version = 1, default)]
#[settings(domain = "demo", group = none)]
pub struct UnitShares {
    /// The share of each unit.
    #[reflect(range(0..=100), unit = "count(items)")]
    #[setting(default = 10, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, keys = "demo_units",
              name = "demo.unit.*.share")]
    pub share: KeyedSetting<u32>,
}

fn unit(text: &str) -> NameKey {
    match NameKey::new(text) {
        Ok(key) => key,
        Err(error) => panic!("{text} is a key: {error:?}"),
    }
}

#[test]
fn a_manifest_key_default_needs_no_constant() {
    let keys = [
        DeclaredKey::with_default(
            unit("listed"),
            KeyDefault {
                value: SettingValue::Unsigned(20),
                module: UNIT_MODULE,
                text: "manifest: LISTED_SHARE",
            },
        ),
        DeclaredKey::with_default(unit("paced"), key_default!(UNIT_MODULE, PACED_SHARE)),
    ];
    let registry = registry_with_file(("demo", UnitShares::DECL), &[(UNITS, &keys)], &[]);
    assert_eq!(
        value(&registry, "demo.unit.listed.share"),
        SettingValue::Unsigned(20)
    );
    let catalog = SettingsCatalog::freeze(&registry);
    let schema: serde_json::Value = match serde_json::from_slice(&catalog.schema().full) {
        Ok(schema) => schema,
        Err(error) => panic!("the schema reads: {error}"),
    };
    let kind = |name: &str| {
        schema["$defs"][name]["x-t3dd-default-origin-kind"]
            .as_str()
            .map(String::from)
    };
    assert_eq!(kind("demo.unit.listed.share").as_deref(), Some("manifest"));
    assert_eq!(kind("demo.unit.paced.share").as_deref(), Some("constant"));
    let named = SettingsSearch::coverage_of(&registry).named_constants;
    assert!(
        named.iter().any(|line| line.contains("PACED_SHARE")),
        "{named:?}"
    );
    assert!(
        !named.iter().any(|line| line.contains("LISTED_SHARE")),
        "{named:?}"
    );
}

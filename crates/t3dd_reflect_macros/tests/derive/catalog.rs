//! The catalog of descriptors written out of the process (docs/design/ecs.md §3.22.7): read
//! back, it gives the same fingerprint and the same descriptors; it holds no key and no
//! order of registration.

use serde_json::Value;
use t3dd_reflect::{
    CATALOG_FORMAT, CatalogFingerprint, FieldTexts, NumericRange, Reflected, TypeDesc,
    catalog_fingerprint, export_catalog,
};

use crate::Outcome;
use crate::handwritten;
use crate::kinds::{Budget, Camera, Everything, Follow, Mode, Pin, Settings};

/// What a registry would hold: derived types, the types of the tests of the reflection
/// written by hand, and the provided types.
fn registry() -> Vec<&'static TypeDesc> {
    let mut types = vec![
        Everything::TYPE_DESC,
        Mode::TYPE_DESC,
        Follow::TYPE_DESC,
        Camera::TYPE_DESC,
        Budget::TYPE_DESC,
        Pin::TYPE_DESC,
        Settings::TYPE_DESC,
    ];
    types.extend(handwritten::declared());
    types
}

/// The catalog of `types`, as text.
fn exported(types: &[&'static TypeDesc]) -> Result<String, std::fmt::Error> {
    let mut text = String::new();
    export_catalog(types, &mut text)?;
    Ok(text)
}

/// A member of a JSON object.
fn member<'v>(value: &'v Value, key: &str) -> Result<&'v Value, String> {
    value
        .get(key)
        .ok_or_else(|| format!("no `{key}` in {value}"))
}

/// A text member.
fn text<'v>(value: &'v Value, key: &str) -> Result<&'v str, String> {
    member(value, key)?
        .as_str()
        .ok_or_else(|| format!("`{key}` is not a text"))
}

/// A list member.
fn list<'v>(value: &'v Value, key: &str) -> Result<&'v Vec<Value>, String> {
    member(value, key)?
        .as_array()
        .ok_or_else(|| format!("`{key}` is not a list"))
}

/// A number of 64 bits written as a number, or as a decimal text past 2⁵³.
fn wide_unsigned(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

#[test]
fn exported_catalog_round_trips() -> Outcome {
    let types = registry();
    let json = exported(&types)?;
    let catalog: Value = serde_json::from_str(&json)?;
    assert_eq!(
        member(&catalog, "format")?.as_u64(),
        Some(u64::from(CATALOG_FORMAT))
    );

    // The fingerprint read back is the one written, and the one computed again from the
    // entries read.
    let written = u64::from_str_radix(text_of(&catalog, "fingerprint")?, 16)?;
    assert_eq!(written, catalog_fingerprint(&types));
    let mut again = CatalogFingerprint::new();
    let entries = list(&catalog, "types")?;
    assert_eq!(entries.len(), types.len());
    for entry in entries {
        let name = text(entry, "name")?;
        let version = u32::try_from(member(entry, "version")?.as_u64().ok_or("a version")?)?;
        let shape = u64::from_str_radix(text(entry, "shape")?, 16)?;
        again.add(name, version, shape);

        // Each entry is its descriptor: name, version, shape, former names, fields.
        let desc = types
            .iter()
            .find(|desc| desc.stable_name == name)
            .ok_or("a type of the registry")?;
        assert_eq!((version, shape), (desc.version, desc.shape_hash), "{name}");
        let aliases: Vec<&str> = list(entry, "aliases")?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(aliases, desc.aliases, "{name}");
        assert_eq!(
            member(entry, "default")?.as_bool(),
            Some(desc.default_value.is_some())
        );
        assert_eq!(text(entry, "value")?, desc.value_kind.label());
        let fields = list(entry, "fields")?;
        assert_eq!(fields.len(), desc.fields.len(), "{name}");
        for (field, field_desc) in fields.iter().zip(desc.fields) {
            assert_eq!(text(field, "name")?, field_desc.name);
            assert_eq!(text(field, "type")?, field_desc.type_desc().stable_name);
            assert_eq!(text(field, "value")?, field_desc.value_kind.label());
            assert_eq!(text(field, "item")?, field_desc.item_kind.label());
            assert_eq!(
                field.get("unit").and_then(Value::as_str),
                field_desc.unit.map(|unit| unit.as_str())
            );
            match field_desc.range {
                Some(NumericRange::Unsigned { min, max }) => {
                    let range = member(field, "range")?;
                    assert_eq!(wide_unsigned(member(range, "min")?), Some(min));
                    assert_eq!(wide_unsigned(member(range, "max")?), Some(max));
                }
                Some(NumericRange::Float { min, max }) => {
                    let range = member(field, "range")?;
                    assert_eq!(member(range, "min")?.as_f64(), Some(min));
                    assert_eq!(member(range, "max")?.as_f64(), Some(max));
                }
                Some(NumericRange::Signed { min, max }) => {
                    let range = member(field, "range")?;
                    assert_eq!(member(range, "min")?.as_i64(), Some(min));
                    assert_eq!(member(range, "max")?.as_i64(), Some(max));
                }
                None => assert!(field.get("range").is_none()),
            }
        }
        assert_eq!(list(entry, "variants")?.len(), desc.variants.len());
    }
    assert_eq!(again.finish(), written);

    // The attributes of the editor travel with the level "texts", and only with it.
    let camera = entries
        .iter()
        .find(|entry| entry.get("name").and_then(Value::as_str) == Some("demo.camera"))
        .ok_or("the camera")?;
    let fov = &list(camera, "fields")?[1];
    if FieldTexts::NONE.multi_edit().is_some() {
        assert_eq!(text(member(camera, "editor")?, "category")?, "rendering");
        let editor = member(fov, "editor")?;
        assert_eq!(member(editor, "order")?.as_u64(), Some(1));
        assert_eq!(text(editor, "display")?, "angle");
        let target = member(&list(camera, "fields")?[0], "editor")?;
        assert_eq!(member(target, "multi_edit")?.as_bool(), Some(false));
    } else {
        assert!(camera.get("editor").is_none() && fov.get("editor").is_none());
    }
    // Flags and the source of the format of a time code.
    let everything = entries
        .iter()
        .find(|entry| entry.get("name").and_then(Value::as_str) == Some("demo.everything"))
        .ok_or("everything")?;
    let field = |name: &str| -> Result<&Value, String> {
        list(everything, "fields")?
            .iter()
            .find(|field| field.get("name").and_then(Value::as_str) == Some(name))
            .ok_or_else(|| format!("the field {name}"))
    };
    let flags: Vec<&str> = list(field("target")?, "flags")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(flags, ["saved", "replicated", "entity_ref"]);
    assert_eq!(text(field("target")?, "quantize")?, "net.position");
    let start = member(field("start")?, "value_format")?;
    assert_eq!(text(start, "rate")?, "30000/1001");
    assert_eq!(member(start, "drop_frame")?.as_bool(), Some(true));
    assert_eq!(
        text(member(field("marks")?, "item_format")?, "field")?,
        "source"
    );
    assert_eq!(text(field("tint")?, "color_space")?, "acescg");
    assert_eq!(member(field("corners")?, "value_count")?.as_u64(), Some(3));
    Ok(())
}

/// A text member of the top of the catalog.
fn text_of<'v>(catalog: &'v Value, key: &str) -> Result<&'v str, String> {
    text(catalog, key)
}

#[test]
fn exported_catalog_ignores_keys() -> Outcome {
    // Two registries that hold the same types under other keys, in other orders, export the
    // same catalog, byte for byte.
    let types = registry();
    let mut reversed = types.clone();
    reversed.reverse();
    let mut rotated = types.clone();
    rotated.rotate_left(5);
    let json = exported(&types)?;
    assert_eq!(exported(&reversed)?, json);
    assert_eq!(exported(&rotated)?, json);
    assert_eq!(catalog_fingerprint(&reversed), catalog_fingerprint(&types));

    // The types are written by stable name, and nothing but their descriptors enters: no key
    // of a type, no rank of registration.
    let catalog: Value = serde_json::from_str(&json)?;
    let entries = list(&catalog, "types")?;
    let names: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry.get("name")?.as_str())
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
    for entry in entries {
        let keys: Vec<&str> = entry
            .as_object()
            .ok_or("an object")?
            .keys()
            .map(String::as_str)
            .collect();
        for key in keys {
            assert!(
                [
                    "name",
                    "version",
                    "aliases",
                    "kind",
                    "value",
                    "value_count",
                    "value_format",
                    "shape",
                    "default",
                    "editor",
                    "fields",
                    "variants",
                ]
                .contains(&key),
                "{key}"
            );
        }
    }
    // A type more, or a version changed, changes the fingerprint.
    let fewer = &types[1..];
    assert_ne!(catalog_fingerprint(fewer), catalog_fingerprint(&types));
    Ok(())
}

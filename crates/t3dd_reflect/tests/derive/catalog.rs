//! The catalog of descriptors written out of the process (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md §3.22.7): read
//! back, it gives the same fingerprint and the same descriptors; it holds no key and no
//! order of registration.

use serde_json::Value;
use t3dd_base::TimecodeFormat;
use t3dd_reflect::{
    CATALOG_FORMAT, CatalogFingerprint, FieldDesc, FieldFlags, NumericRange, Reflected,
    TextPattern, TimecodeFormatSource, TypeDesc, ValueKind, catalog_fingerprint, export_catalog,
};

use crate::Outcome;
use crate::handwritten;
use crate::kinds::{Budget, Camera, Everything, Follow, Mode, Pin, Settings};

/// A result whose texts are marked: one from a client, one from the engine, one a path.
#[derive(Default, t3dd_reflect::Reflect)]
#[reflect(name = "demo.report")]
struct Report {
    #[reflect(untrusted)]
    object_name: String,
    #[reflect(trusted)]
    code: String,
    #[reflect(path, untrusted)]
    file: Option<String>,
}

/// Bounds past ±2⁵³, which the catalog writes as decimal texts.
#[derive(Default, t3dd_reflect::Reflect)]
#[reflect(name = "demo.wide")]
struct Wide {
    #[reflect(range(-9_007_199_254_740_993..=9_007_199_254_740_993))]
    offset: i64,
}

/// What a registry would hold: derived types, the types of the tests of the reflection
/// written by hand, and the provided types.
fn registry() -> Vec<&'static TypeDesc> {
    let mut types = vec![
        Everything::TYPE_DESC,
        Report::TYPE_DESC,
        Wide::TYPE_DESC,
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

/// A signed number of 64 bits written as a number, or as a decimal text past ±2⁵³.
fn wide_signed(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// Compares what a kind carries, read back under `key`: the count of a fixed list, the source
/// of the format of a time code.
fn same_carried(read: &Value, key: &str, kind: ValueKind) -> Outcome {
    let count = read.get(format!("{key}_count")).and_then(Value::as_u64);
    let format = read.get(format!("{key}_format"));
    match kind {
        ValueKind::List { fixed: Some(fixed) } => {
            assert_eq!(count, Some(u64::from(fixed)), "{key}");
            assert!(format.is_none(), "{key}");
        }
        ValueKind::Timecode { format: source } => {
            assert!(count.is_none(), "{key}");
            let format = format.ok_or_else(|| format!("no `{key}_format` in {read}"))?;
            match source {
                TimecodeFormatSource::Unset => assert!(format.is_null(), "{key}"),
                TimecodeFormatSource::Fixed(TimecodeFormat { rate, drop_frame }) => {
                    assert_eq!(text(format, "rate")?, rate.to_string());
                    assert_eq!(member(format, "drop_frame")?.as_bool(), Some(drop_frame));
                }
                TimecodeFormatSource::Field(name) => assert_eq!(text(format, "field")?, name),
            }
        }
        _ => assert!(count.is_none() && format.is_none(), "{key}"),
    }
    Ok(())
}

/// The texts of a list member.
fn texts_of<'v>(value: &'v Value, key: &str) -> Result<Vec<&'v str>, String> {
    Ok(list(value, key)?.iter().filter_map(Value::as_str).collect())
}

/// The words of the flags of a field, in the order of the catalog.
fn flag_words(flags: FieldFlags) -> Vec<&'static str> {
    [
        (FieldFlags::SAVED, "saved"),
        (FieldFlags::REPLICATED, "replicated"),
        (FieldFlags::READ_ONLY, "read_only"),
        (FieldFlags::ENTITY_REF, "entity_ref"),
        (FieldFlags::WORLD_POSITION, "world_position"),
        (FieldFlags::UNTRUSTED, "untrusted"),
        (FieldFlags::TRUSTED, "trusted"),
        (FieldFlags::PATH, "path"),
    ]
    .into_iter()
    .filter(|(flag, _)| flags.contains(*flag))
    .map(|(_, word)| word)
    .collect()
}

/// Compares the fields read back with their descriptors: names, former names, types, kinds and
/// what they carry, bounds, length, pattern, unit, color space, flags and quantization.
fn same_fields(read: &[Value], fields: &[FieldDesc], owner: &str) -> Outcome {
    assert_eq!(read.len(), fields.len(), "{owner}");
    for (field, field_desc) in read.iter().zip(fields) {
        assert_eq!(text(field, "name")?, field_desc.name);
        assert_eq!(texts_of(field, "aliases")?, field_desc.aliases);
        assert_eq!(text(field, "type")?, field_desc.type_desc().stable_name);
        assert_eq!(text(field, "value")?, field_desc.value_kind.label());
        assert_eq!(text(field, "item")?, field_desc.item_kind.label());
        same_carried(field, "value", field_desc.value_kind)?;
        same_carried(field, "item", field_desc.item_kind)?;
        assert_eq!(
            field.get("quantize").and_then(Value::as_str),
            field_desc.quantize
        );
        assert_eq!(
            field.get("unit").and_then(Value::as_str),
            field_desc.unit.map(|unit| unit.as_str())
        );
        assert_eq!(
            field.get("pattern").and_then(Value::as_str),
            field_desc.pattern.map(TextPattern::text)
        );
        assert_eq!(
            field
                .get("color_space")
                .and_then(Value::as_str)
                .map(str::to_owned),
            field_desc.color_space.map(|space| space.to_string())
        );
        assert_eq!(texts_of(field, "flags")?, flag_words(field_desc.flags));
        match field_desc.length {
            Some(length) => {
                let read = member(field, "length")?;
                assert_eq!(member(read, "min")?.as_u64(), Some(u64::from(length.min)));
                assert_eq!(member(read, "max")?.as_u64(), Some(u64::from(length.max)));
            }
            None => assert!(field.get("length").is_none()),
        }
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
                assert_eq!(wide_signed(member(range, "min")?), Some(min));
                assert_eq!(wide_signed(member(range, "max")?), Some(max));
            }
            None => assert!(field.get("range").is_none()),
        }
    }
    Ok(())
}

/// One type at two versions, the same shape; `Versioned` is the type they name.
struct Versioned;
const FIRST: TypeDesc = TypeDesc::structure(
    core::any::TypeId::of::<Versioned>(),
    "demo.versioned",
    1,
    &[],
    None,
);
const SECOND: TypeDesc = TypeDesc::structure(
    core::any::TypeId::of::<Versioned>(),
    "demo.versioned",
    2,
    &[],
    None,
);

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
    let written = u64::from_str_radix(text(&catalog, "fingerprint")?, 16)?;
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
        assert_eq!(texts_of(entry, "aliases")?, desc.aliases, "{name}");
        assert_eq!(
            member(entry, "default")?.as_bool(),
            Some(desc.default_value.is_some())
        );
        assert_eq!(text(entry, "value")?, desc.value_kind.label());
        same_fields(list(entry, "fields")?, desc.fields, name)?;
        let variants = list(entry, "variants")?;
        assert_eq!(variants.len(), desc.variants.len(), "{name}");
        for (variant, variant_desc) in variants.iter().zip(desc.variants) {
            assert_eq!(text(variant, "name")?, variant_desc.name);
            assert_eq!(texts_of(variant, "aliases")?, variant_desc.aliases);
            same_fields(list(variant, "fields")?, variant_desc.fields, name)?;
        }
    }
    assert_eq!(again.finish(), written);

    // The attributes of the editor travel with the level "texts", and only with it.
    let camera = named(entries, "demo.camera")?;
    let fov = &list(camera, "fields")?[1];
    if cfg!(feature = "descriptions") {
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
    let everything = list(named(entries, "demo.everything")?, "fields")?;
    let field = |name: &str| named(everything, name);
    assert_eq!(
        texts_of(field("target")?, "flags")?,
        ["saved", "replicated", "entity_ref"]
    );
    assert_eq!(text(field("target")?, "quantize")?, "net.position");
    let report = list(named(entries, "demo.report")?, "fields")?;
    for (name, flags) in [
        ("object_name", &["saved", "untrusted"][..]),
        ("code", &["saved", "trusted"]),
        ("file", &["saved", "untrusted", "path"]),
    ] {
        assert_eq!(texts_of(named(report, name)?, "flags")?, flags, "{name}");
    }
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

/// The object of `items` whose `name` is `name`: a type of the catalog, or a field.
fn named<'v>(items: &'v [Value], name: &str) -> Result<&'v Value, String> {
    items
        .iter()
        .find(|item| item.get("name").and_then(Value::as_str) == Some(name))
        .ok_or_else(|| format!("no `{name}`"))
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
    let mut first = types.clone();
    first.push(&FIRST);
    let mut second = types.clone();
    second.push(&SECOND);
    assert_ne!(catalog_fingerprint(&first), catalog_fingerprint(&types));
    assert_ne!(catalog_fingerprint(&first), catalog_fingerprint(&second));
    assert_eq!(FIRST.shape_hash, SECOND.shape_hash);
    Ok(())
}

//! The one writer of schemas (docs/design/commandes.md §3.3.1): JSON Schema 2020-12 drawn
//! from the static descriptors of the reflection, built once when the registry is frozen.
//! It reads names, kinds, bounds, units and documentation; it writes the rule of the
//! 64-bit integers (a decimal text unless the declared range fits within ±2⁵³, the same in
//! input and output, on every surface), marks `x-t3dd-untrusted` the text fields of a
//! result whose value comes from data, and accepts the `x-t3dd-*` annotations of the
//! settings. The terminal, MCP, UTCP and OpenAPI all read what it writes.

use serde_json::{Map, Value, json};
use t3dd_reflect::{FieldDesc, FieldFlags, NumericRange, TypeDesc, TypeKind, ValueKind};

/// The dialect of the schemas.
pub const SCHEMA_DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

/// The pattern of a signed 64-bit integer written as a decimal text.
pub const WIDE_INTEGER_PATTERN: &str = "^-?[0-9]{1,19}$";

/// The pattern of an unsigned 64-bit integer written as a decimal text: no sign.
pub const WIDE_UNSIGNED_PATTERN: &str = "^[0-9]{1,20}$";

/// The deepest a schema goes into nested types: a recursive type stops there, its deeper
/// values described as any JSON value. A bound of structure, not of behaviour.
const SCHEMA_DEPTH_MAX: usize = 32;

/// The number of bits of a wide integer.
const WIDE_BITS: u8 = 64;

/// How a schema is written.
#[derive(Clone, Copy, Debug)]
pub struct SchemaStyle {
    /// Whether the documentation of the fields is written (the level "texts").
    pub texts: bool,
}

/// The schema of `desc`.
pub fn schema_of(desc: &'static TypeDesc, style: SchemaStyle) -> Value {
    let mut schema = Writer { style }.type_schema(desc, None, FieldFlags::NONE, None, 0);
    if let Value::Object(map) = &mut schema {
        map.insert("$schema".to_owned(), Value::from(SCHEMA_DIALECT));
    }
    schema
}

/// The text fields of a result type that carry neither `FieldFlags::UNTRUSTED` nor
/// `FieldFlags::TRUSTED`, by their dotted paths: every one is a defect of declaration.
pub fn unclassified_text_fields(desc: &'static TypeDesc) -> Vec<String> {
    let mut paths = Vec::new();
    collect_unclassified(desc, "", FieldFlags::NONE, &mut paths, 0);
    paths
}

fn collect_unclassified(
    desc: &'static TypeDesc,
    prefix: &str,
    carried: FieldFlags,
    out: &mut Vec<String>,
    depth: usize,
) {
    if depth > SCHEMA_DEPTH_MAX {
        return;
    }
    let fields: Vec<&'static FieldDesc> = match desc.kind {
        TypeKind::Struct => desc.fields.iter().collect(),
        TypeKind::Enum => desc
            .variants
            .iter()
            .flat_map(|variant| variant.fields)
            .collect(),
        TypeKind::Tuple | TypeKind::Opaque => {
            if let Some(item) = desc.item() {
                visit_unclassified(item, prefix.to_owned(), carried, out, depth);
            } else if desc.is_wrapper()
                && let Some(field) = desc.fields.first()
            {
                visit_unclassified(field, prefix.to_owned(), carried, out, depth);
            }
            return;
        }
    };
    for field in fields {
        let path = if prefix.is_empty() {
            field.name.to_owned()
        } else {
            format!("{prefix}.{}", field.name)
        };
        visit_unclassified(field, path, FieldFlags::NONE, out, depth);
    }
}

fn visit_unclassified(
    field: &'static FieldDesc,
    path: String,
    carried: FieldFlags,
    out: &mut Vec<String>,
    depth: usize,
) {
    let trust = trust_of(field.flags.union(carried));
    if is_text_kind(field.item_kind) {
        if trust == FieldFlags::NONE {
            out.push(path);
        }
    } else {
        collect_unclassified(field.type_desc(), &path, trust, out, depth + 1);
    }
}

/// The trust flags among `flags`: those an item of a list or of an optional value takes
/// from its field.
fn trust_of(flags: FieldFlags) -> FieldFlags {
    let mut trust = FieldFlags::NONE;
    for flag in [FieldFlags::UNTRUSTED, FieldFlags::TRUSTED] {
        if flags.contains(flag) {
            trust = trust.union(flag);
        }
    }
    trust
}

/// Whether a value of `kind` is a free text an agent could read as an instruction.
fn is_text_kind(kind: ValueKind) -> bool {
    matches!(kind, ValueKind::Text | ValueKind::Name)
}

struct Writer {
    style: SchemaStyle,
}

/// The range a value wrapped by a field takes from it: those of the wrappers around the field
/// (`outer`) and the field's own, intersected. The item of an optional value or of a list, and
/// the field a wrapper holds, are read within it (the reader of the reflection checks them so).
fn entering(
    outer: Option<NumericRange>,
    field: Option<&'static FieldDesc>,
) -> Option<NumericRange> {
    match (outer, field.and_then(|field| field.range)) {
        (Some(outer), Some(own)) => Some(outer.intersect(own)),
        (outer, own) => outer.or(own),
    }
}

impl Writer {
    /// The schema of a value of `desc`, held by `field` when there is one; `outer`: the range
    /// of the wrappers around it (`entering`), which bounds its numbers as its own range does.
    fn type_schema(
        &self,
        desc: &'static TypeDesc,
        field: Option<&'static FieldDesc>,
        carried: FieldFlags,
        outer: Option<NumericRange>,
        depth: usize,
    ) -> Value {
        if depth > SCHEMA_DEPTH_MAX {
            return json!({});
        }
        let kind = field.map_or(desc.value_kind, |field| field.value_kind);
        let trust = trust_of(field.map_or(carried, |field| field.flags.union(carried)));
        let wrapped = entering(outer, field);
        let mut schema = match kind {
            ValueKind::Composite | ValueKind::Relation | ValueKind::TimecodeFormat => {
                self.composite(desc, trust, wrapped, depth)
            }
            ValueKind::List { fixed } => {
                let item = desc.item().map_or_else(
                    || json!({}),
                    |item| self.field_schema(item, trust, wrapped, depth + 1, true),
                );
                let mut list = Map::new();
                list.insert("type".to_owned(), Value::from("array"));
                list.insert("items".to_owned(), item);
                if let Some(count) = fixed {
                    list.insert("minItems".to_owned(), Value::from(count));
                    list.insert("maxItems".to_owned(), Value::from(count));
                }
                Value::Object(list)
            }
            ValueKind::Optional => {
                let inner = desc.item().map_or_else(
                    || json!({}),
                    |item| self.field_schema(item, trust, wrapped, depth + 1, true),
                );
                json!({"anyOf": [inner, {"type": "null"}]})
            }
            scalar => Self::scalar(scalar, field, trust, outer),
        };
        if let (Value::Object(map), Some(field)) = (&mut schema, field) {
            self.annotate(map, field);
        }
        schema
    }

    /// The schema of the value of a field; `item`: the field describes the item of a list
    /// or an optional value (its length does not apply to the item).
    fn field_schema(
        &self,
        field: &'static FieldDesc,
        carried: FieldFlags,
        outer: Option<NumericRange>,
        depth: usize,
        item: bool,
    ) -> Value {
        let mut schema = self.type_schema(field.type_desc(), Some(field), carried, outer, depth);
        if let Value::Object(map) = &mut schema
            && !item
            && let Some(length) = field.length
        {
            let (min, max) = if map.get("type") == Some(&Value::from("array")) {
                ("minItems", "maxItems")
            } else {
                ("minLength", "maxLength")
            };
            map.insert(min.to_owned(), Value::from(length.min));
            map.insert(max.to_owned(), Value::from(length.max));
        }
        schema
    }

    /// The schema of a composite; `wrapped`: the range its wrapped field is read within, when
    /// it is a wrapper.
    fn composite(
        &self,
        desc: &'static TypeDesc,
        trust: FieldFlags,
        wrapped: Option<NumericRange>,
        depth: usize,
    ) -> Value {
        match desc.kind {
            TypeKind::Struct => self.object(desc.fields, depth),
            TypeKind::Tuple if desc.is_wrapper() => desc.fields.first().map_or_else(
                || json!({}),
                |field| self.field_schema(field, trust, wrapped, depth + 1, false),
            ),
            TypeKind::Tuple => self.tuple(desc.fields, depth),
            TypeKind::Enum => {
                let mut choices = Vec::new();
                let mut units = Vec::new();
                for variant in desc.variants {
                    if variant.fields.is_empty() {
                        units.push(Value::from(variant.name));
                        continue;
                    }
                    let body = if variant.is_wrapper() {
                        variant.fields.first().map_or_else(
                            || json!({}),
                            |field| {
                                self.field_schema(field, FieldFlags::NONE, None, depth + 1, false)
                            },
                        )
                    } else if variant.kind == TypeKind::Tuple {
                        self.tuple(variant.fields, depth)
                    } else {
                        self.object(variant.fields, depth)
                    };
                    choices.push(json!({
                        "type": "object",
                        "properties": {variant.name: body},
                        "required": [variant.name],
                        "additionalProperties": false
                    }));
                }
                if !units.is_empty() {
                    choices.insert(0, json!({"enum": units}));
                }
                if choices.len() == 1 {
                    choices.remove(0)
                } else {
                    json!({"oneOf": choices})
                }
            }
            TypeKind::Opaque => json!({}),
        }
    }

    fn tuple(&self, fields: &'static [FieldDesc], depth: usize) -> Value {
        let items: Vec<Value> = fields
            .iter()
            .map(|field| self.field_schema(field, FieldFlags::NONE, None, depth + 1, false))
            .collect();
        json!({"type": "array", "prefixItems": items, "items": false})
    }

    fn object(&self, fields: &'static [FieldDesc], depth: usize) -> Value {
        let mut properties = Map::new();
        for field in fields {
            properties.insert(
                field.name.to_owned(),
                self.field_schema(field, FieldFlags::NONE, None, depth + 1, false),
            );
        }
        json!({"type": "object", "properties": properties, "additionalProperties": false})
    }

    /// The schema of a scalar held by `field`, within the range `outer` of its wrappers: the
    /// reader checks a number against both, and writes a 64-bit integer as a number when
    /// either keeps it within ±2⁵³.
    fn scalar(
        kind: ValueKind,
        field: Option<&'static FieldDesc>,
        trust: FieldFlags,
        outer: Option<NumericRange>,
    ) -> Value {
        let own = field.and_then(|field| field.range);
        let range = entering(outer, field);
        let mut map = Map::new();
        match kind {
            ValueKind::Bool => {
                map.insert("type".to_owned(), Value::from("boolean"));
            }
            ValueKind::Int { bits, signed } => {
                let wide = bits >= WIDE_BITS
                    && ![outer, own]
                        .into_iter()
                        .flatten()
                        .any(NumericRange::within_exact_json_integers);
                if wide {
                    map.insert("type".to_owned(), Value::from("string"));
                    let pattern = if signed {
                        WIDE_INTEGER_PATTERN
                    } else {
                        WIDE_UNSIGNED_PATTERN
                    };
                    map.insert("pattern".to_owned(), Value::from(pattern));
                    map.insert(
                        "x-t3dd-int".to_owned(),
                        Value::from(if signed { "i64" } else { "u64" }),
                    );
                } else {
                    map.insert("type".to_owned(), Value::from("integer"));
                    let bounds = range.unwrap_or_else(|| NumericRange::of_int(bits, signed));
                    insert_bounds(&mut map, bounds);
                }
            }
            ValueKind::Float { .. } => {
                map.insert("type".to_owned(), Value::from("number"));
                if let Some(bounds) = range {
                    insert_bounds(&mut map, bounds);
                }
            }
            ValueKind::WorldPosition => {
                return json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3});
            }
            ValueKind::StableId => {
                map.insert("type".to_owned(), Value::from("string"));
                map.insert(
                    "pattern".to_owned(),
                    Value::from("^[0-9a-f]{16}-[0-9a-f]{16}$"),
                );
            }
            other => {
                map.insert("type".to_owned(), Value::from("string"));
                map.insert("x-t3dd-kind".to_owned(), Value::from(other.label()));
                if let Some(pattern) = field.and_then(|field| field.pattern) {
                    map.insert("pattern".to_owned(), Value::from(pattern));
                }
                if is_text_kind(other) && trust.contains(FieldFlags::UNTRUSTED) {
                    map.insert("x-t3dd-untrusted".to_owned(), Value::from(true));
                }
            }
        }
        Value::Object(map)
    }

    fn annotate(&self, map: &mut Map<String, Value>, field: &'static FieldDesc) {
        if let Some(unit) = field.unit {
            map.insert("x-t3dd-unit".to_owned(), Value::from(unit.as_str()));
        }
        if self.style.texts
            && let Some(doc) = field.texts.doc()
        {
            let doc = doc.trim();
            if !doc.is_empty() {
                map.insert("description".to_owned(), Value::from(doc));
            }
        }
    }
}

fn insert_bounds(map: &mut Map<String, Value>, bounds: NumericRange) {
    let (min, max) = match bounds {
        NumericRange::Signed { min, max } => (Value::from(min), Value::from(max)),
        NumericRange::Unsigned { min, max } => (Value::from(min), Value::from(max)),
        NumericRange::Float { min, max } => (Value::from(min), Value::from(max)),
    };
    map.insert("minimum".to_owned(), min);
    map.insert("maximum".to_owned(), max);
}

/// `schema` made ready to nest in another schema: without its `$schema`, which JSON Schema
/// 2020-12 admits only at the root of a schema resource (Core, §8.1.1).
pub fn nested_schema(mut schema: Value) -> Value {
    if let Value::Object(map) = &mut schema {
        map.remove("$schema");
    }
    schema
}

/// The schema of the envelope `t3dd.result.v1` around a result schema: what MCP gives as
/// `outputSchema`, so that `structuredContent` conforms to it even when failed. The result
/// schema nests without its `$schema`; the envelope carries the dialect at its root.
pub fn envelope_schema(result: Value) -> Value {
    let result = nested_schema(result);
    json!({
        "$schema": SCHEMA_DIALECT,
        "type": "object",
        "properties": {
            "format": {"const": crate::envelope::RESULT_FORMAT},
            "status": {"enum": ["done", "unchanged", "failed", "pending"]},
            "result": {"anyOf": [result, {"type": "null"}]},
            "error": {"anyOf": [{
                "type": "object",
                "properties": {
                    "code": {"type": "string"},
                    "message": {"type": "string"},
                    "hint": {"type": "string"},
                    "field": {"type": "string"},
                    "hint_command": {"type": "string"},
                    "retryable": {"type": "boolean"},
                    "details": {"type": "object"}
                },
                "required": ["code", "message", "retryable", "details"]
            }, {"type": "null"}]},
            "invocation": {"type": "object"},
            "track": {"type": "integer"},
            "applied_at_tick": {"type": ["integer", "null"]},
            "stamp": {"type": ["object", "null"]},
            "undo": {"type": ["object", "null"]},
            "undoable": {"type": "boolean"},
            "job": {"type": ["string", "null"]},
            "dry_run": {"type": "boolean"},
            "warnings": {"type": "array", "items": {"type": "string"}},
            "warnings_dropped": {"type": "integer"},
            "events_after": {"type": "integer"}
        },
        "required": ["format", "status", "result", "error", "invocation"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A type of test with every width of integer the rule reads.
    #[crate::command_result]
    #[reflect(name = "test.wide", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Wide {
        /// A seed: any 64-bit value.
        seed: u64,
        /// A count bounded under 2⁵³: a number.
        #[reflect(range(0..=1000))]
        count: u64,
        /// A small one.
        small: u32,
        /// A name of data.
        #[reflect(untrusted)]
        label: String,
        /// A name of the engine.
        #[reflect(trusted)]
        kind: String,
        /// Names of data, in a list.
        #[reflect(untrusted)]
        tags: Vec<String>,
        /// A text no one classified.
        note: String,
    }

    /// A type of test whose bounds are on fields that wrap the number.
    #[crate::command_args]
    #[reflect(name = "test.wrapped_bounds", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct WrappedBounds {
        /// An optional step, bounded under 2⁵³: a number, as the reader reads it.
        #[reflect(range(0..=1000))]
        step: Option<u64>,
        /// Steps, each bounded under 2⁵³.
        #[reflect(range(0..=1000))]
        steps: Vec<u64>,
        /// An optional seed: any 64-bit value, a text.
        seed: Option<u64>,
    }

    /// Whether `schema` holds `$schema` anywhere below its root.
    fn nests_dialect(schema: &Value) -> bool {
        let below = |value: &Value| match value {
            Value::Object(map) => map.contains_key("$schema") || nests_dialect(value),
            Value::Array(_) => nests_dialect(value),
            _ => false,
        };
        match schema {
            Value::Object(map) => map.values().any(below),
            Value::Array(items) => items.iter().any(below),
            _ => false,
        }
    }

    #[test]
    fn wrapped_values_keep_the_bounds_of_their_field() {
        let schema = schema_of(
            <WrappedBounds as t3dd_reflect::Reflected>::TYPE_DESC,
            SchemaStyle { texts: false },
        );
        let properties = &schema["properties"];
        let step = &properties["step"]["anyOf"][0];
        assert_eq!(step["type"], "integer", "{schema}");
        assert_eq!(
            (step["minimum"].clone(), step["maximum"].clone()),
            (0.into(), 1000.into())
        );
        assert_eq!(properties["step"]["anyOf"][1]["type"], "null");
        let item = &properties["steps"]["items"];
        assert_eq!(item["type"], "integer", "{schema}");
        assert_eq!(item["maximum"], 1000);
        assert_eq!(properties["seed"]["anyOf"][0]["type"], "string");
        assert_eq!(properties["seed"]["anyOf"][0]["x-t3dd-int"], "u64");
        // What the schema says is what the reader reads.
        let desc = <WrappedBounds as t3dd_reflect::Reflected>::TYPE_DESC;
        let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string());
        for (text, accepted) in [
            (
                r#"{"step": 1, "steps": [2, 3], "seed": "18446744073709551615"}"#,
                true,
            ),
            (r#"{"step": null}"#, true),
            (r#"{"step": 1001}"#, false),
            (r#"{"step": "1"}"#, false),
            (r#"{"steps": [1001]}"#, false),
        ] {
            let value: Value = serde_json::from_str(text).unwrap_or_default();
            assert_eq!(
                validator
                    .as_ref()
                    .map(|validator| validator.is_valid(&value)),
                Ok(accepted),
                "{text}"
            );
            assert_eq!(reads(desc, text), accepted, "reader: {text}");
        }
    }

    /// Whether the reader of the gate reads `text` as a value of `desc`.
    fn reads(desc: &'static TypeDesc, text: &str) -> bool {
        use serde::de::DeserializeSeed;
        let Some(make) = desc.default_value else {
            return false;
        };
        let mut target = make();
        let mut deserializer = serde_json::Deserializer::from_str(text);
        let mut seed = t3dd_reflect::ReflectSeed::new(
            target.as_mut(),
            t3dd_reflect::UnknownFields::Refuse,
            t3dd_reflect::NameRule::LookupOnly,
        );
        (&mut seed).deserialize(&mut deserializer).is_ok() && deserializer.end().is_ok()
    }

    #[test]
    fn nested_schemas_carry_no_dialect() {
        let result = schema_of(
            <Wide as t3dd_reflect::Reflected>::TYPE_DESC,
            SchemaStyle { texts: false },
        );
        assert_eq!(result["$schema"], SCHEMA_DIALECT);
        let envelope = envelope_schema(result);
        assert_eq!(envelope["$schema"], SCHEMA_DIALECT);
        assert!(!nests_dialect(&envelope), "{envelope}");
        assert!(nested_schema(envelope).get("$schema").is_none());
    }

    #[test]
    fn wide_integers_are_texts_unless_bounded() {
        let schema = schema_of(
            <Wide as t3dd_reflect::Reflected>::TYPE_DESC,
            SchemaStyle { texts: false },
        );
        assert_eq!(schema["properties"]["seed"]["type"], "string");
        assert_eq!(schema["properties"]["seed"]["x-t3dd-int"], "u64");
        assert_eq!(schema["properties"]["count"]["type"], "integer");
        assert_eq!(schema["properties"]["count"]["maximum"], 1000);
        assert_eq!(schema["properties"]["small"]["maximum"], u32::MAX);
        assert_eq!(schema["$schema"], SCHEMA_DIALECT);
    }

    #[test]
    fn untrusted_marks_only_flagged_fields() {
        let schema = schema_of(
            <Wide as t3dd_reflect::Reflected>::TYPE_DESC,
            SchemaStyle { texts: true },
        );
        let properties = &schema["properties"];
        assert_eq!(properties["label"]["x-t3dd-untrusted"], true);
        assert_eq!(properties["tags"]["items"]["x-t3dd-untrusted"], true);
        for name in ["seed", "kind", "note"] {
            assert!(properties[name].get("x-t3dd-untrusted").is_none(), "{name}");
        }
        assert_eq!(
            unclassified_text_fields(<Wide as t3dd_reflect::Reflected>::TYPE_DESC),
            ["note"]
        );
    }
}

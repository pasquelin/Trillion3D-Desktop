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
    let mut schema = Writer { style }.type_schema(desc, None, FieldFlags::NONE, 0);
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

impl Writer {
    fn type_schema(
        &self,
        desc: &'static TypeDesc,
        field: Option<&'static FieldDesc>,
        carried: FieldFlags,
        depth: usize,
    ) -> Value {
        if depth > SCHEMA_DEPTH_MAX {
            return json!({});
        }
        let kind = field.map_or(desc.value_kind, |field| field.value_kind);
        let trust = trust_of(field.map_or(carried, |field| field.flags.union(carried)));
        let mut schema = match kind {
            ValueKind::Composite | ValueKind::Relation | ValueKind::TimecodeFormat => {
                self.composite(desc, trust, depth)
            }
            ValueKind::List { fixed } => {
                let item = desc.item().map_or_else(
                    || json!({}),
                    |item| self.field_schema(item, trust, depth + 1, true),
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
                    |item| self.field_schema(item, trust, depth + 1, true),
                );
                json!({"anyOf": [inner, {"type": "null"}]})
            }
            scalar => Self::scalar(scalar, field, trust),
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
        depth: usize,
        item: bool,
    ) -> Value {
        let mut schema = self.type_schema(field.type_desc(), Some(field), carried, depth);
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

    fn composite(&self, desc: &'static TypeDesc, trust: FieldFlags, depth: usize) -> Value {
        match desc.kind {
            TypeKind::Struct => self.object(desc.fields, depth),
            TypeKind::Tuple if desc.is_wrapper() => desc.fields.first().map_or_else(
                || json!({}),
                |field| self.field_schema(field, trust, depth + 1, false),
            ),
            TypeKind::Tuple => {
                let items: Vec<Value> = desc
                    .fields
                    .iter()
                    .map(|field| self.field_schema(field, FieldFlags::NONE, depth + 1, false))
                    .collect();
                json!({"type": "array", "prefixItems": items, "items": false})
            }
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
                            |field| self.field_schema(field, FieldFlags::NONE, depth + 1, false),
                        )
                    } else if variant.kind == TypeKind::Tuple {
                        let items: Vec<Value> = variant
                            .fields
                            .iter()
                            .map(|field| {
                                self.field_schema(field, FieldFlags::NONE, depth + 1, false)
                            })
                            .collect();
                        json!({"type": "array", "prefixItems": items, "items": false})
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

    fn object(&self, fields: &'static [FieldDesc], depth: usize) -> Value {
        let mut properties = Map::new();
        for field in fields {
            properties.insert(
                field.name.to_owned(),
                self.field_schema(field, FieldFlags::NONE, depth + 1, false),
            );
        }
        json!({"type": "object", "properties": properties, "additionalProperties": false})
    }

    fn scalar(kind: ValueKind, field: Option<&'static FieldDesc>, trust: FieldFlags) -> Value {
        let range = field.and_then(|field| field.range);
        let mut map = Map::new();
        match kind {
            ValueKind::Bool => {
                map.insert("type".to_owned(), Value::from("boolean"));
            }
            ValueKind::Int { bits, signed } => {
                let wide = bits >= WIDE_BITS
                    && !range.is_some_and(NumericRange::within_exact_json_integers);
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

/// The schema of the envelope `t3dd.result.v1` around a result schema: what MCP gives as
/// `outputSchema`, so that `structuredContent` conforms to it even when failed.
pub fn envelope_schema(result: Value) -> Value {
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
            "events_after": {"type": "integer"}
        },
        "required": ["format", "status", "result", "error", "invocation"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflected::reflected_struct;

    reflected_struct! {
        /// A type of test with every width of integer the rule reads.
        struct Wide = "test.wide" {
            /// A seed: any 64-bit value.
            seed: u64,
            /// A count bounded under 2⁵³: a number.
            count: u64 [.with_range(NumericRange::Unsigned { min: 0, max: 1000 })],
            /// A small one.
            small: u32,
            /// A name of data.
            label: String [.with_flags(FieldFlags::UNTRUSTED)],
            /// A name of the engine.
            kind: String [.with_flags(FieldFlags::TRUSTED)],
            /// Names of data, in a list.
            tags: Vec<String> [.with_flags(FieldFlags::UNTRUSTED)],
            /// A text no one classified.
            note: String,
        }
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

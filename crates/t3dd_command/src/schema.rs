//! The one writer of schemas (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.3.1): JSON Schema 2020-12 drawn
//! from the static descriptors of the reflection, built once when the registry is frozen.
//! It reads names, kinds, bounds, units and documentation; it writes the rule of the
//! 64-bit integers (a decimal text unless the declared range fits within ±2⁵³, the same in
//! input and output, on every surface), marks `x-t3dd-untrusted` the text fields of a
//! result whose value comes from data, and accepts the `x-t3dd-*` annotations of the
//! settings. In a schema of arguments, it writes the `default` of every field that has one,
//! read from the starting value of its type. The terminal, MCP, UTCP and OpenAPI all read
//! what it writes.

use serde_json::{Map, Value, json};
use t3dd_reflect::{
    FieldDesc, FieldFlags, NumericRange, TypeDesc, TypeKind, ValueKind, ValueToSerde,
};

use crate::decl::CommandDecl;
use crate::value::{PlaceKind, ValueSlots};

/// The dialect of the schemas.
pub const SCHEMA_DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

/// The pattern of a signed 64-bit integer written as a decimal text.
pub const WIDE_INTEGER_PATTERN: &str = "^-?[0-9]{1,19}$";

/// The pattern of an unsigned 64-bit integer written as a decimal text: no sign.
pub const WIDE_UNSIGNED_PATTERN: &str = "^[0-9]{1,20}$";

/// The mark of a text field whose value comes from data, never trusted
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.4): its writer here, its readers on the surfaces.
pub const UNTRUSTED_MARK: &str = "x-t3dd-untrusted";

/// The mark of the kind of a value a schema writes as a string (a text, a name, a key…), its
/// label that of `t3dd_reflect::ValueKind::label`: its writer here, its readers in the tools.
pub const VALUE_KIND_MARK: &str = "x-t3dd-kind";

/// The kind `VALUE_KIND_MARK` gives a place of a value whose type the call names
/// (`ValueText`): any JSON, read once a sibling argument names its type.
pub const VALUE_PLACE_KIND: &str = "value";

/// Fixed (format): the depth of the types of the arguments and results of a command, the
/// deepest the schema and the search for a path go: a recursive type stops there, its deeper
/// values described by the schema as any JSON value, and a game action whose arguments go
/// deeper is refused at its registration. A limit of the catalogue it publishes, not a cost.
pub(crate) const TYPE_DEPTH_MAX: usize = 32;

/// Fixed (format): the bits of a wide integer, the rule of the integers of 64 bits of the
/// schema, narrowed exactly at compile time.
const WIDE_BITS: u8 = t3dd_base::exact_u8_of_u32(u64::BITS);

/// How a schema is written.
#[derive(Clone, Copy, Debug)]
pub struct SchemaStyle {
    /// Whether the documentation of the fields is written (the level "texts").
    pub texts: bool,
}

/// The schema of `desc`.
pub fn schema_of(desc: &'static TypeDesc, style: SchemaStyle) -> Value {
    let mut schema =
        Writer { style }.type_schema(desc, None, FieldFlags::NONE, Within::default(), 0);
    if let Value::Object(map) = &mut schema {
        map.insert("$schema".to_owned(), Value::from(SCHEMA_DIALECT));
    }
    schema
}

/// The schema of the arguments of `decl`: that of `schema_of`, and the `default` of each field
/// that has one, read from the value a call starts
/// from (a field it does not give keeps its value there). A field a call must give (its
/// starting value is refused by its own bounds) has none and is listed in `required`; no
/// `default` contradicts the schema it is written in. A result has no default: it is not read
/// from a call.
pub(crate) fn args_schema_of(decl: &'static CommandDecl, style: SchemaStyle) -> Value {
    let mut schema = schema_of(decl.args, style);
    if let Some(make) = decl.args.default_value
        && let Ok(mut starting) = serde_json::to_value(ValueToSerde(make().as_ref()))
    {
        // Its places as a client writes them: an absent value, or arguments that give none.
        // Places out of reach are refused when the set is registered.
        ValueSlots::of(decl.args)
            .unwrap_or_default()
            .as_objects(&mut starting);
        // The whole starting value read once: the reader checks field by field, so each
        // field it takes needs no reading of its own; only a refusal is probed field by
        // field.
        let whole = crate::gate::read_args(decl, &starting.to_string()).is_ok();
        write_defaults(decl, &mut schema, &starting, &mut Vec::new(), whole);
    }
    schema
}

/// Writes, on each property of `schema`, the `default` its field takes from `starting`, the
/// value written the way a call reads it; within the properties that are objects in turn.
/// `path`: the names from the arguments to `schema`; `taken`: the reader took the whole
/// starting value. A field whose starting value is absent (`null`: an optional value with
/// none) or of another type than its schema says has no default; one refused by the reader of
/// the gate when given alone has none either, and is listed in `required`: a call gives it.
fn write_defaults(
    decl: &'static CommandDecl,
    schema: &mut Value,
    starting: &Value,
    path: &mut Vec<String>,
    taken: bool,
) {
    if path.len() > TYPE_DEPTH_MAX {
        return;
    }
    let (Some(properties), Value::Object(values)) = (
        schema.get_mut("properties").and_then(Value::as_object_mut),
        starting,
    ) else {
        return;
    };
    let mut required = Vec::new();
    for (name, property) in properties.iter_mut() {
        let Some(value) = values.get(name).filter(|value| !value.is_null()) else {
            continue;
        };
        path.push(name.clone());
        write_defaults(decl, property, value, path, taken);
        // Of another type than its schema (a value the wire writes otherwise, as the
        // arguments nested in a call): neither a default nor a field a call must give.
        if of_its_type(property, value) {
            if taken || read_alone(decl, path, value) {
                if let Value::Object(map) = property {
                    map.insert("default".to_owned(), value.clone());
                }
            } else {
                required.push(Value::from(name.as_str()));
            }
        }
        path.pop();
    }
    if !required.is_empty()
        && let Value::Object(map) = schema
    {
        map.insert("required".to_owned(), Value::Array(required));
    }
}

/// Whether `value` is of the JSON type `schema` says, when it says one.
fn of_its_type(schema: &Value, value: &Value) -> bool {
    match schema.get("type").and_then(Value::as_str) {
        Some("string") => value.is_string(),
        Some("integer") => value.is_i64() || value.is_u64(),
        Some("number") => value.is_number(),
        Some("boolean") => value.is_boolean(),
        Some("array") => value.is_array(),
        Some("object") => value.is_object(),
        _ => true,
    }
}

/// Whether the reader of the gate takes `value` for the field at `path`, given alone: the
/// same bounds, lengths and patterns as a call, by the one reader.
fn read_alone(decl: &'static CommandDecl, path: &[String], value: &Value) -> bool {
    let mut call = value.clone();
    for name in path.iter().rev() {
        let mut map = Map::new();
        map.insert(name.clone(), call);
        call = Value::Object(map);
    }
    crate::gate::read_args(decl, &call.to_string()).is_ok()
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
    // A place of a value is never trusted, whatever its field says.
    if depth > TYPE_DEPTH_MAX || PlaceKind::of(desc).is_some() {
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
    if PlaceKind::of(field.type_desc()).is_some() {
        return;
    }
    let trust = trust_of(field.flags.with(carried));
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
            trust = trust.with(flag);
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
/// (`outer`) and the field's own, intersected, as the reader enters a wrapper.
fn entering(
    outer: Option<NumericRange>,
    field: Option<&'static FieldDesc>,
) -> Option<NumericRange> {
    match (outer, field.and_then(|field| field.range)) {
        (Some(outer), Some(own)) => Some(outer.intersect(own)),
        (outer, own) => outer.or(own),
    }
}

/// Where a value is read: what the reader of the gate checks it against besides its own
/// type, so that the schema says the same.
#[derive(Clone, Copy, Default)]
struct Within {
    /// The ranges of the wrappers around the field, intersected (`entering`).
    outer: Option<NumericRange>,
    /// When the value is the item of an optional value or of a list: the field of that
    /// optional value or list. Its range and its pattern apply to the item, and its kind of
    /// item refines the item's kind (a key of text, a time code and its format).
    holder: Option<&'static FieldDesc>,
}

impl Writer {
    /// The schema of a value of `desc`, held by `field` when there is one, read `within`.
    fn type_schema(
        &self,
        desc: &'static TypeDesc,
        field: Option<&'static FieldDesc>,
        carried: FieldFlags,
        within: Within,
        depth: usize,
    ) -> Value {
        if depth > TYPE_DEPTH_MAX {
            return json!({});
        }
        if let Some(place) = PlaceKind::of(desc) {
            // A place: any JSON, never trusted (a result says what data holds); or the object
            // of the arguments of the command a batch or a call names.
            let mut schema = match place {
                PlaceKind::Value => {
                    json!({VALUE_KIND_MARK: VALUE_PLACE_KIND, UNTRUSTED_MARK: true})
                }
                PlaceKind::Args => json!({"type": "object"}),
            };
            if let (Value::Object(map), Some(field)) = (&mut schema, field) {
                self.annotate(map, field);
            }
            return schema;
        }
        let own_kind = field.map_or(desc.value_kind, |field| field.value_kind);
        let kind = within
            .holder
            .map_or(own_kind, |holder| own_kind.refined_by(holder.item_kind));
        let trust = trust_of(field.map_or(carried, |field| field.flags.with(carried)));
        // The field whose range and pattern apply: the holder of an item, else its own.
        let bounding = within.holder.or(field);
        let items = Within {
            outer: within.outer,
            holder: bounding,
        };
        let mut schema = match kind {
            ValueKind::Composite | ValueKind::Relation | ValueKind::TimecodeFormat => {
                self.composite(desc, trust, entering(within.outer, bounding), depth)
            }
            ValueKind::List { fixed } => {
                let item = desc.item().map_or_else(
                    || json!({}),
                    |item| self.field_schema(item, trust, items, depth + 1, true),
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
                    |item| self.field_schema(item, trust, items, depth + 1, true),
                );
                json!({"anyOf": [inner, {"type": "null"}]})
            }
            scalar => Self::scalar(scalar, bounding, trust, within.outer),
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
        within: Within,
        depth: usize,
        item: bool,
    ) -> Value {
        let mut schema = self.type_schema(field.type_desc(), Some(field), carried, within, depth);
        if let Value::Object(map) = &mut schema
            && !item
            && let Some(length) = field.length
        {
            // Past every optional value, as the reader counts: the items of a list, the
            // characters of a text. Neither keyword bears on `null`.
            let mut held = field.type_desc();
            while held.value_kind == ValueKind::Optional
                && let Some(inside) = held.item()
            {
                held = inside.type_desc();
            }
            let (min, max) = if matches!(held.value_kind, ValueKind::List { .. }) {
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
                |field| {
                    let within = Within {
                        outer: wrapped,
                        holder: None,
                    };
                    self.field_schema(field, trust, within, depth + 1, false)
                },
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
                                self.field_schema(
                                    field,
                                    FieldFlags::NONE,
                                    Within::default(),
                                    depth + 1,
                                    false,
                                )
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
            .map(|field| {
                self.field_schema(field, FieldFlags::NONE, Within::default(), depth + 1, false)
            })
            .collect();
        // Closed by its count, not by `items: false`: the same meaning in JSON Schema 2020-12,
        // and the model of the reference client of UTCP refuses a boolean `items`.
        let count = items.len();
        json!({"type": "array", "prefixItems": items, "minItems": count, "maxItems": count})
    }

    fn object(&self, fields: &'static [FieldDesc], depth: usize) -> Value {
        let mut properties = Map::new();
        for field in fields {
            properties.insert(
                field.name.to_owned(),
                self.field_schema(field, FieldFlags::NONE, Within::default(), depth + 1, false),
            );
        }
        json!({"type": "object", "properties": properties, "additionalProperties": false})
    }

    /// The schema of a scalar whose range and pattern are those of `field` (the field that
    /// holds it, or the holder of the item it is), within the range `outer` of its wrappers:
    /// the reader checks a number against both, and writes a 64-bit integer as a number when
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
                // One coordinate per axis of the maths, each checked by the reader against
                // the bounds.
                let mut coordinate = Map::new();
                coordinate.insert("type".to_owned(), Value::from("number"));
                if let Some(bounds) = range {
                    insert_bounds(&mut coordinate, bounds);
                }
                return json!({
                    "type": "array",
                    "items": coordinate,
                    "minItems": t3dd_math::AXES,
                    "maxItems": t3dd_math::AXES,
                });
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
                map.insert(VALUE_KIND_MARK.to_owned(), Value::from(other.label()));
                if let Some(pattern) = field.and_then(|field| field.pattern) {
                    map.insert("pattern".to_owned(), Value::from(pattern.text()));
                }
                if is_text_kind(other) && trust.contains(FieldFlags::UNTRUSTED) {
                    map.insert(UNTRUSTED_MARK.to_owned(), Value::from(true));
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
    // The argument of the command that reads an outcome again, written once; the keys and the
    // statuses the writer of the envelope writes, read where they are written.
    let invocation = crate::registry::AFTER_PENDING_ARGUMENT;
    use crate::catalog::WAY_BACK_KEY;
    use crate::envelope::{
        CODE_KEY, DRY_RUN_KEY, ERROR_KEY, FORMAT_KEY, MESSAGE_KEY, RESULT_KEY, STATUS_KEY, Status,
        WARNINGS_DROPPED_KEY, WARNINGS_KEY,
    };
    let statuses = Status::ALL.map(Status::as_str);
    json!({
        "$schema": SCHEMA_DIALECT,
        "type": "object",
        "properties": {
            (FORMAT_KEY): {"const": crate::envelope::RESULT_FORMAT},
            (STATUS_KEY): {"enum": statuses},
            (RESULT_KEY): {"anyOf": [result, {"type": "null"}]},
            (ERROR_KEY): {"anyOf": [{
                "type": "object",
                "properties": {
                    (CODE_KEY): {"type": "string"},
                    // The message and the hint may cite a value that comes from data (a line
                    // of a file, a name in a scene): never trusted (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.12.2).
                    (MESSAGE_KEY): {"type": "string", UNTRUSTED_MARK: true},
                    "hint": {"type": "string", UNTRUSTED_MARK: true},
                    "field": {"type": "string"},
                    "hint_command": {"type": "string"},
                    "retryable": {"type": "boolean"},
                    // The end of the error output of a provider outside the host: its own text,
                    // never trusted (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1).
                    "details": {
                        "type": "object",
                        "properties": {
                            (ERROR_TAIL_DETAIL): {"type": "string", UNTRUSTED_MARK: true}
                        }
                    }
                },
                "required": [CODE_KEY, MESSAGE_KEY, "retryable", "details"]
            }, {"type": "null"}]},
            "invocation": {"type": "object"},
            "track": {"type": "integer"},
            "applied_at_tick": {"type": ["integer", "null"]},
            "stamp": {"type": ["object", "null"]},
            "undo": {"type": ["object", "null"]},
            "undoable": {"type": "boolean"},
            // How what the call took away comes back (§3.5.2): a reason may cite data, as a hint.
            (WAY_BACK_KEY): {"type": ["object", "null"], UNTRUSTED_MARK: true},
            "job": {"type": ["string", "null"]},
            (DRY_RUN_KEY): {"type": "boolean"},
            (WARNINGS_KEY): {"type": "array", "items": {"type": "string"}},
            (WARNINGS_DROPPED_KEY): {"type": "integer"},
            "events_after": {"type": "integer"},
            "answer_follows": {"type": "boolean"},
            // The help of a `pending` whose end is an event (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3): the command
            // that reads the outcome again, and its arguments, the number of the call as text.
            // The registry writes the text from the name the module declares and that number;
            // marked as every hint is, never trusted.
            "hint": {"type": "string", UNTRUSTED_MARK: true},
            "hint_command": {"type": "string"},
            "hint_args": {
                "type": "object",
                "properties": {invocation: {"type": "string"}},
                "required": [invocation]
            }
        },
        "required": [FORMAT_KEY, STATUS_KEY, RESULT_KEY, ERROR_KEY, "invocation"]
    })
}

/// Fixed (format): the detail of an error that carries the end of the error output of a
/// provider outside the host (`command.provider_failed`), marked not to trust in the schema of
/// the envelope.
pub(crate) const ERROR_TAIL_DETAIL: &str = "error_tail";

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;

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

    /// Texts whose pattern and refinement are on fields that wrap the text.
    #[crate::command_args]
    #[reflect(name = "test.wrapped_texts", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct WrappedTexts {
        /// An optional name in lower case.
        #[reflect(pattern = "^[a-z]+$")]
        name: Option<String>,
        /// Names in lower case.
        #[reflect(pattern = "^[a-z]+$")]
        names: Vec<String>,
        /// An optional key of text.
        #[reflect(text_key)]
        key: Option<String>,
    }

    /// A wrapper of an optional number, bounded inside.
    #[crate::command_args]
    #[reflect(name = "test.limit", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Limit(#[reflect(range(0..=500))] Option<u64>);

    /// A wrapper bounded outside too: its number is read within both bounds.
    #[crate::command_args]
    #[reflect(name = "test.wrapped_limit", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct WrappedLimit {
        /// The limit, bounded around the wrapper.
        #[reflect(range(100..=1000))]
        limit: Limit,
    }

    /// Whether the schema of `desc` and the reader of the gate say the same of each text of
    /// `cases`, and what each is expected to say.
    fn agree(desc: &'static TypeDesc, schema: &Value, cases: &[(&str, bool)]) {
        let validator = jsonschema::validator_for(schema).map_err(|error| error.to_string());
        for (text, accepted) in cases {
            let value: Value = serde_json::from_str(text).unwrap_or_default();
            assert_eq!(
                validator
                    .as_ref()
                    .map(|validator| validator.is_valid(&value)),
                Ok(*accepted),
                "schema: {text}: {schema}"
            );
            assert_eq!(reads(desc, text), *accepted, "reader: {text}");
        }
    }

    #[test]
    fn wrapped_texts_keep_the_pattern_and_kind_of_their_field() {
        let desc = <WrappedTexts as t3dd_reflect::Reflected>::TYPE_DESC;
        let schema = schema_of(desc, SchemaStyle { texts: false });
        let properties = &schema["properties"];
        assert_eq!(
            properties["name"]["anyOf"][0]["pattern"], "^[a-z]+$",
            "{schema}"
        );
        assert_eq!(
            properties["names"]["items"]["pattern"], "^[a-z]+$",
            "{schema}"
        );
        assert_eq!(
            properties["key"]["anyOf"][0][VALUE_KIND_MARK],
            ValueKind::TextKey.label(),
            "{schema}"
        );
        agree(
            desc,
            &schema,
            &[
                (r#"{"name": "rose"}"#, true),
                (r#"{"name": "Rose"}"#, false),
                (r#"{"name": null}"#, true),
                (r#"{"names": ["rose", "lily"]}"#, true),
                (r#"{"names": ["rose", "Lily"]}"#, false),
            ],
        );
    }

    /// Lists and texts under optional values, bounded by a length.
    #[crate::command_args]
    #[reflect(name = "test.bounded_lengths", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct BoundedLengths {
        /// At most two numbers, or none.
        #[reflect(length(1..=2))]
        numbers: Option<Vec<u32>>,
        /// At most two characters, or none.
        #[reflect(length(1..=2))]
        text: Option<String>,
    }

    #[test]
    fn the_length_of_an_optional_list_counts_its_items() {
        let desc = <BoundedLengths as t3dd_reflect::Reflected>::TYPE_DESC;
        let schema = schema_of(desc, SchemaStyle { texts: false });
        let numbers = &schema["properties"]["numbers"];
        assert_eq!(numbers["maxItems"], 2, "{schema}");
        assert!(numbers.get("maxLength").is_none(), "{schema}");
        agree(
            desc,
            &schema,
            &[
                (r#"{"numbers": [1, 2]}"#, true),
                (r#"{"numbers": [1, 2, 3]}"#, false),
                (r#"{"numbers": null, "text": null}"#, true),
                (r#"{"text": "ab"}"#, true),
                (r#"{"text": "abc"}"#, false),
            ],
        );
    }

    /// Two numbers in a row: a tuple.
    #[crate::command_args]
    #[reflect(name = "test.span", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Span(f32, f32);

    /// A tuple, and a list of tuples.
    #[crate::command_args]
    #[reflect(name = "test.spans", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Spans {
        /// One span.
        span: Span,
        /// Several.
        spans: Vec<Span>,
    }

    #[test]
    fn a_tuple_is_closed_by_its_count_never_by_items_false() {
        let desc = <Spans as t3dd_reflect::Reflected>::TYPE_DESC;
        let schema = schema_of(desc, SchemaStyle { texts: false });
        for tuple in [
            &schema["properties"]["span"],
            &schema["properties"]["spans"]["items"],
        ] {
            assert_eq!(tuple["type"], "array", "{schema}");
            assert_eq!(tuple["prefixItems"].as_array().map(Vec::len), Some(2));
            assert_eq!(
                (tuple["minItems"].clone(), tuple["maxItems"].clone()),
                (2.into(), 2.into())
            );
            // The model of the reference client of UTCP refuses `items: false`.
            assert!(tuple.get("items").is_none(), "{schema}");
        }
        agree(
            desc,
            &schema,
            &[
                (
                    r#"{"span": [1.0, 2.0], "spans": [[0.0, 1.0], [2.0, 3.0]]}"#,
                    true,
                ),
                (r#"{"span": [1.0]}"#, false),
                (r#"{"span": [1.0, 2.0, 3.0]}"#, false),
                (r#"{"spans": [[0.0, 1.0, 2.0]]}"#, false),
                (r#"{"span": [1.0, "two"]}"#, false),
            ],
        );
    }

    /// A position in the world, bounded.
    #[crate::command_args]
    #[reflect(name = "test.placed", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Placed {
        /// Where, each coordinate within ten meters of the origin.
        #[reflect(range(-10.0..=10.0))]
        at: t3dd_math::WorldPosition,
    }

    #[test]
    fn a_bounded_position_keeps_its_bounds() {
        let desc = <Placed as t3dd_reflect::Reflected>::TYPE_DESC;
        let schema = schema_of(desc, SchemaStyle { texts: false });
        let coordinate = &schema["properties"]["at"]["items"];
        // The published format: a world position is a list of exactly three numbers, written
        // out here so that the schema cannot change with the axes of the maths unseen.
        assert_eq!(schema["properties"]["at"]["minItems"], 3, "{schema}");
        assert_eq!(schema["properties"]["at"]["maxItems"], 3, "{schema}");
        assert_eq!(coordinate["type"], "number", "{schema}");
        assert_eq!(coordinate["minimum"], -10.0, "{schema}");
        assert_eq!(coordinate["maximum"], 10.0, "{schema}");
        agree(
            desc,
            &schema,
            &[
                (r#"{"at": [1.0, -2.5, 10.0]}"#, true),
                (r#"{"at": [1.0, 2.0, 11.0]}"#, false),
                (r#"{"at": [-10.5, 0.0, 0.0]}"#, false),
                (r#"{"at": [1.0, 2.0]}"#, false),
            ],
        );
    }

    #[test]
    fn a_wrapper_of_an_option_reads_within_both_bounds() {
        let desc = <WrappedLimit as t3dd_reflect::Reflected>::TYPE_DESC;
        let schema = schema_of(desc, SchemaStyle { texts: false });
        let inner = &schema["properties"]["limit"]["anyOf"][0];
        assert_eq!(inner["type"], "integer", "{schema}");
        assert_eq!(
            (inner["minimum"].clone(), inner["maximum"].clone()),
            (100.into(), 500.into())
        );
        agree(
            desc,
            &schema,
            &[
                (r#"{"limit": 300}"#, true),
                (r#"{"limit": null}"#, true),
                (r#"{"limit": 50}"#, false),
                (r#"{"limit": 700}"#, false),
            ],
        );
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
        agree(
            <WrappedBounds as t3dd_reflect::Reflected>::TYPE_DESC,
            &schema,
            &[
                (
                    r#"{"step": 1, "steps": [2, 3], "seed": "18446744073709551615"}"#,
                    true,
                ),
                (r#"{"step": null}"#, true),
                (r#"{"step": 1001}"#, false),
                (r#"{"step": "1"}"#, false),
                (r#"{"steps": [1001]}"#, false),
            ],
        );
    }

    /// Bounds and lengths on what an optional value or a list holds.
    #[crate::command_args]
    #[reflect(name = "test.held_bounds", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    struct HeldBounds {
        /// One or two counts.
        #[reflect(length(1..=2))]
        counts: Option<Vec<u32>>,
        /// A text of one or two characters.
        #[reflect(length(1..=2))]
        mark: Option<String>,
        /// A limit, bounded around its wrapper.
        #[reflect(range(100..=1000))]
        limit: Option<Limit>,
        /// Several.
        #[reflect(range(100..=1000))]
        limits: Vec<Limit>,
    }

    #[test]
    fn what_an_optional_value_or_a_list_holds_keeps_its_bounds() {
        let desc = <HeldBounds as t3dd_reflect::Reflected>::TYPE_DESC;
        let schema = schema_of(desc, SchemaStyle { texts: false });
        agree(
            desc,
            &schema,
            &[
                (r#"{"counts": [1, 2]}"#, true),
                (r#"{"counts": null}"#, true),
                (r#"{"counts": []}"#, false),
                (r#"{"counts": [1, 2, 3]}"#, false),
                (r#"{"mark": "ab"}"#, true),
                (r#"{"mark": "abc"}"#, false),
                (r#"{"limit": 300}"#, true),
                (r#"{"limit": 50}"#, false),
                (r#"{"limits": [300, 700]}"#, false),
            ],
        );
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
        // The result schema, the only one the envelope nests; every other nesting is checked
        // over the whole OpenAPI document (tests/catalog.rs).
        let nested = &envelope["properties"]["result"]["anyOf"][0];
        assert_eq!(nested["properties"]["seed"]["type"], "string", "{envelope}");
        assert!(nested.get("$schema").is_none(), "{envelope}");
        assert!(nested_schema(envelope).get("$schema").is_none());
    }

    #[test]
    fn error_message_and_hint_are_untrusted_in_the_envelope() {
        let envelope = envelope_schema(json!({"type": "object"}));
        let error = &envelope["properties"]["error"]["anyOf"][0]["properties"];
        assert_eq!(error["message"]["x-t3dd-untrusted"], true, "{envelope}");
        assert_eq!(error["hint"]["x-t3dd-untrusted"], true, "{envelope}");
        assert!(error["code"].get("x-t3dd-untrusted").is_none());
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

    /// Arguments with defaults of every kind, and one without.
    #[crate::command_args]
    #[reflect(name = "test.defaults", default)]
    #[derive(Clone, Debug, PartialEq)]
    struct Defaults {
        /// A count that starts at 3.
        #[reflect(range(0..=10))]
        count: u32,
        /// A seed that starts at a value past 2⁵³: written as a text.
        seed: u64,
        /// A name that starts as `main`.
        name: String,
        /// Nothing until given: no default.
        limit: Option<u32>,
        /// Nested values, each with its own default.
        inner: Limit,
        /// A structure within.
        nested: WrappedLimit,
        /// A key a call must give: its starting value is refused by its own bounds.
        #[reflect(length(1..=16))]
        key: String,
    }

    impl Default for Defaults {
        fn default() -> Self {
            Self {
                count: 3,
                seed: u64::MAX,
                name: "main".to_owned(),
                limit: None,
                inner: Limit(Some(7)),
                nested: WrappedLimit {
                    limit: Limit(Some(200)),
                },
                key: String::new(),
            }
        }
    }

    fn read_defaults(
        _args: &dyn t3dd_reflect::Reflect,
        _out: &mut dyn t3dd_reflect::Reflect,
        _ctx: &mut crate::context::ObserveCtx<'_>,
    ) -> crate::decl::HandlerResult {
        Ok(crate::decl::Applied::Done)
    }

    /// A command that takes `Defaults`.
    static DEFAULTS_READ: CommandDecl = CommandDecl::new(
        "test.defaults.read",
        "Read the defaults.",
        <Defaults as t3dd_reflect::Reflected>::TYPE_DESC,
        <Defaults as t3dd_reflect::Reflected>::TYPE_DESC,
        crate::decl::Entry::Observe(read_defaults),
    );

    /// Every `default` of `schema`, with the schema it is written in, at any depth.
    fn defaults_in<'s>(schema: &'s Value, out: &mut Vec<(&'s Value, &'s Value)>) {
        match schema {
            Value::Object(map) => {
                if let Some(default) = map.get("default") {
                    out.push((schema, default));
                }
                for inner in map.values() {
                    defaults_in(inner, out);
                }
            }
            Value::Array(items) => {
                for inner in items {
                    defaults_in(inner, out);
                }
            }
            _ => {}
        }
    }

    /// Whether `value` passes `schema`, written alone.
    fn passes(schema: &Value, value: &Value) -> bool {
        let mut alone = schema.clone();
        if let Value::Object(map) = &mut alone {
            map.remove("default");
        }
        jsonschema::validator_for(&alone).is_ok_and(|validator| validator.is_valid(value))
    }

    #[test]
    fn every_default_of_the_catalogue_passes_its_own_schema() -> Outcome {
        let registry = crate::tests::registry()?;
        let mut checked = 0;
        for decl in registry.decls() {
            let described: Value = serde_json::from_slice(&registry.describe(decl.name)?)?;
            let mut found = Vec::new();
            defaults_in(&described["input_schema"], &mut found);
            for (schema, default) in found {
                assert!(passes(schema, default), "{}: {schema}", decl.name);
                checked += 1;
            }
        }
        assert!(checked > 0);
        // A field a call must give has none, and is listed in `required`: the name
        // `command.call` calls.
        let call: Value = serde_json::from_slice(&registry.describe(crate::CALL_BY_NAME)?)?;
        let input = &call["input_schema"];
        let properties = &input["properties"];
        assert!(properties["name"].get("default").is_none(), "{call}");
        assert!(properties["args"].get("default").is_none(), "{call}");
        // Its arguments may be left out: a call without them names a command without any.
        assert_eq!(input["required"], json!(["name"]), "{call}");
        Ok(())
    }

    /// Every object schema of `schema` that lists `required`, at any depth.
    fn required_in<'s>(schema: &'s Value, out: &mut Vec<&'s Value>) {
        match schema {
            Value::Object(map) => {
                if map.contains_key("required") && map.contains_key("properties") {
                    out.push(schema);
                }
                for inner in map.values() {
                    required_in(inner, out);
                }
            }
            Value::Array(items) => {
                for inner in items {
                    required_in(inner, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn every_required_field_of_the_catalogue_is_one_a_call_must_give() -> Outcome {
        let registry = crate::tests::registry()?;
        let mut listed = 0;
        for decl in registry.decls() {
            let described: Value = serde_json::from_slice(&registry.describe(decl.name)?)?;
            let mut found = Vec::new();
            required_in(&described["input_schema"], &mut found);
            for object in found {
                for name in object["required"].as_array().into_iter().flatten() {
                    let field = name.as_str().ok_or("a name")?;
                    let property = &object["properties"][field];
                    // Declared, and without a default a call could leave it to.
                    assert!(property.is_object(), "{}: {object}", decl.name);
                    assert!(property.get("default").is_none(), "{}: {object}", decl.name);
                    listed += 1;
                }
            }
        }
        assert!(listed > 0);
        Ok(())
    }

    #[test]
    fn a_result_schema_writes_no_default() {
        // The same type read as a result: its starting value is no default of a call.
        let schema = schema_of(
            <Defaults as t3dd_reflect::Reflected>::TYPE_DESC,
            SchemaStyle { texts: false },
        );
        assert!(!schema.to_string().contains("\"default\""), "{schema}");
    }

    #[test]
    fn every_field_with_a_default_writes_it() {
        let desc = <Defaults as t3dd_reflect::Reflected>::TYPE_DESC;
        let schema = args_schema_of(&DEFAULTS_READ, SchemaStyle { texts: false });
        let properties = &schema["properties"];
        // A field a call must give has none, and is the one listed in `required`.
        assert!(properties["key"].get("default").is_none(), "{schema}");
        assert_eq!(schema["required"], json!(["key"]), "{schema}");
        assert_eq!(properties["count"]["default"], 3, "{schema}");
        assert_eq!(
            properties["seed"]["default"],
            u64::MAX.to_string(),
            "{schema}"
        );
        assert_eq!(properties["name"]["default"], "main", "{schema}");
        assert_eq!(properties["inner"]["default"], 7, "{schema}");
        assert_eq!(properties["nested"]["default"]["limit"], 200, "{schema}");
        assert_eq!(
            properties["nested"]["properties"]["limit"]["default"], 200,
            "{schema}"
        );
        // Without a value at the start, no default.
        assert!(properties["limit"].get("default").is_none(), "{schema}");
        // Each default is a value its own schema accepts, and the reader reads the whole.
        let mut found = Vec::new();
        defaults_in(&schema, &mut found);
        assert!(found.len() >= 5, "{schema}");
        for (property, default) in found {
            assert!(passes(property, default), "{property}");
        }
        let mut starting =
            serde_json::to_value(ValueToSerde(&Defaults::default())).unwrap_or_default();
        if let Value::Object(map) = &mut starting {
            map.remove("key");
        }
        assert!(reads(desc, &starting.to_string()));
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

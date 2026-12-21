//! The values whose type only the call names (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md
//! §3.3.1): a value of a component, of a resource or of an event, where a sibling argument
//! names the type; the arguments of the command a batch or `command.call` carries. Each is
//! kept as the JSON text it is, in a place of the arguments (`ValueText`, `ArgsText`), and read
//! or written by the one reader of the reflection when its type is known (`read_value_json`,
//! `write_value_json`).
//!
//! The places of a command are found once, when its set is registered (`ValueSlots`). A client
//! always writes and reads objects, never texts: the gate turns each place of the JSON of a
//! call into its text, bounded by `command.value_max_bytes`; the one serializer of the
//! envelope writes it back as the JSON it holds, and the journal of the arguments keeps
//! objects too. A command without a place pays the look at an empty list.

use core::any::TypeId;
use std::borrow::Cow;

use serde::de::DeserializeSeed;
use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};
use serde_json::Value;
use serde_json::value::RawValue;
use t3dd_base::{BuiltDetail, FieldPath};
use t3dd_reflect::{
    NameRule, Reflect, ReflectSeed, Reflected, TypeDesc, TypeKind, UnknownFields, ValueKind,
    ValueToSerde, write_path_names,
};

use crate::codes;
use crate::error::CommandError;
use crate::schema::TYPE_DEPTH_MAX;

/// The detail of a value refused by `read_value_json`: the path of the field inside the value,
/// in names (`/speed`). The envelope writes it after the path of the place in the arguments
/// (`/components/2/value/speed`).
pub const VALUE_PATH_DETAIL: &str = "inside";

/// Fixed (format): the JSON of arguments that give no field, what an absent or `null` `args`
/// stands for.
const EMPTY_OBJECT: &str = "{}";

/// A JSON value of a type only the call names, kept as its text: empty for an absent value,
/// which leaves the value its type starts from. Read by `read_value_json` once the type is
/// known; written by `write_value_json`. A client gives and reads it as any JSON, never as a
/// text.
#[derive(Clone, Debug, Default, PartialEq, Eq, t3dd_reflect::Reflect)]
#[reflect(name = "command.value_json", default)]
pub struct ValueText(String);

impl ValueText {
    /// The JSON it holds; `None` for an absent value.
    pub fn json(&self) -> Option<&str> {
        (!self.0.is_empty()).then_some(self.0.as_str())
    }
}

/// The arguments of the command a batch or `command.call` names, kept as their JSON text, an
/// object: `null` or absent stands for `{}`. A client gives and reads them as an object.
#[derive(Clone, Debug, Default, PartialEq, Eq, t3dd_reflect::Reflect)]
#[reflect(name = "command.args_json", default)]
pub struct ArgsText(String);

impl ArgsText {
    /// The JSON object it holds: `{}` when no argument is given.
    pub fn json(&self) -> &str {
        if self.0.is_empty() {
            EMPTY_OBJECT
        } else {
            &self.0
        }
    }

    /// The arguments `json`, an object, as the gate would keep them. For a caller that builds
    /// a batch or a call by name in Rust.
    pub fn of_object(json: &str) -> Result<Self, CommandError> {
        match serde_json::from_str::<Value>(json) {
            Ok(Value::Object(_)) => Ok(Self(json.to_owned())),
            Ok(Value::Null) => Ok(Self::default()),
            _ => Err(args_not_an_object(FieldPath::EMPTY)),
        }
    }
}

/// The JSON object of the arguments, as a text: what a reader of the arguments of a call by name
/// or of a step reads.
impl core::ops::Deref for ArgsText {
    type Target = str;

    fn deref(&self) -> &str {
        self.json()
    }
}

/// Reads the value `value` into `target`, whose type the call named: the reader of the
/// arguments (`ReflectSeed` over `serde_json`, unknown fields refused, names looked up only,
/// bounds checked as they are read). An absent value leaves `target` as it is. A refusal names
/// the field inside the value (`VALUE_PATH_DETAIL`, and in its text): the caller places it
/// under the path of its argument (`CommandError::at_field`).
pub fn read_value_json(target: &mut dyn Reflect, value: &ValueText) -> Result<(), CommandError> {
    let Some(text) = value.json() else {
        return Ok(());
    };
    let desc = target.type_desc();
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let outcome = {
        let mut seed = ReflectSeed::new(target, UnknownFields::Refuse, NameRule::LookupOnly);
        let read = (&mut seed).deserialize(&mut deserializer);
        (read, seed.error)
    };
    match outcome {
        (Ok(()), _) => deserializer
            .end()
            .map_err(|error| refused_value(error.to_string(), String::new())),
        (Err(error), Some(read)) => {
            let mut text = String::new();
            if read.write_with_names(desc, &mut text).is_err() {
                text = error.to_string();
            }
            let mut inside = String::new();
            if write_path_names(desc, &read.path, &mut inside).is_err() {
                inside.clear();
            }
            Err(refused_value(text, inside))
        }
        (Err(error), None) => Err(refused_value(error.to_string(), String::new())),
    }
}

/// Writes `value` into `out` as its JSON, by the serializer of the reflection, under the rule
/// of the integers of 64 bits (§3.3.1): a wide integer without a narrow range is a decimal
/// text. The room of `out` is taken again.
pub fn write_value_json(value: &dyn Reflect, out: &mut ValueText) -> Result<(), CommandError> {
    let mut bytes = core::mem::take(&mut out.0).into_bytes();
    bytes.clear();
    serde_json::to_writer(&mut bytes, &ValueToSerde(value)).map_err(|error| {
        crate::error::built(
            codes::INVALID_ARGUMENTS,
            format!("the value has no JSON: {error}"),
        )
    })?;
    // The writer of `serde_json` writes UTF-8 only.
    out.0 = String::from_utf8(bytes).map_err(|_| crate::gate::internal())?;
    Ok(())
}

/// A value refused, with the path inside it in names when it has one.
fn refused_value(text: String, inside: String) -> CommandError {
    let details = if inside.is_empty() {
        Vec::new()
    } else {
        vec![(VALUE_PATH_DETAIL, BuiltDetail::Text(inside))]
    };
    CommandError::built(
        codes::INVALID_ARGUMENTS,
        &crate::gate::INVALID_ARGUMENTS,
        text,
        details,
    )
}

/// `args` that are not an object, at `field`.
fn args_not_an_object(field: FieldPath) -> CommandError {
    crate::gate::invalid(
        "`args` is a JSON object of the arguments of the command it names".to_owned(),
        Some(field),
    )
}

/// What a place holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlaceKind {
    /// Any JSON (`ValueText`).
    Value,
    /// A JSON object of arguments (`ArgsText`).
    Args,
}

impl PlaceKind {
    /// The kind of a place of the type `desc`; `None` for any other type.
    pub(crate) fn of(desc: &TypeDesc) -> Option<Self> {
        if desc.same_type(<ValueText as Reflected>::TYPE_DESC) {
            Some(Self::Value)
        } else if desc.same_type(<ArgsText as Reflected>::TYPE_DESC) {
            Some(Self::Args)
        } else {
            None
        }
    }
}

/// One step from the arguments to a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// A field of a structure: a key of its JSON object, a rank of its path.
    Field {
        /// Its name.
        name: &'static str,
        /// Its former names, read too.
        aliases: &'static [&'static str],
        /// Its rank.
        rank: u32,
    },
    /// The field of a wrapper: no level of JSON, rank 0 of its path.
    Wrapper,
    /// Each item of a list: an element of its JSON array, its index in the path.
    Items,
    /// The value of an optional value: no level of JSON, no step of the path; `null` holds
    /// none.
    Optional,
}

impl Step {
    /// Whether the step moves into the JSON (a key or an element).
    fn enters_json(self) -> bool {
        matches!(self, Self::Field { .. } | Self::Items)
    }
}

/// One place: what it holds, and the steps from the arguments to it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    kind: PlaceKind,
    steps: Box<[Step]>,
}

/// The places of a type of arguments or of a result: the paths of its values of type
/// `command.value_json` and `command.args_json`, through fields, items of lists and optional
/// values. Found once, when the set of the command is registered; empty for almost every
/// command, which pays the look at an empty list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ValueSlots {
    places: Box<[Place]>,
}

/// A place the gate could not reach: inside an enumeration, a tuple of several fields, or a
/// type met again inside itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlaceOutOfReach {
    /// The type that holds it.
    pub(crate) holder: &'static str,
}

impl ValueSlots {
    /// The places of the type `desc`. Nothing is allocated for a type without one.
    pub(crate) fn of(desc: &'static TypeDesc) -> Result<Self, PlaceOutOfReach> {
        if !holds_place(desc, &mut Entered::new()) {
            return Ok(Self::default());
        }
        let mut places = Vec::new();
        collect(desc, &mut Vec::new(), &mut places, &mut Entered::new())?;
        Ok(Self {
            places: places.into_boxed_slice(),
        })
    }

    /// Whether the type has no place.
    pub(crate) fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    /// The JSON text of arguments `text` with each place turned into its text, as the reader
    /// of the reflection reads a place: `None` when the type has no place, or when `text` is
    /// not JSON (the reader then says why, with the line and the column). A value longer than
    /// `max_bytes` (`None`: no bound) is refused at the path of its place, and so are `args`
    /// that are not an object.
    pub(crate) fn as_texts(
        &self,
        text: &str,
        max_bytes: Option<u64>,
    ) -> Result<Option<String>, CommandError> {
        if self.places.is_empty() {
            return Ok(None);
        }
        let text = if text.trim().is_empty() {
            EMPTY_OBJECT
        } else {
            text
        };
        let Ok(mut value) = serde_json::from_str::<Value>(text) else {
            return Ok(None);
        };
        for place in &self.places {
            let mut path = FieldPath::EMPTY;
            place_to_text(&mut value, &place.steps, place.kind, &mut path, max_bytes)?;
        }
        Ok(Some(value.to_string()))
    }

    /// Turns each place of `value`, the JSON of a reflected value, back into the JSON it holds:
    /// what the journal of the arguments keeps and the writer of schemas reads defaults from.
    pub(crate) fn as_objects(&self, value: &mut Value) {
        for place in &self.places {
            place_to_object(value, &place.steps);
        }
    }

    /// `tree`, the JSON of a reflected value, written with each place as the JSON it holds,
    /// raw, never as a text: what the serializer of the envelope writes for a result.
    pub(crate) fn placed<'a>(&'a self, tree: &'a Value) -> PlacedJson<'a> {
        PlacedJson {
            value: tree,
            at: Cow::Owned(self.places.iter().map(|place| (place, 0)).collect()),
        }
    }
}

/// The types entered from the type of the arguments to the one walked, on the stack: a type
/// met again inside itself (a recursive type) is not walked again, nor a type deeper than
/// `TYPE_DEPTH_MAX`.
struct Entered {
    types: [Option<TypeId>; TYPE_DEPTH_MAX],
    len: usize,
}

impl Entered {
    fn new() -> Self {
        Self {
            types: [None; TYPE_DEPTH_MAX],
            len: 0,
        }
    }

    /// Enters `desc`: `false` when it is entered already, or past the depth.
    fn enter(&mut self, desc: &TypeDesc) -> bool {
        let id = Some(desc.identity);
        if self.types[..self.len].contains(&id) {
            return false;
        }
        let Some(place) = self.types.get_mut(self.len) else {
            return false;
        };
        *place = id;
        self.len += 1;
        true
    }

    /// Leaves the type entered last.
    fn leave(&mut self) {
        self.len = self.len.saturating_sub(1);
    }
}

/// Whether a value of `desc` holds a place somewhere; allocates nothing.
fn holds_place(desc: &'static TypeDesc, entered: &mut Entered) -> bool {
    if PlaceKind::of(desc).is_some() {
        return true;
    }
    if !entered.enter(desc) {
        return false;
    }
    let held = match desc.kind {
        TypeKind::Opaque => desc
            .item()
            .is_some_and(|item| holds_place(item.type_desc(), entered)),
        TypeKind::Struct | TypeKind::Tuple => desc
            .fields
            .iter()
            .any(|field| holds_place(field.type_desc(), entered)),
        TypeKind::Enum => desc.variants.iter().any(|variant| {
            variant
                .fields
                .iter()
                .any(|field| holds_place(field.type_desc(), entered))
        }),
    };
    entered.leave();
    held
}

/// Adds the places of `desc`, reached by `steps`, to `out`.
fn collect(
    desc: &'static TypeDesc,
    steps: &mut Vec<Step>,
    out: &mut Vec<Place>,
    entered: &mut Entered,
) -> Result<(), PlaceOutOfReach> {
    if let Some(kind) = PlaceKind::of(desc) {
        out.push(Place {
            kind,
            steps: steps.clone().into_boxed_slice(),
        });
        return Ok(());
    }
    if matches!(desc.kind, TypeKind::Tuple | TypeKind::Enum) && !desc.is_wrapper() {
        // Out of reach of the gate: refused when it holds a place.
        return if holds_place(desc, entered) {
            Err(PlaceOutOfReach {
                holder: desc.stable_name,
            })
        } else {
            Ok(())
        };
    }
    if !entered.enter(desc) {
        // A type met again inside itself, or past the depth: its places would have no end.
        return if holds_place(desc, &mut Entered::new()) {
            Err(PlaceOutOfReach {
                holder: desc.stable_name,
            })
        } else {
            Ok(())
        };
    }
    let collected = collect_within(desc, steps, out, entered);
    entered.leave();
    collected
}

/// Adds the places inside `desc`, a structure, a wrapper, a list or an optional value, entered.
fn collect_within(
    desc: &'static TypeDesc,
    steps: &mut Vec<Step>,
    out: &mut Vec<Place>,
    entered: &mut Entered,
) -> Result<(), PlaceOutOfReach> {
    let mut inside =
        |step: Step, held: &'static TypeDesc, steps: &mut Vec<Step>, entered: &mut Entered| {
            steps.push(step);
            let collected = collect(held, steps, out, entered);
            steps.pop();
            collected
        };
    match (desc.kind, desc.value_kind) {
        (TypeKind::Opaque, ValueKind::Optional) => match desc.item() {
            Some(item) => inside(Step::Optional, item.type_desc(), steps, entered),
            None => Ok(()),
        },
        (TypeKind::Opaque, ValueKind::List { .. }) => match desc.item() {
            Some(item) => inside(Step::Items, item.type_desc(), steps, entered),
            None => Ok(()),
        },
        (TypeKind::Tuple, _) => match desc.fields.first() {
            Some(field) => inside(Step::Wrapper, field.type_desc(), steps, entered),
            None => Ok(()),
        },
        (TypeKind::Struct, _) => {
            for (rank, field) in desc.fields.iter().enumerate() {
                // Looked at alone: a field that leads back to a type entered holds places too.
                if !holds_place(field.type_desc(), &mut Entered::new()) {
                    continue;
                }
                let rank = u32::try_from(rank).map_err(|_| PlaceOutOfReach {
                    holder: desc.stable_name,
                })?;
                let step = Step::Field {
                    name: field.name,
                    aliases: field.aliases,
                    rank,
                };
                inside(step, field.type_desc(), steps, entered)?;
            }
            Ok(())
        }
        (TypeKind::Opaque | TypeKind::Enum, _) => Ok(()),
    }
}

/// Pushes `rank` on `path`; a path already full is marked cut, never cut in silence. Whether
/// the rank was pushed.
fn push_rank(path: &mut FieldPath, rank: u32) -> bool {
    let pushed = path.push(rank).is_ok();
    if !pushed {
        path.mark_truncated();
    }
    pushed
}

/// The value of the field `name` in `map`, by its name or one of its former names `aliases`.
fn field_of<'v>(
    map: &'v mut serde_json::Map<String, Value>,
    name: &'static str,
    aliases: &'static [&'static str],
) -> Option<&'v mut Value> {
    let key = core::iter::once(name)
        .chain(aliases.iter().copied())
        .find(|key| map.contains_key(*key))?;
    map.get_mut(key)
}

/// Follows `steps` in `value`; turns the place they reach into its text.
fn place_to_text(
    value: &mut Value,
    steps: &[Step],
    kind: PlaceKind,
    path: &mut FieldPath,
    max_bytes: Option<u64>,
) -> Result<(), CommandError> {
    let Some((step, rest)) = steps.split_first() else {
        return to_text(value, kind, path, max_bytes);
    };
    match *step {
        Step::Field {
            name,
            aliases,
            rank,
        } => {
            // Another shape: the reader refuses it, with its place.
            let Some(field) = value
                .as_object_mut()
                .and_then(|map| field_of(map, name, aliases))
            else {
                return Ok(());
            };
            let pushed = push_rank(path, rank);
            place_to_text(field, rest, kind, path, max_bytes)?;
            if pushed {
                path.pop();
            }
            Ok(())
        }
        Step::Wrapper => {
            let pushed = push_rank(path, 0);
            place_to_text(value, rest, kind, path, max_bytes)?;
            if pushed {
                path.pop();
            }
            Ok(())
        }
        Step::Items => {
            let Some(items) = value.as_array_mut() else {
                return Ok(());
            };
            for (index, item) in items.iter_mut().enumerate() {
                let pushed = push_rank(path, u32::try_from(index).unwrap_or(u32::MAX));
                place_to_text(item, rest, kind, path, max_bytes)?;
                if pushed {
                    path.pop();
                }
            }
            Ok(())
        }
        Step::Optional if value.is_null() => Ok(()),
        Step::Optional => place_to_text(value, rest, kind, path, max_bytes),
    }
}

/// The place `value`, any JSON, turned into its text: `null` is an absent value, or arguments
/// that give no field.
fn to_text(
    value: &mut Value,
    kind: PlaceKind,
    path: &FieldPath,
    max_bytes: Option<u64>,
) -> Result<(), CommandError> {
    let text = match (kind, &*value) {
        (PlaceKind::Value, Value::Null) => String::new(),
        (PlaceKind::Args, Value::Null) => EMPTY_OBJECT.to_owned(),
        (PlaceKind::Args, Value::Object(_)) | (PlaceKind::Value, _) => value.to_string(),
        (PlaceKind::Args, _) => return Err(args_not_an_object(*path)),
    };
    if let Some(most) = max_bytes
        && u64::try_from(text.len()).unwrap_or(u64::MAX) > most
    {
        return Err(crate::gate::invalid(
            format!(
                "the value takes {} bytes, past `{}` ({most} bytes)",
                text.len(),
                crate::settings::names::COMMAND_VALUE_MAX_BYTES
            ),
            Some(*path),
        ));
    }
    *value = Value::String(text);
    Ok(())
}

/// Follows `steps` in `value`; turns the text of the place they reach back into its JSON.
fn place_to_object(value: &mut Value, steps: &[Step]) {
    let Some((step, rest)) = steps.split_first() else {
        if let Value::String(text) = value {
            // Empty: absent, `null`, which arguments read as `{}`.
            *value = if text.is_empty() {
                Value::Null
            } else {
                serde_json::from_str(text).unwrap_or_else(|_| Value::String(core::mem::take(text)))
            };
        }
        return;
    };
    match *step {
        Step::Field { name, aliases, .. } => {
            if let Some(field) = value
                .as_object_mut()
                .and_then(|map| field_of(map, name, aliases))
            {
                place_to_object(field, rest);
            }
        }
        Step::Items => {
            if let Some(items) = value.as_array_mut() {
                for item in items {
                    place_to_object(item, rest);
                }
            }
        }
        Step::Wrapper | Step::Optional => place_to_object(value, rest),
    }
}

/// A JSON value written with the places that `at` reaches as the JSON they hold.
pub(crate) struct PlacedJson<'a> {
    value: &'a Value,
    /// The places reaching into `value`, each with the step it is at: borrowed by the values
    /// inside, never copied for each.
    at: Cow<'a, [(&'a Place, usize)]>,
}

impl Serialize for PlacedJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // The steps that move no level of JSON are passed; a place at its end is here.
        let mut here = false;
        let mut deeper = Vec::new();
        for &(place, mut at) in self.at.iter() {
            while place.steps.get(at).is_some_and(|step| !step.enters_json()) {
                at += 1;
            }
            match place.steps.get(at) {
                None => here = true,
                Some(_) => deeper.push((place, at)),
            }
        }
        if here {
            return write_place(self.value, serializer);
        }
        if deeper.is_empty() {
            return self.value.serialize(serializer);
        }
        match self.value {
            Value::Object(map) => {
                let mut out = serializer.serialize_map(Some(map.len()))?;
                for (key, item) in map {
                    let inner: Vec<_> = deeper
                        .iter()
                        .filter(|(place, at)| {
                            matches!(place.steps.get(*at), Some(Step::Field { name, aliases, .. })
                                if name == key || aliases.contains(&key.as_str()))
                        })
                        .map(|&(place, at)| (place, at + 1))
                        .collect();
                    if inner.is_empty() {
                        out.serialize_entry(key, item)?;
                    } else {
                        out.serialize_entry(
                            key,
                            &PlacedJson {
                                value: item,
                                at: Cow::Borrowed(&inner),
                            },
                        )?;
                    }
                }
                out.end()
            }
            Value::Array(items) => {
                let inner: Vec<_> = deeper
                    .iter()
                    .filter(|(place, at)| matches!(place.steps.get(*at), Some(Step::Items)))
                    .map(|&(place, at)| (place, at + 1))
                    .collect();
                let mut out = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    out.serialize_element(&PlacedJson {
                        value: item,
                        at: Cow::Borrowed(&inner),
                    })?;
                }
                out.end()
            }
            other => other.serialize(serializer),
        }
    }
}

/// Writes the place `value` as the JSON its text holds, raw; an empty place, absent, as
/// `null`.
fn write_place<S: Serializer>(value: &Value, serializer: S) -> Result<S::Ok, S::Error> {
    match value {
        Value::String(text) if text.is_empty() => serializer.serialize_none(),
        Value::String(text) => match serde_json::from_str::<&RawValue>(text) {
            Ok(raw) => raw.serialize(serializer),
            // Not JSON: its text, never lost.
            Err(_) => serializer.serialize_str(text),
        },
        other => other.serialize(serializer),
    }
}

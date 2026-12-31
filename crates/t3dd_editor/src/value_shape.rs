//! The values of the settings that no plain field of the window writes: a list, a rate, a color of
//! light, a value that may be absent. Read once from the schema of the setting ([`Shape::of`]);
//! then each value goes from the JSON the host writes to the field of the window
//! ([`ShapedField`]) and back, whole.

use serde_json::Value;
use t3dd_base::ColorSpace;
use t3dd_controls::widgets::{
    EntrySpec, EntryValue, FieldValue, ListSpec, NumberSpec, ValueField, ValueSpec,
};

use crate::config::{NumberWays, decimal_spec};
use crate::labels::{Label, Language};

/// Fixed (structure): the parts of a color: red, green, blue.
const COLOR_PARTS: usize = 3;

/// Fixed (format): the words of a value that is absent, as JSON writes it.
pub(crate) const ABSENT: &str = "null";

/// Fixed (format): the room of the digits of a rate or of a whole number of 64 bits, in bytes.
const DIGITS_BYTES: usize = 48;

/// The least and the most of a number.
type Range = (f64, f64);

/// The fewest and the most lines of a list.
type Count = (usize, usize);

/// What one value holds.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Item {
    /// A whole number between two bounds.
    Whole(f64, f64),
    /// A decimal between two bounds.
    Decimal(f64, f64),
    /// A whole number of 64 bits, its digits as a text.
    Wide,
    /// A whole number or a fraction of images a second.
    Rate,
    /// A text.
    Text,
}

/// What a setting holds.
#[derive(Debug, Clone, PartialEq)]
enum Held {
    One(Item),
    /// A list, of so many lines at least and at most.
    List(Item, Count),
    /// A list of values among these names.
    Checks(Vec<String>, Count),
    /// Red, green and blue as the screen takes them.
    Color,
    /// Red, green and blue, linear, each up to this number.
    Light(f64),
}

/// The shape of the values of a setting.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shape {
    held: Held,
    /// Whether it may be absent (`null`).
    optional: bool,
}

/// The schema `schema` without the choice of `null`, and whether it had it.
pub(crate) fn unwrapped(schema: &Value) -> (&Value, bool) {
    let forms = schema.get("anyOf").and_then(Value::as_array);
    match forms.map(Vec::as_slice) {
        Some([inner, none]) if none.get("type").and_then(Value::as_str) == Some(ABSENT) => {
            (inner, true)
        }
        _ => (schema, false),
    }
}

/// The names of the choices of `schema`; none when it is no choice.
pub(crate) fn names_of(schema: &Value) -> Vec<&str> {
    schema
        .get("enum")
        .and_then(Value::as_array)
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

impl Item {
    /// What the schema `schema` of one value holds; none when it is none of them.
    fn of(schema: &Value) -> Option<Self> {
        let word = |key: &str| schema.get(key).and_then(Value::as_str);
        let bound = |key: &str, open: f64| schema.get(key).and_then(Value::as_f64).unwrap_or(open);
        Some(match word("type") {
            _ if word("x-t3dd-kind") == Some("rate") => Self::Rate,
            _ if word("x-t3dd-int").is_some() => Self::Wide,
            Some("integer") => Self::Whole(
                bound("minimum", f64::NEG_INFINITY),
                bound("maximum", f64::INFINITY),
            ),
            Some("number") => Self::Decimal(
                bound("minimum", f64::NEG_INFINITY),
                bound("maximum", f64::INFINITY),
            ),
            Some("string") => Self::Text,
            _ => return None,
        })
    }

    /// The field it is typed in, `unit` at its end, its numbers moved as `ways` say.
    fn entry(self, (unit, ways): (&'static str, NumberWays)) -> EntrySpec {
        match self {
            Self::Whole(least, most) => EntrySpec::Number(NumberSpec {
                exact_typing: true,
                ..NumberSpec::new(1.0, 0).within(least, most).unit(unit)
            }),
            Self::Decimal(least, most) => {
                EntrySpec::Number(decimal_spec((least, most), (unit, ways)))
            }
            Self::Wide => EntrySpec::Digits {
                bytes: DIGITS_BYTES,
                unit,
            },
            Self::Rate => EntrySpec::Digits {
                bytes: DIGITS_BYTES,
                // A rate is counted in hertz: its declaration, whose type says it, gives no unit.
                unit: if unit.is_empty() { "Hz" } else { unit },
            },
            Self::Text => EntrySpec::Text {
                bytes: crate::config::TEXT_BYTES,
            },
        }
    }

    /// The value the JSON `value` gives.
    fn read(self, value: &Value) -> Option<EntryValue> {
        Some(match self {
            Self::Whole(..) | Self::Decimal(..) => EntryValue::Number(value.as_f64()?),
            // The host writes one a decimal holds as a number, another as a text.
            Self::Wide | Self::Rate => EntryValue::Text(match value {
                Value::Number(number) => number.to_string(),
                other => other.as_str()?.to_owned(),
            }),
            Self::Text => EntryValue::Text(value.as_str()?.to_owned()),
        })
    }

    /// `value` in JSON.
    fn write(self, value: &EntryValue) -> Value {
        match (self, value) {
            (Self::Whole(..), EntryValue::Number(number)) => number
                .to_string()
                .parse::<i64>()
                .map_or_else(|_| Value::from(*number), Value::from),
            (_, EntryValue::Number(number)) => Value::from(*number),
            // A whole rate is a number; what does not read as one goes as typed, for the host to
            // say what it admits.
            (Self::Rate, EntryValue::Text(words)) => words
                .parse::<u64>()
                .map_or_else(|_| Value::from(words.as_str()), Value::from),
            (_, EntryValue::Text(words)) => Value::from(words.as_str()),
        }
    }

    /// The bounds of its numbers; none for one that has none.
    fn bounds(self) -> Option<Range> {
        match self {
            Self::Whole(least, most) | Self::Decimal(least, most) => Some((least, most)),
            Self::Wide | Self::Rate | Self::Text => None,
        }
    }
}

impl Shape {
    /// The shape of the values the schema `schema` describes, its parts written in the
    /// space `color` for a color; none for one a plain field writes, or that no field writes.
    pub(crate) fn of(schema: &Value, color: Option<ColorSpace>) -> Option<Self> {
        let (inner, optional) = unwrapped(schema);
        let count = |key: &str| inner.get(key).and_then(Value::as_u64);
        let held = if inner.get("type").and_then(Value::as_str) == Some("array") {
            let items = inner.get("items")?;
            let least = usize::try_from(count("minItems").unwrap_or(0)).ok()?;
            let most =
                count("maxItems").map_or(Some(usize::MAX), |most| usize::try_from(most).ok())?;
            let names = names_of(items);
            if names.is_empty() {
                match Item::of(items)? {
                    Item::Decimal(_, top)
                        if matches!(color, Some(ColorSpace::Srgb | ColorSpace::LinearSrgb))
                            && (least, most) == (COLOR_PARTS, COLOR_PARTS) =>
                    {
                        if color == Some(ColorSpace::LinearSrgb) {
                            Held::Light(top)
                        } else {
                            Held::Color
                        }
                    }
                    item => Held::List(item, (least, most)),
                }
            } else {
                let names = names.into_iter().map(str::to_owned).collect();
                Held::Checks(names, (least, most))
            }
        } else {
            let item = Item::of(inner).filter(|item| optional || *item == Item::Rate)?;
            Held::One(item)
        };
        Some(Self { held, optional })
    }

    /// Whether the window writes every JSON value of this shape it is given: what it cannot read
    /// it refuses.
    pub(crate) fn admits(&self, json: &str) -> bool {
        self.read(json).is_some()
    }

    /// Whether the JSON `one` and `other` give the same value of this shape, however each is spaced.
    pub(crate) fn same(&self, one: &str, other: &str) -> bool {
        self.read(one)
            .is_some_and(|value| self.read(other) == Some(value))
    }

    /// The value the JSON `json` gives its field.
    fn read(&self, json: &str) -> Option<FieldValue> {
        let value: Value = serde_json::from_str(json).ok()?;
        if value.is_null() {
            return self.optional.then_some(FieldValue::Absent);
        }
        Some(match &self.held {
            Held::One(item) => FieldValue::One(item.read(&value)?),
            Held::List(item, _) => FieldValue::List(
                value
                    .as_array()?
                    .iter()
                    .map(|value| item.read(value))
                    .collect::<Option<_>>()?,
            ),
            Held::Checks(names, _) => FieldValue::Picked(
                value
                    .as_array()?
                    .iter()
                    .map(|value| names.iter().position(|name| value.as_str() == Some(name)))
                    .collect::<Option<_>>()?,
            ),
            Held::Color | Held::Light(_) => {
                let parts: Vec<f64> = value
                    .as_array()?
                    .iter()
                    .map(Value::as_f64)
                    .collect::<Option<_>>()?;
                FieldValue::Color(parts.try_into().ok()?)
            }
        })
    }

    /// The JSON of the value `value` of its field.
    fn write(&self, value: &FieldValue) -> String {
        let one = |value: &EntryValue| match &self.held {
            Held::One(item) | Held::List(item, _) => item.write(value),
            _ => Value::Null,
        };
        match value {
            FieldValue::Absent => Value::Null,
            FieldValue::One(value) => one(value),
            FieldValue::List(values) => Value::Array(values.iter().map(one).collect()),
            FieldValue::Picked(ranks) => match &self.held {
                Held::Checks(names, _) => ranks
                    .iter()
                    .filter_map(|rank| names.get(*rank))
                    .map(String::as_str)
                    .collect(),
                _ => Value::Null,
            },
            FieldValue::Color(parts) => parts.iter().copied().collect(),
        }
        .to_string()
    }

    /// The bounds of its numbers, and the count of its lines; none for what has none.
    pub(crate) fn bounds(&self) -> (Option<Range>, Option<Count>) {
        match &self.held {
            Held::One(item) => (item.bounds(), None),
            Held::List(item, count) => (item.bounds(), Some(*count)),
            Held::Checks(_, count) => (None, Some(*count)),
            Held::Light(most) => (Some((0.0, *most)), None),
            Held::Color => (None, None),
        }
    }
}

/// The field of a setting of a [`Shape`]: the field of the window and the JSON of its value.
#[derive(Debug)]
pub(crate) struct ShapedField {
    pub(crate) field: ValueField,
    shape: Shape,
}

impl ShapedField {
    /// The field of a value of `shape`, its unit `unit`, its numbers moved as `ways` say, its words in
    /// `language`.
    pub(crate) fn new(
        shape: &Shape,
        (unit, ways): (&'static str, NumberWays),
        language: Language,
    ) -> Self {
        let spec = match &shape.held {
            Held::One(item) => ValueSpec::Entry(item.entry((unit, ways))),
            Held::List(item, (least, most)) => ValueSpec::List(ListSpec {
                entry: item.entry((unit, ways)),
                least: *least,
                most: *most,
                add: Label::ListAdd.text(language),
            }),
            Held::Checks(names, count) => ValueSpec::Checks(names.clone(), *count),
            Held::Color => ValueSpec::Color,
            Held::Light(most) => {
                // The step of a number without a range: a light is set near one, whatever its most.
                let open = (f64::NEG_INFINITY, f64::INFINITY);
                ValueSpec::Light(decimal_spec(open, ("", ways)).within(0.0, *most))
            }
        };
        let none = shape.optional.then(|| Label::ValueAbsent.text(language));
        Self {
            field: ValueField::new(spec, none),
            shape: shape.clone(),
        }
    }

    /// Shows the value the JSON `json` gives, as the host writes it.
    pub(crate) fn show(&mut self, json: &str) {
        if let Some(value) = self.shape.read(json) {
            self.field.set(&value);
        }
    }

    /// Its value in JSON.
    pub(crate) fn json(&self) -> String {
        self.shape.write(&self.field.value())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A value of each shape goes to its field and comes back the same: a value the window only
    /// shows is never written otherwise.
    #[test]
    fn a_value_of_each_shape_comes_back_from_its_field_as_the_host_wrote_it() {
        let rate =
            json!({"anyOf": [{"type": "integer"}, {"type": "string"}], "x-t3dd-kind": "rate"});
        let maybe = |inner: &Value| json!({"anyOf": [inner, {"type": "null"}]});
        let list = |items: Value, least: u64, most: u64| json!({"type": "array", "items": items, "minItems": least, "maxItems": most});
        let whole = json!({"type": "integer", "minimum": 1, "maximum": 9});
        let wide = json!({"type": "string", "x-t3dd-int": "u64"});
        let part = |most: f64| json!({"type": "number", "minimum": 0.0, "maximum": most});
        let (screen, light) = (Some(ColorSpace::Srgb), Some(ColorSpace::LinearSrgb));
        let cases = [
            (rate.clone(), None, vec!["120", "\"24000/1001\""]),
            (maybe(&rate), None, vec!["null", "60"]),
            (maybe(&whole), None, vec!["null", "3"]),
            (maybe(&wide), None, vec!["null", "\"18446744073709551615\""]),
            (
                maybe(&json!({"type": "string"})),
                None,
                vec!["null", "\"a/b\""],
            ),
            (
                list(json!({"type": "string"}), 0, 4),
                None,
                vec!["[]", "[\"b\",\"a\"]"],
            ),
            // Three numbers that are no color: a direction, a list of numbers.
            (list(part(1.0), 3, 3), None, vec!["[0.25,1.0]"]),
            (
                list(json!({"enum": ["metal", "vulkan"]}), 1, 2),
                None,
                vec!["[\"vulkan\",\"metal\"]"],
            ),
            (list(part(1.0), 3, 3), screen, vec!["[0.055,0.063,0.078]"]),
            (
                list(part(10_000.0), 3, 3),
                light,
                vec!["[3.0,3.0,3.0]", "[0.22,0.3,0.5]"],
            ),
        ];
        let ways = NumberWays::of(&crate::settings::EditorSettings::default());
        for (schema, color, values) in cases {
            let Some(shape) = Shape::of(&schema, color) else {
                panic!("a shape for {schema}");
            };
            let mut field = ShapedField::new(&shape, ("", ways), Language::English);
            for value in values {
                assert!(shape.admits(value), "{value} for {schema}");
                field.show(value);
                assert_eq!(field.json(), value, "for {schema}");
            }
        }
        // A plain value is of a plain field.
        assert_eq!(Shape::of(&whole, None), None);
        assert_eq!(Shape::of(&json!({"type": "string"}), None), None);
        // Words of no value of the shape are refused.
        let Some(shape) = Shape::of(&list(json!({"enum": ["metal"]}), 0, 1), None) else {
            panic!("a list of choices");
        };
        assert!(!shape.admits("[\"glide\"]") && !shape.admits("null") && !shape.admits("metal"));
    }
}

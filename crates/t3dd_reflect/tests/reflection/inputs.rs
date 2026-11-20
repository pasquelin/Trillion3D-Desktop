//! The same values through the three inputs of the reader (docs/design/ecs.md §12, "lecteur
//! de valeurs"): the events of `toml_parser`, the tree of `toml_edit` with its positions,
//! and `serde_json` through `ReflectSeed`. Same value, aliases resolved, errors with the
//! path, what the field admits and the position.

use t3dd_reflect::{
    Admitted, NameRule, NumericRange, ReadError, Reflect, ReflectError, ReflectReader, TextSpan,
    UnknownFields, UnknownSink, ValueEvent as E,
};
use toml_parser::decoder::ScalarKind;
use toml_parser::parser::{Event, EventKind, parse_document};
use toml_parser::{ParseError, Source};

use crate::Outcome;
use crate::reader::{path, spawn_expected};
use crate::types::{Shape, Spawn};

/// The value of `spawn_expected`, in TOML.
const SPAWN_TOML: &str = r#"count = 5
label = "abc"
speed = 2.5
enabled = true
tags = ["a", "b"]
lift = 1.5
shape = { sphere = { radius = 2.0 } }
scale = [1.0, 2.0, 3.0]
origin = [1.5, -2.0, 3.25]
height = 7.5
corners = [1, 2]
items = [{ count = 1 }, { count = 2 }]
"#;

/// The same value, in JSON.
const SPAWN_JSON: &str = r#"{"count": 5, "label": "abc", "speed": 2.5, "enabled": true,
"tags": ["a", "b"], "lift": 1.5, "shape": {"sphere": {"radius": 2.0}},
"scale": [1.0, 2.0, 3.0], "origin": [1.5, -2.0, 3.25], "height": 7.5,
"corners": [1, 2], "items": [{"count": 1}, {"count": 2}]}"#;

fn span_of(span: toml_parser::Span) -> TextSpan {
    TextSpan {
        start: span.start(),
        end: span.end(),
    }
}

/// Reads a TOML document of inline values through the events of `toml_parser`, as the scene
/// translates them (a test translation: simple keys, inline tables, arrays, scalars).
fn read_toml_events<'a>(
    text: &str,
    target: &'a mut dyn Reflect,
    unknown: UnknownFields<'a>,
) -> Result<Vec<ReadError>, Box<dyn std::error::Error>> {
    let source = Source::new(text);
    let tokens = source.lex().into_vec();
    let mut events: Vec<Event> = Vec::new();
    let mut syntax: Vec<ParseError> = Vec::new();
    parse_document(&tokens, &mut |event: Event| events.push(event), &mut syntax);
    if !syntax.is_empty() {
        return Err(format!("{syntax:?}").into());
    }
    let mut reader = ReflectReader::new(target, unknown, NameRule::Intern);
    let mut errors = Vec::new();
    feed(&mut reader, E::TableStart, TextSpan::NONE, &mut errors);
    // One buffer for the decoded keys and scalars, cleared at each event.
    let mut decoded = String::new();
    for parsed in events {
        let raw = source.get(parsed).ok_or("an event inside the text")?;
        decoded.clear();
        let event = match parsed.kind() {
            EventKind::SimpleKey => {
                raw.decode_key(&mut decoded, &mut syntax);
                E::Key(&decoded)
            }
            EventKind::Scalar => match raw.decode_scalar(&mut decoded, &mut syntax) {
                // A date is given to the reader as its text, which no field of these types
                // takes.
                ScalarKind::String | ScalarKind::DateTime => E::Text(&decoded),
                ScalarKind::Boolean(value) => E::Bool(value),
                ScalarKind::Integer(radix) => E::Int(i64::from_str_radix(
                    &decoded.replace('_', ""),
                    radix.value(),
                )?),
                ScalarKind::Float => E::Float(decoded.replace('_', "").parse()?),
            },
            EventKind::InlineTableOpen => E::TableStart,
            EventKind::InlineTableClose => E::TableEnd,
            EventKind::ArrayOpen => E::ListStart,
            EventKind::ArrayClose => E::ListEnd,
            _ => continue,
        };
        // A key or a scalar that does not decode is an error of the syntax, never read.
        if !syntax.is_empty() {
            return Err(format!("{syntax:?}").into());
        }
        feed(&mut reader, event, span_of(parsed.span()), &mut errors);
    }
    finish(reader, errors)
}

/// Closes the document read and ends the reading: every refusal of the reader.
fn finish(
    mut reader: ReflectReader<'_>,
    mut errors: Vec<ReadError>,
) -> Result<Vec<ReadError>, Box<dyn std::error::Error>> {
    feed(&mut reader, E::TableEnd, TextSpan::NONE, &mut errors);
    if let Err(error) = reader.finish() {
        errors.push(error);
    }
    Ok(errors)
}

/// The span of a position of `toml_edit`.
fn edit_span(span: Option<core::ops::Range<usize>>) -> TextSpan {
    span.map_or(TextSpan::NONE, |span| TextSpan {
        start: span.start,
        end: span.end,
    })
}

/// Walks a value of the tree of `toml_edit`, as the settings do.
fn walk_value(
    value: &toml_edit::Value,
    reader: &mut ReflectReader<'_>,
    errors: &mut Vec<ReadError>,
) {
    let span = edit_span(value.span());
    match value {
        toml_edit::Value::String(text) => feed(reader, E::Text(text.value()), span, errors),
        toml_edit::Value::Integer(number) => feed(reader, E::Int(*number.value()), span, errors),
        toml_edit::Value::Float(number) => feed(reader, E::Float(*number.value()), span, errors),
        toml_edit::Value::Boolean(flag) => feed(reader, E::Bool(*flag.value()), span, errors),
        toml_edit::Value::Datetime(date) => {
            let text = date.value().to_string();
            feed(reader, E::Text(&text), span, errors);
        }
        toml_edit::Value::Array(array) => {
            feed(reader, E::ListStart, span, errors);
            for item in array.iter() {
                walk_value(item, reader, errors);
            }
            feed(reader, E::ListEnd, span, errors);
        }
        toml_edit::Value::InlineTable(table) => {
            feed(reader, E::TableStart, span, errors);
            for (key, item) in table.iter() {
                let key_span = table.key(key).and_then(toml_edit::Key::span);
                feed(reader, E::Key(key), edit_span(key_span), errors);
                walk_value(item, reader, errors);
            }
            feed(reader, E::TableEnd, span, errors);
        }
    }
}

/// Pushes one event; a refusal goes to `errors`, and the reading goes on.
fn feed(reader: &mut ReflectReader<'_>, event: E<'_>, span: TextSpan, errors: &mut Vec<ReadError>) {
    if let Err(error) = reader.push(event, span) {
        errors.push(error);
        while let Some(further) = reader.next_error() {
            errors.push(further);
        }
    }
}

/// Reads a TOML document through the tree of `toml_edit`, positions kept.
fn read_toml_tree<'a>(
    text: &str,
    target: &'a mut dyn Reflect,
    unknown: UnknownFields<'a>,
) -> Result<Vec<ReadError>, Box<dyn std::error::Error>> {
    let document = toml_edit::Document::parse(text)?;
    let mut reader = ReflectReader::new(target, unknown, NameRule::Intern);
    let mut errors = Vec::new();
    feed(&mut reader, E::TableStart, TextSpan::NONE, &mut errors);
    for (key, item) in document.as_table().iter() {
        let key_span = document.as_table().key(key).and_then(toml_edit::Key::span);
        feed(&mut reader, E::Key(key), edit_span(key_span), &mut errors);
        let Some(value) = item.as_value() else {
            return Err("only inline values in these documents".into());
        };
        walk_value(value, &mut reader, &mut errors);
    }
    finish(reader, errors)
}

/// Reads JSON into `target` through `ReflectSeed`, as the commands do (unknown fields
/// refused, names looked up only): the seed after the reading (its first refusal and the
/// key it is about), and the text of the error of `serde_json` (with its line and column).
#[cfg(feature = "serde")]
pub fn read_json<'a>(
    text: &str,
    target: &'a mut dyn Reflect,
) -> (t3dd_reflect::ReflectSeed<'a>, Option<String>) {
    let mut seed =
        t3dd_reflect::ReflectSeed::new(target, UnknownFields::Refuse, NameRule::LookupOnly);
    let error = read_json_again(&mut seed, text);
    (seed, error)
}

/// Reads JSON with `seed`, again: the text of the error of `serde_json`, if any.
#[cfg(feature = "serde")]
pub fn read_json_again(seed: &mut t3dd_reflect::ReflectSeed<'_>, text: &str) -> Option<String> {
    use serde::de::DeserializeSeed;
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let result = seed
        .deserialize(&mut deserializer)
        .and_then(|()| deserializer.end());
    result.err().map(|error| error.to_string())
}

#[test]
fn the_same_value_by_the_three_inputs() -> Outcome {
    let mut by_events = Spawn::default();
    assert_eq!(
        read_toml_events(SPAWN_TOML, &mut by_events, UnknownFields::Refuse)?,
        []
    );
    let mut by_tree = Spawn::default();
    assert_eq!(
        read_toml_tree(SPAWN_TOML, &mut by_tree, UnknownFields::Refuse)?,
        []
    );
    assert_eq!(by_events, spawn_expected());
    assert_eq!(by_tree, spawn_expected());
    #[cfg(feature = "serde")]
    {
        let mut by_json = Spawn::default();
        let (seed, error) = read_json(SPAWN_JSON, &mut by_json);
        assert_eq!((seed.error, error), (None, None));
        assert_eq!(by_json, spawn_expected());
    }
    #[cfg(not(feature = "serde"))]
    let _ = SPAWN_JSON;
    Ok(())
}

#[test]
fn former_names_by_the_three_inputs() -> Outcome {
    let toml = "amount = 7\nshape = { ball = { radius = 4.0 } }\n";
    let json = r#"{"amount": 7, "shape": {"ball": {"radius": 4.0}}}"#;
    let mut by_events = Spawn::default();
    assert_eq!(
        read_toml_events(toml, &mut by_events, UnknownFields::Refuse)?,
        []
    );
    let mut by_tree = Spawn::default();
    assert_eq!(
        read_toml_tree(toml, &mut by_tree, UnknownFields::Refuse)?,
        []
    );
    for spawn in [&by_events, &by_tree] {
        assert_eq!(spawn.count, 7);
        assert_eq!(spawn.shape, Shape::Sphere { radius: 4.0 });
    }
    #[cfg(feature = "serde")]
    {
        let mut by_json = Spawn::default();
        let (seed, error) = read_json(json, &mut by_json);
        assert_eq!((seed.error, error), (None, None));
        assert_eq!(by_json, by_events);
    }
    #[cfg(not(feature = "serde"))]
    let _ = json;
    Ok(())
}

#[test]
fn refusals_by_the_three_inputs() -> Outcome {
    let cases = [
        (
            "count = \"5\"\n",
            r#"{"count": "5"}"#,
            ReflectError::TypeMismatch,
            "\"5\"",
        ),
        (
            "count = 5.0\n",
            r#"{"count": 5.0}"#,
            ReflectError::TypeMismatch,
            "5.0",
        ),
        (
            "count = 500\n",
            r#"{"count": 500}"#,
            ReflectError::OutOfRange,
            "500",
        ),
    ];
    for (toml, json, refusal, written) in cases {
        let mut by_events = Spawn::default();
        let errors = read_toml_events(toml, &mut by_events, UnknownFields::Refuse)?;
        assert_eq!(errors.len(), 1, "{toml}");
        assert_eq!((errors[0].error, errors[0].path), (refusal, path(&[0])?));
        // The position points at the value in the text.
        assert_eq!(&toml[errors[0].span.start..errors[0].span.end], written);
        let mut by_tree = Spawn::default();
        let tree_errors = read_toml_tree(toml, &mut by_tree, UnknownFields::Refuse)?;
        assert_eq!(tree_errors.len(), 1);
        assert_eq!(
            (tree_errors[0].error, tree_errors[0].path),
            (refusal, path(&[0])?)
        );
        assert_eq!(
            &toml[tree_errors[0].span.start..tree_errors[0].span.end],
            written
        );
        if refusal == ReflectError::OutOfRange {
            for error in [&errors[0], &tree_errors[0]] {
                assert_eq!(
                    error.admitted,
                    Admitted::Range(NumericRange::Unsigned { min: 1, max: 100 })
                );
            }
        }
        #[cfg(feature = "serde")]
        {
            let mut by_json = Spawn::default();
            let (seed, text) = read_json(json, &mut by_json);
            let error = seed.error.ok_or("the JSON reader refuses too")?;
            assert_eq!((error.error, error.path), (refusal, path(&[0])?));
            let text = text.ok_or("serde_json fails")?;
            assert!(text.contains("/count") && text.contains("line 1"), "{text}");
        }
        #[cfg(not(feature = "serde"))]
        let _ = json;
    }
    Ok(())
}

/// Keeps the text of each unknown value.
struct KeepText<'t> {
    text: &'t str,
    kept: Vec<(String, String)>,
}

impl UnknownSink for KeepText<'_> {
    fn keep(&mut self, _path: &t3dd_base::FieldPath, name: &str, value_span: TextSpan) {
        let original = self.text[value_span.start..value_span.end].to_owned();
        self.kept.push((name.to_owned(), original));
    }
}

#[test]
fn unknown_values_kept_as_written() -> Outcome {
    let toml = "count = 3\nfuture = { deep = [1, 2], note = \"x\" }\nlater = 4.5\n\
                when = 1979-05-27\n";
    for read in [read_toml_events, read_toml_tree] {
        let mut sink = KeepText {
            text: toml,
            kept: Vec::new(),
        };
        let mut spawn = Spawn::default();
        assert_eq!(read(toml, &mut spawn, UnknownFields::Keep(&mut sink))?, []);
        assert_eq!(spawn.count, 3);
        assert_eq!(
            sink.kept,
            [
                (
                    String::from("future"),
                    String::from("{ deep = [1, 2], note = \"x\" }")
                ),
                (String::from("later"), String::from("4.5")),
                (String::from("when"), String::from("1979-05-27")),
            ]
        );
    }
    // A date is read as its text, the same by both readers of TOML: a text field takes it.
    let toml = "tags = [1979-05-27]\n";
    for read in [read_toml_events, read_toml_tree] {
        let mut spawn = Spawn::default();
        let errors = read(toml, &mut spawn, UnknownFields::Refuse)?;
        // Not a name of `[a-z]+`, but a text: the pattern refuses it, not the kind.
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].error, ReflectError::PatternMismatch);
    }
    // A key that does not decode is an error of the syntax, not a key read.
    let mut spawn = Spawn::default();
    assert!(read_toml_events("\"\\q\" = 1\n", &mut spawn, UnknownFields::Refuse).is_err());
    Ok(())
}

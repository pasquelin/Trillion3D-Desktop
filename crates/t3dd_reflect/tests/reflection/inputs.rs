//! The same values through the three inputs of the reader (docs/design/ecs.md §12, "lecteur
//! de valeurs"): the events of `toml_parser`, the tree of `toml_edit` with its positions,
//! and `serde_json` through `ReflectSeed`. Same value, aliases resolved, errors with the
//! path, what the field admits and the position.

use t3dd_reflect::{
    Admitted, NumericRange, ReadError, Reflect, ReflectError, ReflectReader, TextSpan,
    UnknownFields, UnknownSink, ValueEvent as E,
};
use toml_parser::decoder::ScalarKind;
use toml_parser::parser::{Event, EventKind, parse_document};
use toml_parser::{ParseError, Raw, Source};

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
    let mut reader = ReflectReader::new(target, unknown);
    let mut errors = Vec::new();
    let mut push = |reader: &mut ReflectReader<'_>, event: E<'_>, span: TextSpan| {
        if let Err(error) = reader.push(event, span) {
            errors.push(error);
        }
    };
    push(&mut reader, E::TableStart, TextSpan::NONE);
    for event in events {
        let span = event.span();
        let raw = Raw::new_unchecked(&text[span.start()..span.end()], event.encoding(), span);
        let mut decoded = String::new();
        match event.kind() {
            EventKind::SimpleKey => {
                raw.decode_key(&mut decoded, &mut ());
                push(&mut reader, E::Key(&decoded), span_of(span));
            }
            EventKind::Scalar => {
                let event = match raw.decode_scalar(&mut decoded, &mut ()) {
                    ScalarKind::String => E::Text(&decoded),
                    ScalarKind::Boolean(value) => E::Bool(value),
                    ScalarKind::Integer(radix) => E::Int(i64::from_str_radix(
                        &decoded.replace('_', ""),
                        radix.value(),
                    )?),
                    ScalarKind::Float => E::Float(decoded.replace('_', "").parse()?),
                    ScalarKind::DateTime => return Err("no date in these documents".into()),
                };
                push(&mut reader, event, span_of(span));
            }
            EventKind::InlineTableOpen => push(&mut reader, E::TableStart, span_of(span)),
            EventKind::InlineTableClose => push(&mut reader, E::TableEnd, span_of(span)),
            EventKind::ArrayOpen => push(&mut reader, E::ListStart, span_of(span)),
            EventKind::ArrayClose => push(&mut reader, E::ListEnd, span_of(span)),
            _ => {}
        }
    }
    push(&mut reader, E::TableEnd, TextSpan::NONE);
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
        toml_edit::Value::String(text) => push_end(reader, E::Text(text.value()), span, errors),
        toml_edit::Value::Integer(number) => {
            push_end(reader, E::Int(*number.value()), span, errors)
        }
        toml_edit::Value::Float(number) => {
            push_end(reader, E::Float(*number.value()), span, errors)
        }
        toml_edit::Value::Boolean(flag) => push_end(reader, E::Bool(*flag.value()), span, errors),
        toml_edit::Value::Datetime(_) => push_end(reader, E::Text("date"), span, errors),
        toml_edit::Value::Array(array) => {
            push_end(reader, E::ListStart, span, errors);
            for item in array.iter() {
                walk_value(item, reader, errors);
            }
            push_end(reader, E::ListEnd, span, errors);
        }
        toml_edit::Value::InlineTable(table) => {
            push_end(reader, E::TableStart, span, errors);
            for (key, item) in table.iter() {
                let key_span = table.key(key).and_then(toml_edit::Key::span);
                push_end(reader, E::Key(key), edit_span(key_span), errors);
                walk_value(item, reader, errors);
            }
            push_end(reader, E::TableEnd, span, errors);
        }
    }
}

fn push_end(
    reader: &mut ReflectReader<'_>,
    event: E<'_>,
    span: TextSpan,
    errors: &mut Vec<ReadError>,
) {
    if let Err(error) = reader.push(event, span) {
        errors.push(error);
    }
}

/// Reads a TOML document through the tree of `toml_edit`, positions kept.
fn read_toml_tree<'a>(
    text: &str,
    target: &'a mut dyn Reflect,
    unknown: UnknownFields<'a>,
) -> Result<Vec<ReadError>, Box<dyn std::error::Error>> {
    let document = toml_edit::Document::parse(text)?;
    let mut reader = ReflectReader::new(target, unknown);
    let mut errors = Vec::new();
    push_end(&mut reader, E::TableStart, TextSpan::NONE, &mut errors);
    for (key, item) in document.as_table().iter() {
        let key_span = document.as_table().key(key).and_then(toml_edit::Key::span);
        push_end(&mut reader, E::Key(key), edit_span(key_span), &mut errors);
        let Some(value) = item.as_value() else {
            return Err("only inline values in these documents".into());
        };
        walk_value(value, &mut reader, &mut errors);
    }
    push_end(&mut reader, E::TableEnd, TextSpan::NONE, &mut errors);
    if let Err(error) = reader.finish() {
        errors.push(error);
    }
    Ok(errors)
}

/// Reads JSON through `ReflectSeed`: the first refusal of the reader, and the text of the
/// error of `serde_json` (with its line and column).
#[cfg(feature = "serde")]
fn read_json<'a>(
    text: &str,
    target: &'a mut dyn Reflect,
    unknown: UnknownFields<'a>,
) -> (Option<ReadError>, Option<String>) {
    use serde::de::DeserializeSeed;
    let mut seed = t3dd_reflect::ReflectSeed::new(target, unknown);
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let result = (&mut seed)
        .deserialize(&mut deserializer)
        .and_then(|()| deserializer.end());
    (seed.error, result.err().map(|error| error.to_string()))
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
        assert_eq!(
            read_json(SPAWN_JSON, &mut by_json, UnknownFields::Refuse),
            (None, None)
        );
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
        assert_eq!(
            read_json(json, &mut by_json, UnknownFields::Refuse),
            (None, None)
        );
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
            let (error, text) = read_json(json, &mut by_json, UnknownFields::Refuse);
            let error = error.ok_or("the JSON reader refuses too")?;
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
    let toml = "count = 3\nfuture = { deep = [1, 2], note = \"x\" }\nlater = 4.5\n";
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
            ]
        );
    }
    Ok(())
}

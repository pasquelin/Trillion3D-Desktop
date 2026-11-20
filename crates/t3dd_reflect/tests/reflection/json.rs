//! The round trip in JSON through the reflection, without any serde derivation (the trial D
//! of docs/design/ecs.md §10, taken up as a test): exact round trip, a value out of bounds
//! and an unknown field refused with the name of the field; the 64-bit integers of the
//! commands.

use serde::de::DeserializeSeed;
use t3dd_reflect::{
    EXACT_JSON_INTEGER, Reflect, ReflectError, ReflectSeed, UnknownFields, ValueToSerde,
};

use crate::Outcome;
use crate::kinds::kinds_sample;
use crate::reader::{path, spawn_expected};
use crate::types::{Kinds, Spawn};

/// Reads `text` into `target`: the seed after the reading, and the error of `serde_json`.
fn read<'a>(text: &str, target: &'a mut dyn Reflect) -> (ReflectSeed<'a>, Option<String>) {
    let mut seed = ReflectSeed::new(target, UnknownFields::Refuse);
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let result = (&mut seed)
        .deserialize(&mut deserializer)
        .and_then(|()| deserializer.end());
    (seed, result.err().map(|error| error.to_string()))
}

#[test]
fn json_round_trip_through_the_reflection() -> Outcome {
    let spawn = spawn_expected();
    let text = serde_json::to_string(&ValueToSerde(&spawn))?;
    assert_eq!(
        text,
        r#"{"count":5,"label":"abc","speed":2.5,"enabled":true,"tags":["a","b"],"lift":1.5,"shape":{"sphere":{"radius":2.0}},"scale":[1.0,2.0,3.0],"origin":[1.5,-2.0,3.25],"height":7.5,"corners":[1,2],"items":[{"count":1},{"count":2}],"locked":0}"#
    );
    let mut back = Spawn::default();
    let (seed, error) = read(&text, &mut back);
    assert_eq!((seed.error, error), (None, None));
    assert_eq!(back, spawn);

    let kinds = kinds_sample()?;
    let text = serde_json::to_string(&ValueToSerde(&kinds))?;
    let mut back = Kinds::default();
    let (seed, error) = read(&text, &mut back);
    assert_eq!((seed.error, error), (None, None));
    assert_eq!(back, kinds);
    Ok(())
}

#[test]
fn json_refusals_name_the_field() -> Outcome {
    let mut spawn = Spawn::default();
    let (seed, error) = read(r#"{"count": 500}"#, &mut spawn);
    let refusal = seed.error.ok_or("refused")?;
    assert_eq!(
        (refusal.error, refusal.path),
        (ReflectError::OutOfRange, path(&[0])?)
    );
    let text = error.ok_or("an error")?;
    assert!(
        text.contains("/count") && text.contains("1..=100") && text.contains("line 1"),
        "{text}"
    );

    let mut spawn = Spawn::default();
    let (seed, error) = read(r#"{"count": 5, "colour": "red"}"#, &mut spawn);
    assert_eq!(
        seed.error.map(|refusal| refusal.error),
        Some(ReflectError::NoSuchField)
    );
    assert_eq!(seed.key, "colour");
    let text = error.ok_or("an error")?;
    assert!(text.contains("field `colour`"), "{text}");

    let mut spawn = Spawn::default();
    let (seed, _) = read(r#"{"label": "abc", "label": "def"}"#, &mut spawn);
    assert_eq!(
        seed.error.map(|refusal| refusal.error),
        Some(ReflectError::DuplicateField)
    );
    assert_eq!(seed.key, "label");
    Ok(())
}

#[test]
fn u64_roundtrip_by_the_rule_of_the_commands() -> Outcome {
    let mut kinds = kinds_sample()?;
    for (big, exact) in [
        (u64::MAX, EXACT_JSON_INTEGER),
        (u64::try_from(EXACT_JSON_INTEGER)? + 1, -EXACT_JSON_INTEGER),
        (0x9e37_79b9_7f4a_7c15, 7),
    ] {
        kinds.big = big;
        kinds.exact = exact;
        let value = serde_json::to_value(ValueToSerde(&kinds))?;
        // Without a range within ±2⁵³, a decimal text; within, a number.
        assert_eq!(value["big"], serde_json::Value::String(big.to_string()));
        assert_eq!(value["exact"], serde_json::Value::from(exact));
        let mut back = Kinds::default();
        let (seed, error) = read(&value.to_string(), &mut back);
        assert_eq!((seed.error, error), (None, None));
        assert_eq!(back, kinds);
    }
    // A number is accepted for a 64-bit field when exact.
    let mut back = Kinds::default();
    let (seed, _) = read(r#"{"big": 12}"#, &mut back);
    assert_eq!(seed.error, None);
    assert_eq!(back.big, 12);
    Ok(())
}

//! The round trip in JSON through the reflection, without any serde derivation (the trial D
//! of docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §10, taken up as a test): exact round trip, a value out of bounds
//! and an unknown field refused with the name of the field; the 64-bit integers of the
//! commands.

use t3dd_base::{ColorSpace, NameKey, NanoDuration, PhotometricUnit, TickIndex};
use t3dd_reflect::{
    EXACT_JSON_INTEGER, NameRule, ReflectError, ReflectSeed, UnknownFields, ValueToSerde,
};

use crate::Outcome;
use crate::inputs::{read_json, read_json_again};
use crate::kinds::kinds_sample;
use crate::reader::{path, spawn_expected};
use crate::types::{Foundation, Kinds, Limit, Spawn, Ticks, Track};

#[test]
fn json_round_trip_through_the_reflection() -> Outcome {
    let spawn = spawn_expected();
    let text = serde_json::to_string(&ValueToSerde(&spawn))?;
    assert_eq!(
        text,
        r#"{"count":5,"label":"abc","speed":2.5,"enabled":true,"tags":["a","b"],"lift":1.5,"shape":{"sphere":{"radius":2.0}},"scale":[1.0,2.0,3.0],"origin":[1.5,-2.0,3.25],"height":7.5,"corners":[1,2],"items":[{"count":1},{"count":2}],"locked":0}"#
    );
    let mut back = Spawn::default();
    let (seed, error) = read_json(&text, &mut back);
    assert_eq!((seed.error, error), (None, None));
    assert_eq!(back, spawn);

    let kinds = kinds_sample()?;
    let text = serde_json::to_string(&ValueToSerde(&kinds))?;
    let mut back = Kinds::default();
    let (seed, error) = read_json(&text, &mut back);
    assert_eq!((seed.error, error), (None, None));
    assert_eq!(back, kinds);
    Ok(())
}

#[test]
fn json_refusals_name_the_field() -> Outcome {
    let mut spawn = Spawn::default();
    let (seed, error) = read_json(r#"{"count": 500}"#, &mut spawn);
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
    let (seed, error) = read_json(r#"{"count": 5, "colour": "red"}"#, &mut spawn);
    assert_eq!(
        seed.error.map(|refusal| refusal.error),
        Some(ReflectError::NoSuchField)
    );
    assert_eq!(seed.key, "colour");
    let text = error.ok_or("an error")?;
    assert!(text.contains("field `colour`"), "{text}");

    let mut spawn = Spawn::default();
    let (seed, _) = read_json(r#"{"label": "abc", "label": "def"}"#, &mut spawn);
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
        let (seed, error) = read_json(&value.to_string(), &mut back);
        assert_eq!((seed.error, error), (None, None));
        assert_eq!(back, kinds);
    }
    // One form only, that of the schema: a number for a wide field, a text for a field
    // kept within ±2⁵³, are refused as of the wrong kind.
    for text in [
        r#"{"big": 12}"#,
        r#"{"big": 18446744073709551615}"#,
        r#"{"exact": "-42"}"#,
    ] {
        let mut back = Kinds::default();
        let (seed, _) = read_json(text, &mut back);
        assert_eq!(
            seed.error.map(|refusal| refusal.error),
            Some(ReflectError::TypeMismatch),
            "{text}"
        );
    }
    // A range on the field that holds a wrapper keeps its integer within ±2⁵³: a number.
    let track = Track {
        ticks: Ticks(1 << 53),
        ..Track::default()
    };
    let value = serde_json::to_value(ValueToSerde(&track))?;
    assert_eq!(value["ticks"], serde_json::Value::from(1u64 << 53));
    let value = serde_json::to_value(ValueToSerde(&Ticks(7)))?;
    assert_eq!(value, serde_json::Value::String(String::from("7")));
    // Past the signed integers: a number refused by a narrower field.
    let mut spawn = Spawn::default();
    let (seed, _) = read_json(r#"{"count": 18446744073709551615}"#, &mut spawn);
    assert_eq!(
        seed.error.map(|refusal| refusal.error),
        Some(ReflectError::OutOfRange)
    );
    let mut lift = 0.0f64;
    let (seed, _) = read_json("18446744073709551615", &mut lift);
    assert_eq!(
        seed.error.map(|refusal| refusal.error),
        Some(ReflectError::OutOfRange)
    );
    Ok(())
}

#[test]
fn floats_go_and_come_back_to_their_last_bit() -> Outcome {
    for value in [
        0.300_000_000_000_000_04,
        f64::MIN_POSITIVE,
        5e-324,
        f64::MAX,
        -f64::MAX,
        1e23,
        0.1,
        -0.0,
    ] {
        let text = serde_json::to_string(&ValueToSerde(&value))?;
        let mut back = 1.0f64;
        let (seed, error) = read_json(&text, &mut back);
        assert_eq!((seed.error, error), (None, None), "{text}");
        assert_eq!(back.to_bits(), value.to_bits(), "{text}");
    }
    // A float that is not finite has no text in JSON: refused, never written as `null`.
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(serde_json::to_string(&ValueToSerde(&value)).is_err());
    }
    Ok(())
}

#[test]
fn an_empty_optional_value_inside_a_wrapper() -> Outcome {
    for limit in [Limit(None), Limit(Some(3))] {
        let text = serde_json::to_string(&ValueToSerde(&limit))?;
        let mut back = Limit(Some(9));
        let (seed, error) = read_json(&text, &mut back);
        assert_eq!((seed.error, error), (None, None), "{text}");
        assert_eq!(back, limit);
    }
    Ok(())
}

#[test]
fn a_seed_read_again_forgets_its_last_refusal() -> Outcome {
    let mut spawn = Spawn::default();
    let mut seed = ReflectSeed::new(&mut spawn, UnknownFields::Refuse, NameRule::LookupOnly);
    assert!(read_json_again(&mut seed, r#"{"colour": "red"}"#).is_some());
    assert_eq!(seed.key, "colour");
    assert!(seed.error.is_some());
    assert_eq!(read_json_again(&mut seed, r#"{"count": 4}"#), None);
    assert_eq!((seed.error, seed.key.as_str()), (None, ""));
    Ok(())
}

#[test]
fn the_added_types_of_the_foundation_go_and_come_back() -> Outcome {
    let foundation = Foundation {
        space: ColorSpace::Named(NameKey::new("studio_log")?),
        spaces: Some(ColorSpace::AcesCg),
        light: PhotometricUnit::Illuminance,
        tick: TickIndex(12),
        wait: NanoDuration(250),
        key: NameKey::new("exposure")?,
    };
    let text = serde_json::to_string(&ValueToSerde(&foundation))?;
    assert_eq!(
        text,
        r#"{"space":{"named":"studio_log"},"spaces":"acescg","light":"lx","tick":"12","wait":"250","key":"exposure"}"#
    );
    let mut back = Foundation {
        space: ColorSpace::Srgb,
        spaces: None,
        light: PhotometricUnit::LuminousFlux,
        tick: TickIndex(0),
        wait: NanoDuration(0),
        key: NameKey::new("other")?,
    };
    let (seed, error) = read_json(&text, &mut back);
    assert_eq!((seed.error, error), (None, None));
    assert_eq!(back, foundation);
    Ok(())
}

#[test]
fn a_json_document_that_stops_ends_what_it_left_open() {
    // The text stops after a list of time codes: they meet the format given all the same.
    let text = r#"{"format": {"rate": "30000/1001", "drop_frame": true},
        "marks": ["00:01:00;02", "00:01:00;00"]"#;
    let mut track = Track::default();
    let (_, error) = read_json(text, &mut track);
    assert!(error.is_some());
    assert_eq!(track.marks.len(), 1);
}

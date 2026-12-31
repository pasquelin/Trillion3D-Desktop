//! The two checks of a value agree: a value read from JSON (`ReflectSeed`, what the arguments
//! of a call given as text go through) and the same value given already typed
//! (`check_fields_bounds`, what the arguments lent by a program go through) are refused by the
//! same values, with the same error, the same path and the same admitted bounds. A call
//! accepted by one way and refused by the other at its replay would break the replay of a
//! session (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1).

use t3dd_base::{Rate, Timecode, TimecodeFormat};
use t3dd_math::{Vec3, WorldPosition};
use t3dd_reflect::{Admitted, Reflect, ReflectError, ValueToSerde, check_fields_bounds};

use crate::Outcome;
use crate::inputs::read_json;
use crate::reader::spawn_expected;
use crate::types::{
    Branch, Cue, Kinds, Meters, Node, Shape, Spawn, Tall, Ticks, TimecodePair, Track,
};

/// A change of a value of `T`, and its name.
type Mutation<T> = (&'static str, fn(&mut T));

/// What a check says of a value: nothing, or the error, its path in ranks, what it admits.
type Verdict = Option<(ReflectError, String, Admitted)>;

/// The verdict of the reader on the JSON of `value`, read into the starting value of its type.
fn by_json(value: &dyn Reflect) -> Outcome<Verdict> {
    let text = serde_json::to_string(&ValueToSerde(value))?;
    let mut target = (value.type_desc().default_value.ok_or("a starting value")?)();
    let (seed, _) = read_json(&text, target.as_mut());
    Ok(seed
        .error
        .map(|refusal| (refusal.error, refusal.path.to_string(), refusal.admitted)))
}

/// The verdict of the check of a typed value.
fn by_type(value: &dyn Reflect) -> Verdict {
    check_fields_bounds(value)
        .err()
        .map(|refusal| (refusal.error, refusal.path.to_string(), refusal.admitted))
}

/// A time code of `frames` images past midnight, minute `minutes`.
const fn at(minutes: u8, frames: u16) -> Timecode {
    Timecode {
        hours: 0,
        minutes,
        seconds: 0,
        frames,
    }
}

/// The drop-frame format of NTSC.
const NTSC: TimecodeFormat = TimecodeFormat {
    rate: Rate::new_const(30_000, 1001),
    drop_frame: true,
};

/// A track both checks accept.
fn track() -> Track {
    Track {
        points: vec![Vec3::new(0.0, 0.0, 0.0); 4],
        word: String::from("abc"),
        ..Track::default()
    }
}

/// A spawn both checks accept.
fn spawn() -> Spawn {
    spawn_expected()
}

/// Each value: its name, and the value.
fn values() -> Vec<(&'static str, Box<dyn Reflect>)> {
    let mut values: Vec<(&'static str, Box<dyn Reflect>)> = vec![
        ("track as is", Box::new(track())),
        ("spawn as is", Box::new(spawn())),
        ("kinds as is", Box::new(Kinds::default())),
    ];
    let spawns: Vec<Mutation<Spawn>> = vec![
        ("count under its range", |v| v.count = 0),
        ("count over its range", |v| v.count = 101),
        ("label empty", |v| v.label = String::new()),
        ("label out of its pattern", |v| {
            v.label = String::from("ab1")
        }),
        ("label too long", |v| v.label = String::from("abcdefghi")),
        ("speed over its range", |v| v.speed = 11.0),
        ("an item of a list out of its pattern", |v| {
            v.tags = ["a", "A"].map(String::from).to_vec()
        }),
        ("a list too long", |v| {
            v.tags = ["a", "b", "c", "d"].map(String::from).to_vec()
        }),
        ("a list too long, an item wrong before its length", |v| {
            v.tags = ["a", "B", "c", "d"].map(String::from).to_vec()
        }),
        ("a list too long, an item wrong past its length", |v| {
            v.tags = ["a", "b", "c", "D"].map(String::from).to_vec()
        }),
        ("an optional value over its range", |v| v.lift = Some(20.0)),
        ("a field of a variant over its range", |v| {
            v.shape = Shape::Sphere { radius: 200.0 }
        }),
        ("a wrapper over its own range", |v| {
            v.height = Meters(2000.0)
        }),
        ("two fields wrong, the first said", |v| {
            v.count = 0;
            v.speed = 11.0;
        }),
    ];
    for (name, change) in spawns {
        let mut value = spawn();
        change(&mut value);
        values.push((name, Box::new(value)));
    }
    let tracks: Vec<Mutation<Track>> = vec![
        ("a list too short", |v| v.points.truncate(3)),
        ("a wrapper over the range of its field", |v| {
            v.height = Meters(20.0)
        }),
        ("a float over its range", |v| v.gain = 1.0),
        ("a position over its range", |v| {
            v.origin = WorldPosition::from_array([200.0, 0.0, 0.0])
        }),
        ("a wrapper of an integer over the range of its field", |v| {
            v.ticks = Ticks(1 << 54)
        }),
        ("an optional key of text out of its form", |v| {
            v.label = Some(String::from("Not a key"))
        }),
        ("a text out of its pattern", |v| v.word = String::from("A")),
        ("an optional time code out of its format", |v| {
            v.cue = Some(at(0, 30))
        }),
        ("a time code out of the format given beside it", |v| {
            v.format = NTSC;
            v.cue = Some(at(1, 0));
        }),
        ("an item of a list of time codes out of its format", |v| {
            v.marks = vec![at(0, 1), at(0, 30)]
        }),
        (
            "an item of a fixed list of time codes out of its format",
            |v| v.stamps = TimecodePair([at(0, 1), at(0, 30)]),
        ),
        ("a time code of a tuple out of its format", |v| {
            v.span = Cue(at(0, 30), Cue::default().1)
        }),
        ("a time code wrong, then a field wrong after it", |v| {
            v.cue = Some(at(0, 30));
            v.word = String::from("A");
        }),
        ("two time codes wrong", |v| {
            v.cue = Some(at(0, 30));
            v.marks = vec![at(0, 30)];
        }),
    ];
    for (name, change) in tracks {
        let mut value = track();
        change(&mut value);
        values.push((name, Box::new(value)));
    }
    let kinds: Vec<Mutation<Kinds>> = vec![
        ("a time code out of its fixed format", |v| v.at = at(0, 30)),
        ("a time code out of the format named beside it", |v| {
            v.mark = at(0, 30)
        }),
        ("a key of text out of its form", |v| {
            v.title = String::from("Title")
        }),
        ("an integer past the exact numbers of JSON", |v| {
            v.exact = 1 << 60
        }),
        ("a time code without a text, its format fixed", |v| {
            v.at.hours = 100
        }),
        (
            "a time code without a text, its format beside it, then a key wrong",
            |v| {
                v.mark.hours = 100;
                v.title = String::from("Title");
            },
        ),
    ];
    for (name, change) in kinds {
        let mut value = Kinds::default();
        change(&mut value);
        values.push((name, Box::new(value)));
    }
    // A recursive type whose fields bear bounds, at the edge of the reach of a path: a chain
    // of branches, each two bytes deeper (the list of children, the rank 0), the change made
    // at its end.
    let branches: Vec<Mutation<Branch>> = vec![
        ("an end as it is", |_| {}),
        ("an end over its range", |v| v.level = 50),
        ("an end whose wrapper is over its range", |v| {
            v.height = Tall(Meters(2000.0))
        }),
        ("an end whose variant wraps one value", |v| {
            v.shape = Shape::Circle(1.0)
        }),
        ("an end whose variant has data over its range", |v| {
            v.shape = Shape::Sphere { radius: 200.0 }
        }),
        ("an end whose variant has data", |v| {
            v.shape = Shape::Sphere { radius: 1.0 }
        }),
        ("an end whose time codes have no format and no text", |v| {
            v.cues = Some(vec![Timecode {
                hours: 100,
                ..at(0, 0)
            }])
        }),
        ("an end of 129 children, the last over its range", |v| {
            v.children = vec![Branch::default(); 129];
            v.children[128].level = 50;
        }),
        ("an end of 129 children", |v| {
            v.children = vec![Branch::default(); 129]
        }),
    ];
    for levels in 12..=16 {
        for (name, change) in &branches {
            let mut end = Branch::default();
            change(&mut end);
            for _ in 0..levels {
                end = Branch {
                    children: vec![end],
                    ..Branch::default()
                };
            }
            values.push((name, Box::new(end)));
        }
    }
    // A recursive type: as deep as a path reaches, then deeper.
    for (name, levels) in [
        ("a value as deep as a path reaches", 14),
        ("a value deeper than a path reaches", 20),
    ] {
        let mut node = Node {
            value: 1,
            children: Vec::new(),
        };
        for _ in 0..levels {
            node = Node {
                value: 1,
                children: vec![node],
            };
        }
        values.push((name, Box::new(node)));
    }
    values
}

#[test]
fn a_value_read_and_a_value_given_typed_meet_the_same_refusals() -> Outcome {
    let mut differ = Vec::new();
    for (name, value) in values() {
        let read = by_json(value.as_ref())?;
        let typed = by_type(value.as_ref());
        if read != typed {
            differ.push(format!("{name}: read {read:?}, typed {typed:?}"));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    Ok(())
}

/// The values accepted at one depth and refused deeper: both outcomes compared, and each
/// accepted by both checks at one depth at least. The variant without data, `Shape::Empty`,
/// is the shape of every branch: "an end as it is" meets the edge with it.
const ACCEPTED_AT_SOME_DEPTH: &[&str] = &[
    "an end as it is",
    "an end whose variant wraps one value",
    "an end whose variant has data",
    "an end of 129 children",
];

#[test]
fn every_value_but_the_first_three_is_refused() -> Outcome {
    // Each mutation is refused by the reader, but the value as deep as a path reaches: the
    // comparison is not between two silences.
    let mut accepted_by_both = Vec::new();
    for (name, value) in values().into_iter().skip(3) {
        if ACCEPTED_AT_SOME_DEPTH.contains(&name) {
            if by_json(value.as_ref())?.is_none() && by_type(value.as_ref()).is_none() {
                accepted_by_both.push(name);
            }
            continue;
        }
        let accepted = name == "a value as deep as a path reaches";
        assert_eq!(by_json(value.as_ref())?.is_none(), accepted, "{name}");
    }
    for name in ACCEPTED_AT_SOME_DEPTH {
        assert!(
            accepted_by_both.contains(name),
            "{name}: accepted by both checks at no depth"
        );
    }
    for (name, value) in values().into_iter().take(3) {
        assert_eq!(by_json(value.as_ref())?, None, "{name}");
    }
    Ok(())
}

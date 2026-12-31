//! A field flattened (`004-monde-entites-et-composants`): the fields of its type stand among
//! those of its owner, by their own names. The owner is described, walked, read and written
//! as its twin that writes every field itself: the same descriptor, field for field, and the
//! same walk.

use t3dd_base::{Timecode, TimecodeFormat};
use t3dd_reflect::{Reflect, Reflected, TypeDesc, desc_of, value_as};

use crate::Outcome;
use crate::compare::same_desc;
use crate::handwritten::{FILM, MIDNIGHT};
use crate::recorder::write_then_read as transfer;
use crate::trace::trace;

/// The counts a report holds, flattened into it.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(name = "test.flat_counts", default)]
pub struct Counts {
    /// The hits.
    #[reflect(unit = "count(hits)")]
    pub hits: u64,
    /// The misses, at most nine.
    #[reflect(range(0..=9), alias("lost"))]
    pub misses: u32,
    /// The rate, when known.
    pub rate: Option<f64>,
}

/// A time, its format named by a field beside it: found among the fields of the owner too.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.flat_timing", default)]
pub struct Timing {
    /// The instant.
    #[reflect(timecode(format_field = "format"))]
    pub at: Timecode,
    /// Its format.
    pub format: TimecodeFormat,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            at: MIDNIGHT,
            format: FILM,
        }
    }
}

/// A report that flattens two structures among fields of its own.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(name = "test.flat_report", default)]
pub struct Report {
    /// Its name.
    #[reflect(untrusted)]
    pub name: String,
    #[reflect(flatten)]
    pub counts: Counts,
    /// Whether it is done.
    pub done: bool,
    #[reflect(flatten)]
    pub timing: Timing,
}

// The twin of `Report`, every field written by itself: its documentation is that of `Report`,
// which its descriptor carries.
/// A report that flattens two structures among fields of its own.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.flat_report", default)]
pub struct WrittenReport {
    /// Its name.
    #[reflect(untrusted)]
    pub name: String,
    /// The hits.
    #[reflect(unit = "count(hits)")]
    pub hits: u64,
    /// The misses, at most nine.
    #[reflect(range(0..=9), alias("lost"))]
    pub misses: u32,
    /// The rate, when known.
    pub rate: Option<f64>,
    /// Whether it is done.
    pub done: bool,
    /// The instant.
    #[reflect(timecode(format_field = "format"))]
    pub at: Timecode,
    /// Its format.
    pub format: TimecodeFormat,
}

impl Default for WrittenReport {
    fn default() -> Self {
        Self {
            name: String::new(),
            hits: 0,
            misses: 0,
            rate: None,
            done: false,
            at: MIDNIGHT,
            format: FILM,
        }
    }
}

/// A flattened structure that flattens one in turn, then a field of its own.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(name = "test.flat_outer", default)]
pub struct Outer {
    #[reflect(flatten)]
    pub report: Report,
    pub extra: u8,
}

/// A clip whose time code takes its format from a field flattened beside it: the format is
/// found among the fields of the owner, as the reading finds it.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.flat_clip", default)]
pub struct Clip {
    /// Its start.
    #[reflect(timecode(format_field = "format"))]
    pub start: Timecode,
    /// Its timing. This text documents the field in Rust only: the fields of `Timing` describe
    /// themselves in the descriptor.
    #[reflect(flatten)]
    pub timing: Timing,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            start: MIDNIGHT,
            timing: Timing::default(),
        }
    }
}

/// Counts without a `Default`, each of their fields starting by its `default`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.flat_started")]
pub struct StartedCounts {
    /// The hits.
    #[reflect(default = 3)]
    pub hits: u64,
    /// The misses.
    #[reflect(default)]
    pub misses: u32,
}

/// A tally without a `Default`: its own field by its `default`, its flattened field by the
/// starting value of its type.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.flat_tally")]
pub struct Tally {
    /// Its name.
    #[reflect(default = "tally".to_owned())]
    pub name: String,
    #[reflect(flatten)]
    pub counts: StartedCounts,
}

/// The twin of `Tally`, every field written by itself, each with its `default`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.flat_tally")]
pub struct WrittenTally {
    /// Its name.
    #[reflect(default = "tally".to_owned())]
    pub name: String,
    /// The hits.
    #[reflect(default = 3)]
    pub hits: u64,
    /// The misses.
    #[reflect(default)]
    pub misses: u32,
}

/// A tally whose flattened type has no starting value: it has none either, as its twin
/// written flat would not.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.flat_unstarted")]
pub struct Unstarted {
    /// Its name.
    #[reflect(default = "tally".to_owned())]
    pub name: String,
    #[reflect(flatten)]
    pub counts: NoStart,
}

/// Counts without a `Default` nor a `default` on their field: no starting value shown.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.flat_no_start")]
pub struct NoStart {
    /// The hits.
    pub hits: u64,
}

/// A structure whose one field is flattened.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(name = "test.flat_only", default)]
pub struct Only {
    #[reflect(flatten)]
    pub counts: Counts,
}

/// An instant past midnight.
const LATER: Timecode = Timecode {
    hours: 1,
    minutes: 2,
    seconds: 3,
    frames: 4,
};

/// A report whose every field differs from its starting value.
fn report() -> Report {
    Report {
        name: "north".to_owned(),
        counts: Counts {
            hits: 7,
            misses: 3,
            rate: Some(0.5),
        },
        done: true,
        timing: Timing {
            at: LATER,
            format: FILM,
        },
    }
}

/// The same report, written flat.
fn written_report() -> WrittenReport {
    WrittenReport {
        name: "north".to_owned(),
        hits: 7,
        misses: 3,
        rate: Some(0.5),
        done: true,
        at: LATER,
        format: FILM,
    }
}

/// The names of the fields of `desc`, in their order.
fn names(desc: &TypeDesc) -> Vec<&'static str> {
    desc.fields.iter().map(|field| field.name).collect()
}

#[test]
fn a_flattened_structure_is_described_as_its_twin() -> Outcome {
    same_desc(Report::TYPE_DESC, WrittenReport::TYPE_DESC, &mut Vec::new())?;
    assert_eq!(
        names(Report::TYPE_DESC),
        ["name", "hits", "misses", "rate", "done", "at", "format"]
    );
    assert_eq!(
        names(Outer::TYPE_DESC),
        [
            "name", "hits", "misses", "rate", "done", "at", "format", "extra"
        ]
    );
    assert_eq!(names(Only::TYPE_DESC), names(Counts::TYPE_DESC));
    assert_eq!(Only::TYPE_DESC.shape_hash, desc_of::<Counts>().shape_hash);
    // A type flattened is not a field of its owner: nothing names it there.
    assert!(
        Report::TYPE_DESC
            .fields
            .iter()
            .all(|field| !field.type_desc().same_type(Counts::TYPE_DESC))
    );
    Ok(())
}

#[test]
fn a_flattened_structure_walks_and_reads_as_its_twin() -> Outcome {
    let (report, written) = (report(), written_report());
    assert_eq!(trace(&report), trace(&written));
    let mut read = Report::default();
    transfer(&written, &mut read)?;
    assert_eq!(read, report);
    let mut read = WrittenReport::default();
    transfer(&report, &mut read)?;
    assert_eq!(read, written);
    let outer = Outer {
        report: report.clone(),
        extra: 9,
    };
    let mut read = Outer::default();
    transfer(&outer, &mut read)?;
    assert_eq!(read, outer);
    Ok(())
}

#[test]
fn every_rank_reaches_its_field() -> Outcome {
    let mut outer = Outer {
        report: report(),
        extra: 9,
    };
    assert_eq!(
        outer.field(0).and_then(value_as::<String>),
        Some(&"north".to_owned())
    );
    assert_eq!(outer.field(1).and_then(value_as::<u64>), Some(&7));
    assert_eq!(outer.field(4).and_then(value_as::<bool>), Some(&true));
    assert_eq!(outer.field(7).and_then(value_as::<u8>), Some(&9));
    assert!(outer.field(8).is_none());
    for (rank, field) in Outer::TYPE_DESC.fields.iter().enumerate() {
        let child = outer.field(rank).ok_or("every rank has its field")?;
        assert!(
            child.type_desc().same_type(field.type_desc()),
            "{}",
            field.name
        );
    }
    outer.field_mut(2).ok_or("the misses")?.set_from(&5u32)?;
    outer.field_mut(7).ok_or("the extra")?.set_from(&1u8)?;
    assert!(outer.field_mut(8).is_none());
    assert_eq!((outer.report.counts.misses, outer.extra), (5, 1));
    let mut only = Only::default();
    only.field_mut(0).ok_or("the hits")?.set_from(&2u64)?;
    assert_eq!(only.counts.hits, 2);
    assert!(only.field(3).is_none());
    Ok(())
}

#[test]
fn a_flattened_structure_starts_as_its_default() {
    assert_eq!(Report::starting(), Some(Report::default()));
    assert!(Report::TYPE_DESC.default_value.is_some());
}

#[test]
fn a_time_code_finds_its_format_among_the_flattened_fields() -> Outcome {
    // The `///` of the flattened field stays in Rust: the fields of `Timing` describe
    // themselves, with their own documentation, and no field is named for it.
    assert_eq!(names(Clip::TYPE_DESC), ["start", "at", "format"]);
    let docs: Vec<_> = Clip::TYPE_DESC
        .fields
        .iter()
        .map(|field| field.texts.doc())
        .collect();
    let own: Vec<_> = Timing::TYPE_DESC
        .fields
        .iter()
        .map(|field| field.texts.doc())
        .collect();
    assert_eq!(docs[1..], own[..]);
    let clip = Clip {
        start: LATER,
        timing: Timing {
            at: LATER,
            format: FILM,
        },
    };
    let mut read = Clip::default();
    transfer(&clip, &mut read)?;
    assert_eq!(read, clip);
    // A frame past the rate of the format flattened beside it is refused: the format was found.
    let late = Clip {
        start: Timecode {
            frames: 30,
            ..LATER
        },
        ..clip
    };
    let refused = transfer(&late, &mut Clip::default())
        .err()
        .ok_or("a frame past the rate is refused")?;
    assert!(
        format!("{refused:?}").contains("a time code of the format of its field"),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn a_flattened_field_starts_as_its_type_does() -> Outcome {
    // Its own field by its `default`, its flattened field by the starting value of its type:
    // a starting value shown, as its twin written flat shows one.
    assert!(Tally::TYPE_DESC.default_value.is_some());
    assert!(WrittenTally::TYPE_DESC.default_value.is_some());
    let started = Tally::starting().ok_or("a tally starts")?;
    assert_eq!(
        (
            started.name.as_str(),
            started.counts.hits,
            started.counts.misses
        ),
        ("tally", 3, 0)
    );
    let boxed = (Tally::TYPE_DESC.default_value.ok_or("a boxed start")?)();
    assert_eq!(value_as::<Tally>(&*boxed), Some(&started));
    let mut read = WrittenTally::starting().ok_or("its twin starts")?;
    transfer(&started, &mut read)?;
    assert_eq!(read.hits, 3);
    // A flattened type without a starting value leaves its owner without one.
    assert!(NoStart::TYPE_DESC.default_value.is_none());
    assert!(Unstarted::TYPE_DESC.default_value.is_none());
    Ok(())
}

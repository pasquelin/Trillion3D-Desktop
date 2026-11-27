//! The reader and the writer of each kind (docs/design/ecs.md §14, lot L1 and its passes):
//! `relation`, `asset_ref`, `rate`, `timecode`, `timecode_format`, `cell_key`, `text_key`,
//! and the identities, names, references and positions.

use core::num::NonZeroU32;

use t3dd_base::{AssetId, ColorSpace, Nanos, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_collections::intern;
use t3dd_reflect::{
    Admitted, CellCoords, FieldDesc, FieldFlags, ReflectError, Reflected, TimecodeFormatSource,
    ValueEvent as E, ValueKind,
};

use crate::Outcome;
use crate::reader::{path, read_into, span_of};
use crate::trace::trace;
use crate::types::{FILM, Kinds, Link, MIDNIGHT, TRACK_FIELDS};

/// The drop-frame format of NTSC video: 30000/1001, frame numbers dropped.
fn ntsc() -> Result<TimecodeFormat, t3dd_base::BaseError> {
    Ok(TimecodeFormat {
        rate: Rate::new(30_000, 1001)?,
        drop_frame: true,
    })
}

/// A value of every kind.
pub fn kinds_sample() -> Result<Kinds, Box<dyn std::error::Error>> {
    Ok(Kinds {
        target: RawHandle::new(17, NonZeroU32::new(3).ok_or("a generation above zero")?),
        mesh: AssetId::from_bits(0x0123_4567_89ab_cdef_0011_2233_4455_6677),
        rate: Rate::new(24_000, 1001)?,
        at: Timecode {
            hours: 1,
            minutes: 2,
            seconds: 3,
            frames: 4,
        },
        source_format: ntsc()?,
        mark: Timecode {
            hours: 0,
            minutes: 1,
            seconds: 0,
            frames: 2,
        },
        cell: CellCoords {
            level: 3,
            x: 12,
            y: -4,
            z: 0,
        },
        title: String::from("menu.start"),
        name: Some(intern("player_one")?),
        link: Link { strength: 0.5 },
        big: u64::MAX,
        exact: -42,
        stable: StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2a),
        elapsed: Nanos(1000),
        color: [1.0, 0.5, 0.25, 1.0],
    })
}

/// The events of `kinds_sample`, the time code of `mark` before its format.
fn kinds_events() -> Vec<E<'static>> {
    vec![
        E::TableStart,
        E::Key("target"),
        E::Text("17v3"),
        E::Key("mesh"),
        E::Text("0123456789abcdef0011223344556677"),
        E::Key("rate"),
        E::Text("24000/1001"),
        E::Key("at"),
        E::Text("01:02:03:04"),
        E::Key("mark"),
        E::Text("00:01:00;02"),
        E::Key("source_format"),
        E::TableStart,
        E::Key("rate"),
        E::Text("30000/1001"),
        E::Key("drop_frame"),
        E::Bool(true),
        E::TableEnd,
        E::Key("cell"),
        E::Text("L3:12,-4,0"),
        E::Key("title"),
        E::Text("menu.start"),
        E::Key("name"),
        E::Text("player_one"),
        E::Key("link"),
        E::TableStart,
        E::Key("strength"),
        E::Float(0.5),
        E::TableEnd,
        E::Key("big"),
        E::Text("18446744073709551615"),
        E::Key("exact"),
        E::Int(-42),
        E::Key("stable"),
        E::Text("1f2c4a1b7e3d5f60-000000000000002a"),
        E::Key("elapsed"),
        E::Int(1000),
        E::Key("color"),
        E::ListStart,
        E::Float(1.0),
        E::Float(0.5),
        E::Float(0.25),
        E::Float(1.0),
        E::ListEnd,
        E::TableEnd,
    ]
}

#[test]
fn every_kind_is_read() -> Outcome {
    let mut kinds = Kinds::default();
    assert_eq!(read_into(&mut kinds, &kinds_events()), []);
    assert_eq!(kinds, kinds_sample()?);
    // A whole rate also as an integer.
    let mut rate = Rate::whole(1);
    assert_eq!(read_into(&mut rate, &[E::Int(120)]), []);
    assert_eq!(rate, Rate::whole(120));
    assert_eq!(
        read_into(&mut rate, &[E::Int(0)])[0].error,
        ReflectError::OutOfRange
    );
    Ok(())
}

#[test]
fn every_kind_is_written() -> Outcome {
    let written = trace(&kinds_sample()?);
    assert_eq!(
        written,
        "test.kinds{target=entity:17v3,\
         mesh=asset:0123456789abcdef0011223344556677,\
         rate=rate:24000/1001,\
         at=timecode:01:02:03:04(known),\
         source_format=base.timecode_format{rate=rate:30000/1001,drop_frame=true},\
         mark=timecode:00:01:00;02(known),\
         cell=cell:L3:12,-4,0,\
         title=key:menu.start,\
         name=name:player_one,\
         link=test.link{strength=0.5f32},\
         big=18446744073709551615u64,\
         exact=-42i64,\
         stable=id:1f2c4a1b7e3d5f60-000000000000002a,\
         elapsed=base.nanos{0=1000u64},\
         color=4[1.0f32,0.5f32,0.25f32,1.0f32]}"
    );
    // A time code alone: its format is not known.
    let alone = trace(&Timecode {
        hours: 0,
        minutes: 0,
        seconds: 1,
        frames: 0,
    });
    assert_eq!(alone, "timecode:00:00:01:00(unknown)");
    Ok(())
}

#[test]
fn kinds_refuse_what_is_not_their_form() -> Outcome {
    let cases: [(&str, E<'_>, ReflectError, u32); 10] = [
        ("target", E::Text("17v0"), ReflectError::TextInvalid, 0),
        ("mesh", E::Text("0123"), ReflectError::TextInvalid, 1),
        ("rate", E::Text("29.97"), ReflectError::TextInvalid, 2),
        ("at", E::Text("01:00:00;00"), ReflectError::TextInvalid, 3),
        ("at", E::Text("00:00:00:24"), ReflectError::TextInvalid, 3),
        ("cell", E::Text("L3:1,2"), ReflectError::TextInvalid, 6),
        (
            "title",
            E::Text("Press start"),
            ReflectError::TextInvalid,
            7,
        ),
        ("stable", E::Text("nope"), ReflectError::TextInvalid, 12),
        ("big", E::Text("-1"), ReflectError::TextInvalid, 10),
        ("cell", E::Int(3), ReflectError::TypeMismatch, 6),
    ];
    for (name, event, refusal, rank) in cases {
        let mut kinds = Kinds::default();
        let errors = read_into(
            &mut kinds,
            &[E::TableStart, E::Key(name), event, E::TableEnd],
        );
        assert_eq!(errors.len(), 1, "{name}: {event:?}");
        assert_eq!(
            (errors[0].error, errors[0].path),
            (refusal, path(&[rank])?),
            "{name}"
        );
        assert_eq!(kinds, Kinds::default(), "{name}: nothing written");
    }
    // The form expected is named.
    let mut kinds = Kinds::default();
    let errors = read_into(
        &mut kinds,
        &[
            E::TableStart,
            E::Key("title"),
            E::Text("Press start"),
            E::TableEnd,
        ],
    );
    assert!(matches!(errors[0].admitted, Admitted::Form(form) if form.contains("key of text")));
    Ok(())
}

#[test]
fn a_time_code_checked_against_its_neighbor_format() -> Outcome {
    // 00:01:00;00 is a number the drop-frame rule skips, in the format read after it.
    let mut kinds = Kinds::default();
    let events = [
        E::TableStart,
        E::Key("mark"),
        E::Text("00:01:00;00"),
        E::Key("source_format"),
        E::TableStart,
        E::Key("rate"),
        E::Text("30000/1001"),
        E::Key("drop_frame"),
        E::Bool(true),
        E::TableEnd,
        E::TableEnd,
    ];
    let errors = read_into(&mut kinds, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::TextInvalid, path(&[5])?)
    );
    assert_eq!(errors[0].span, span_of(2));
    // Refused, it was never written: the time code is the one before the reading.
    assert_eq!(kinds.mark, MIDNIGHT);
    assert_eq!(kinds.source_format, ntsc()?);
    // Without the drop-frame rule, the semicolon is refused.
    let mut film = Kinds::default();
    let errors = read_into(
        &mut film,
        &[
            E::TableStart,
            E::Key("mark"),
            E::Text("00:00:01;00"),
            E::TableEnd,
        ],
    );
    assert_eq!(errors[0].error, ReflectError::TextInvalid);
    assert_eq!(film.source_format, FILM);
    assert_eq!(film.mark, MIDNIGHT);
    Ok(())
}

#[test]
fn a_time_code_is_checked_when_only_its_format_changes() -> Outcome {
    // 00:01:00:00 is an image at 24 per second, a number the drop-frame rule skips at NTSC.
    let minute = Timecode {
        hours: 0,
        minutes: 1,
        seconds: 0,
        frames: 0,
    };
    let mut kinds = Kinds {
        mark: minute,
        ..Kinds::default()
    };
    let events = [
        E::TableStart,
        E::Key("source_format"),
        E::TableStart,
        E::Key("rate"),
        E::Text("30000/1001"),
        E::Key("drop_frame"),
        E::Bool(true),
        E::TableEnd,
        E::TableEnd,
    ];
    let errors = read_into(&mut kinds, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    // The format is refused, where it was given, and keeps the value it had; the time code
    // in place stays.
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::TextInvalid, path(&[4])?)
    );
    assert_eq!(errors[0].span, span_of(2));
    assert_eq!((kinds.source_format, kinds.mark), (FILM, minute));
    // A time code that fits both formats is not refused.
    let mut kinds = Kinds::default();
    assert_eq!(read_into(&mut kinds, &events), []);
    Ok(())
}

#[test]
fn the_descriptors_say_each_kind() {
    let fields = Kinds::TYPE_DESC.fields;
    let kinds: Vec<ValueKind> = fields.iter().map(|field| field.value_kind).collect();
    assert_eq!(kinds[0], ValueKind::EntityHandle);
    assert!(fields[0].flags.contains(FieldFlags::ENTITY_REF));
    // A list or an optional value of references is marked as well, by the kind of its
    // item; the flags a descriptor adds join those, and do not replace them.
    let targets = &TRACK_FIELDS[5];
    assert_eq!(targets.item_kind, ValueKind::EntityHandle);
    assert!(targets.flags.contains(FieldFlags::ENTITY_REF));
    let focus = &TRACK_FIELDS[6];
    assert!(
        focus
            .flags
            .contains(FieldFlags::ENTITY_REF.union(FieldFlags::REPLICATED))
    );
    assert!(focus.flags.contains(FieldFlags::SAVED));
    let unsaved = FieldDesc::of::<RawHandle>("transient").without_flags(FieldFlags::SAVED);
    assert!(!unsaved.flags.contains(FieldFlags::SAVED));
    assert!(unsaved.flags.contains(FieldFlags::ENTITY_REF));
    assert_eq!(kinds[1], ValueKind::AssetRef);
    assert_eq!(kinds[2], ValueKind::Rate);
    assert_eq!(
        kinds[3],
        ValueKind::Timecode {
            format: TimecodeFormatSource::Fixed(FILM)
        }
    );
    assert_eq!(kinds[4], ValueKind::TimecodeFormat);
    assert_eq!(
        kinds[5],
        ValueKind::Timecode {
            format: TimecodeFormatSource::Field("source_format")
        }
    );
    assert_eq!(kinds[6], ValueKind::CellKey);
    assert_eq!(kinds[7], ValueKind::TextKey);
    assert_eq!(kinds[8], ValueKind::Optional);
    assert_eq!(
        fields[8].type_desc().item().map(|item| item.value_kind),
        Some(ValueKind::Name)
    );
    assert_eq!(kinds[9], ValueKind::Relation);
    assert_eq!(Link::TYPE_DESC.value_kind, ValueKind::Relation);
    assert_eq!(fields[14].color_space, Some(ColorSpace::LinearSrgb));
    for (kind, label) in [
        (ValueKind::Relation, "relation"),
        (ValueKind::AssetRef, "asset_ref"),
        (ValueKind::Rate, "rate"),
        (kinds[3], "timecode"),
        (ValueKind::TimecodeFormat, "timecode_format"),
        (ValueKind::CellKey, "cell_key"),
        (ValueKind::TextKey, "text_key"),
    ] {
        assert_eq!(kind.label(), label);
    }
    assert!(ValueKind::CellKey.is_scalar() && !ValueKind::Relation.is_scalar());
}

#[test]
fn a_format_without_its_rate_reads_24_images_per_second() -> Outcome {
    // An item of a list starts from the starting format, and an absent field keeps it: the
    // meaning of a document already written.
    let mut formats: Vec<TimecodeFormat> = Vec::new();
    let events = [
        E::ListStart,
        E::TableStart,
        E::Key("drop_frame"),
        E::Bool(false),
        E::TableEnd,
        E::ListEnd,
    ];
    assert_eq!(read_into(&mut formats, &events), []);
    assert_eq!(
        formats,
        [TimecodeFormat {
            rate: Rate::whole(24),
            drop_frame: false,
        }]
    );
    Ok(())
}

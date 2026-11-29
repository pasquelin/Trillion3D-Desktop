//! A derived type of each kind, each attribute in its descriptor, the starting values, and
//! the attributes of the editor (docs/design/ecs.md §3.14, §3.22.7).

use core::num::NonZeroU32;

use t3dd_base::{
    AssetId, ColorSpace, NameKey, PhotometricUnit, Rate, RawHandle, StableId, Timecode,
    TimecodeFormat,
};
use t3dd_collections::{NameId, intern};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_reflect::{
    CellCoords, EditorDisplay, FieldDesc, FieldFlags, LengthRange, NumericRange, Reflect,
    ReflectError, Reflected, TextPattern, TimecodeFormatSource, TypeKind, Unit, ValueKind,
    resolve_mut, shape_hash,
};

use crate::Outcome;
use crate::recorder::write_then_read as transfer;

/// A link, as `relation` declares it.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.follow", relation)]
pub struct Follow {
    #[reflect(range(0.0..=1.0), unit = "ratio")]
    pub weight: f32,
}

/// What a light carries.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.mode", version = 3, alias("demo.old_mode"))]
pub enum Mode {
    #[default]
    Off,
    /// Steady.
    #[reflect(rename = "on", editor(title = "On"))]
    Steady,
    #[reflect(alias("pulse"))]
    BlinkFast {
        period_ms: u32,
    },
    Ranked(u8, #[reflect(skip)] u8),
    Aimed(RawHandle),
}

/// A type of each kind of value.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "demo.everything", version = 4)]
pub struct Everything {
    pub on: bool,
    #[reflect(range(-5..=5))]
    pub small: i8,
    #[reflect(range(1..=8), unit = "count(cascades)")]
    pub cascades: u8,
    #[reflect(unit = "count(workers)")]
    pub workers: u32,
    #[reflect(range(0.0..=100_000.0), unit = "lm")]
    pub flux: f32,
    #[reflect(unit = "dB")]
    pub gain: f64,
    #[reflect(unit = "LKFS")]
    pub loudness: f32,
    #[reflect(unit = "samples")]
    pub block: u32,
    #[reflect(length(1..=16), pattern = "^[a-z_]+$")]
    pub label: String,
    #[reflect(text_key)]
    pub title: String,
    #[reflect(text_key, length(0..=4))]
    pub lines: Vec<String>,
    pub name: NameId,
    pub stable: StableId,
    #[reflect(replicate = true, quantize = "net.position")]
    pub target: RawHandle,
    pub targets: Vec<RawHandle>,
    pub position: WorldPosition,
    pub mesh: AssetId,
    pub rate: Rate,
    #[reflect(timecode(format = "30000/1001", drop_frame = true))]
    pub start: Timecode,
    pub source: TimecodeFormat,
    #[reflect(timecode(format_field = "source"))]
    pub marks: Vec<Timecode>,
    pub cell: CellCoords,
    pub follow: Follow,
    pub mode: Mode,
    pub maybe: Option<u16>,
    pub corners: [u8; 3],
    pub axis: Vec3,
    pub turn: Quat,
    #[reflect(color_space = "acescg", editor(display = "color"))]
    pub tint: [f32; 3],
    #[reflect(read_only, saved = false)]
    pub seen: u64,
    #[reflect(replicate = false)]
    pub local: u8,
    #[reflect(skip)]
    pub cache: Vec<u8>,
    #[reflect(rename = "renamed", alias("former"))]
    pub r#type: u8,
}

/// A value of every kind, at rest.
fn everything() -> Result<Everything, Box<dyn std::error::Error>> {
    Ok(Everything {
        on: false,
        small: 0,
        cascades: 4,
        workers: 0,
        flux: 0.0,
        gain: 0.0,
        loudness: 0.0,
        block: 0,
        label: String::from("a"),
        title: String::from("menu.start"),
        lines: Vec::new(),
        name: intern("demo")?,
        stable: StableId::from_bits(0),
        target: RawHandle::new(0, NonZeroU32::MIN),
        targets: Vec::new(),
        position: WorldPosition::default(),
        mesh: AssetId::from_bits(0),
        rate: Rate::whole(24),
        start: Timecode {
            hours: 0,
            minutes: 0,
            seconds: 0,
            frames: 0,
        },
        source: TimecodeFormat {
            rate: Rate::whole(25),
            drop_frame: false,
        },
        marks: Vec::new(),
        cell: CellCoords::default(),
        follow: Follow::default(),
        mode: Mode::Off,
        maybe: None,
        corners: [0; 3],
        axis: Vec3::default(),
        turn: Quat::default(),
        tint: [1.0; 3],
        seen: 0,
        local: 0,
        cache: Vec::new(),
        r#type: 0,
    })
}

#[test]
fn a_type_of_each_kind() -> Outcome {
    let desc = Everything::TYPE_DESC;
    assert_eq!(
        (desc.stable_name, desc.version, desc.kind),
        ("demo.everything", 4, TypeKind::Struct)
    );
    // The skipped field is not described; the others are, in order, by their stable names.
    let names: Vec<&str> = desc.fields.iter().map(|field| field.name).collect();
    assert_eq!(names.len(), 32);
    assert!(!names.contains(&"cache"));
    assert_eq!(names.last(), Some(&"renamed"));
    let field = |name: &str| {
        desc.fields
            .iter()
            .find(|field| field.name == name)
            .copied()
            .ok_or_else(|| format!("no field `{name}`"))
    };
    let kinds = [
        ("on", ValueKind::Bool),
        (
            "small",
            ValueKind::Int {
                bits: 8,
                signed: true,
            },
        ),
        ("name", ValueKind::Name),
        ("stable", ValueKind::StableId),
        ("target", ValueKind::EntityHandle),
        ("position", ValueKind::WorldPosition),
        ("mesh", ValueKind::AssetRef),
        ("rate", ValueKind::Rate),
        ("source", ValueKind::TimecodeFormat),
        ("cell", ValueKind::CellKey),
        ("follow", ValueKind::Relation),
        ("mode", ValueKind::Composite),
        ("maybe", ValueKind::Optional),
        ("corners", ValueKind::List { fixed: Some(3) }),
        ("title", ValueKind::TextKey),
    ];
    for (name, kind) in kinds {
        assert_eq!(field(name)?.value_kind, kind, "{name}");
    }
    assert_eq!(field("lines")?.value_kind, ValueKind::List { fixed: None });
    assert_eq!(field("lines")?.item_kind, ValueKind::TextKey);
    assert_eq!(field("lines")?.length, Some(LengthRange { min: 0, max: 4 }));
    assert_eq!(
        field("start")?.value_kind,
        ValueKind::Timecode {
            format: TimecodeFormatSource::Fixed(TimecodeFormat {
                rate: Rate::new_const(30_000, 1001),
                drop_frame: true,
            })
        }
    );
    assert_eq!(
        field("marks")?.item_kind,
        ValueKind::Timecode {
            format: TimecodeFormatSource::Field("source")
        }
    );
    // Bounds by the kind of the field; units of the closed list, counts and light included.
    assert_eq!(
        field("small")?.range,
        Some(NumericRange::Signed { min: -5, max: 5 })
    );
    assert_eq!(
        field("cascades")?.range,
        Some(NumericRange::Unsigned { min: 1, max: 8 })
    );
    assert_eq!(
        field("flux")?.range,
        Some(NumericRange::Float {
            min: 0.0,
            max: 100_000.0
        })
    );
    assert_eq!(
        field("cascades")?.unit,
        Some(Unit::Count("count(cascades)"))
    );
    assert_eq!(field("workers")?.unit.and_then(Unit::noun), Some("workers"));
    assert_eq!(
        field("flux")?.unit,
        Some(Unit::Light(PhotometricUnit::LuminousFlux))
    );
    assert_eq!(field("gain")?.unit, Some(Unit::Decibel));
    assert_eq!(field("loudness")?.unit, Some(Unit::Lkfs));
    assert_eq!(field("block")?.unit, Some(Unit::Sample));
    assert_eq!(
        field("label")?.pattern.map(TextPattern::text),
        Some("^[a-z_]+$")
    );
    assert_eq!(field("tint")?.color_space, Some(ColorSpace::AcesCg));
    // Flags: saved by default, references marked by their kind, the attributes added.
    assert_eq!(field("on")?.flags, FieldFlags::SAVED);
    assert!(
        field("target")?.flags.contains(
            FieldFlags::SAVED
                .union(FieldFlags::ENTITY_REF)
                .union(FieldFlags::REPLICATED)
        )
    );
    assert!(field("targets")?.flags.contains(FieldFlags::ENTITY_REF));
    assert!(
        field("position")?
            .flags
            .contains(FieldFlags::WORLD_POSITION)
    );
    assert_eq!(field("seen")?.flags, FieldFlags::READ_ONLY);
    // `replicate = false` says the field is not sent, whatever its component: no flag.
    assert_eq!(field("local")?.flags, FieldFlags::SAVED);
    assert!(!field("local")?.flags.contains(FieldFlags::REPLICATED));
    assert_eq!(field("target")?.quantize, Some("net.position"));
    assert_eq!(field("renamed")?.aliases, ["former"]);

    // The variants, named in `snake_case` or renamed, their fields by name or by rank.
    let mode = Mode::TYPE_DESC;
    let variants: Vec<(&str, TypeKind, usize)> = mode
        .variants
        .iter()
        .map(|variant| (variant.name, variant.kind, variant.fields.len()))
        .collect();
    assert_eq!(
        variants,
        [
            ("off", TypeKind::Struct, 0),
            ("on", TypeKind::Struct, 0),
            ("blink_fast", TypeKind::Struct, 1),
            ("ranked", TypeKind::Tuple, 1),
            ("aimed", TypeKind::Tuple, 1),
        ]
    );
    assert_eq!(mode.variants[2].aliases, ["pulse"]);
    assert_eq!((mode.version, mode.aliases), (3, &["demo.old_mode"][..]));
    assert_eq!(Follow::VALUE_KIND, ValueKind::Relation);
    Ok(())
}

#[test]
fn derived_values_read_and_write_by_rank() -> Outcome {
    let mut value = everything()?;
    // A field by its path: the rank among the reflected fields, the skipped one left out.
    let renamed = Everything::TYPE_DESC
        .field_rank("former")
        .ok_or("by its alias")?;
    let mut path = t3dd_reflect::FieldPath::EMPTY;
    path.push(u32::try_from(renamed)?)?;
    resolve_mut(&mut value, &path)?.set_from(&7u8)?;
    assert_eq!(value.r#type, 7);
    // A read-only field is never written by path.
    let mut path = t3dd_reflect::FieldPath::EMPTY;
    path.push(u32::try_from(
        Everything::TYPE_DESC.field_rank("seen").ok_or("seen")?,
    )?)?;
    assert!(matches!(
        resolve_mut(&mut value, &path),
        Err(ReflectError::ReadOnly)
    ));

    // Every kind goes through the walk and the reader, into another value.
    value.mode = Mode::BlinkFast { period_ms: 250 };
    value.targets = vec![RawHandle::new(3, NonZeroU32::MIN)];
    value.marks = vec![Timecode {
        hours: 1,
        minutes: 0,
        seconds: 0,
        frames: 12,
    }];
    value.cache = vec![1, 2];
    let mut back = everything()?;
    transfer(&value, &mut back)?;
    assert_eq!(back.cache, Vec::<u8>::new(), "a skipped field is not read");
    back.cache = value.cache.clone();
    assert_eq!(back, value);

    // A variant made current, its fields at their starting values; a skipped field of a
    // variant at its own.
    let mut mode = Mode::Off;
    mode.select_variant(3)?;
    assert_eq!(mode, Mode::Ranked(0, 0));
    assert_eq!(mode.variant_rank(), Some(3));
    assert!(matches!(
        mode.select_variant(9),
        Err(ReflectError::NoSuchField)
    ));
    // A variant whose field has no starting value: only from a value.
    assert!(matches!(
        mode.select_variant(4),
        Err(ReflectError::NoDefault)
    ));
    let handle = RawHandle::new(5, NonZeroU32::MIN);
    mode.select_variant_with(4, &handle)?;
    assert_eq!(mode, Mode::Aimed(handle));
    mode.select_variant_with(4, &RawHandle::new(6, NonZeroU32::MIN))?;
    assert_eq!(mode, Mode::Aimed(RawHandle::new(6, NonZeroU32::MIN)));
    assert!(mode.field(0).is_some() && mode.field(1).is_none());
    Ok(())
}

/// A grade in two spaces a project names.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.grade")]
pub struct Grade {
    #[reflect(color_space = "named:studio_log", editor(display = "color"))]
    pub lift: [f32; 3],
    #[reflect(color_space = "named:print_log")]
    pub gain: [f32; 3],
}

#[test]
fn named_color_space_accepted() -> Outcome {
    let fields = Grade::TYPE_DESC.fields;
    assert_eq!(
        fields[0].color_space,
        Some(ColorSpace::Named(NameKey::new("studio_log")?))
    );
    assert_eq!(
        fields[1].color_space,
        Some(ColorSpace::Named(NameKey::new("print_log")?))
    );
    // The space counts in the shape, by its name.
    let lift_alone = [fields[0]];
    let gain_renamed = [FieldDesc::of::<[f32; 3]>("lift")
        .with_color_space(ColorSpace::Named(NameKey::new("print_log")?))];
    assert_ne!(
        shape_hash(TypeKind::Struct, ValueKind::Composite, &lift_alone, &[]),
        shape_hash(TypeKind::Struct, ValueKind::Composite, &gain_renamed, &[])
    );
    Ok(())
}

/// A structure whose fields each say their default, without `Default`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "demo.budget")]
pub struct Budget {
    #[reflect(default = 64, range(1..=4096), unit = "count(voices)")]
    pub voices: u32,
    #[reflect(default)]
    pub label: String,
    #[reflect(skip, default = vec![1, 2])]
    pub scratch: Vec<u8>,
}

/// A structure without a starting value.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "demo.pin")]
pub struct Pin {
    pub target: RawHandle,
}

/// A structure that says its starting value is its `Default`.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.settings", default)]
pub struct Settings {
    pub level: u8,
}

#[test]
fn starting_values_from_default_or_from_every_field() -> Outcome {
    // From `Default`, unboxed and boxed alike.
    let starting = Mode::starting().ok_or("Mode has a default")?;
    assert_eq!(starting, Mode::Off);
    let boxed = (Mode::TYPE_DESC.default_value.ok_or("boxed")?)();
    assert_eq!(t3dd_reflect::value_as::<Mode>(&*boxed), Some(&Mode::Off));
    assert_eq!(Settings::starting(), Some(Settings::default()));
    // From the default of every field.
    let budget = Budget::starting().ok_or("every field has a default")?;
    assert_eq!(
        budget,
        Budget {
            voices: 64,
            label: String::new(),
            scratch: vec![1, 2],
        }
    );
    let boxed = (Budget::TYPE_DESC.default_value.ok_or("boxed")?)();
    assert_eq!(t3dd_reflect::value_as::<Budget>(&*boxed), Some(&budget));
    // None: a reference to an entity has no starting value.
    assert!(Pin::starting().is_none() && Pin::TYPE_DESC.default_value.is_none());
    let mut pin = Pin {
        target: RawHandle::new(1, NonZeroU32::MIN),
    };
    transfer(
        &Pin {
            target: RawHandle::new(2, NonZeroU32::MIN),
        },
        &mut pin,
    )?;
    assert_eq!(pin.target, RawHandle::new(2, NonZeroU32::MIN));
    // A list of a derived type grows from the starting value of its item, unboxed.
    let mut list: Vec<Budget> = Vec::new();
    list.resize_items(2)?;
    assert_eq!(list, [budget.clone(), budget]);
    Ok(())
}

/// A component as the editor lists it: a category, three fields in an order of display, a
/// section, a reference to an entity without any attribute.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "demo.camera", editor(category = "rendering", title = "Camera"))]
pub struct Camera {
    /// Where it looks.
    #[reflect(editor(order = 3, group = "aim"))]
    pub target: RawHandle,
    #[reflect(
        unit = "deg",
        editor(order = 1, display = "angle", title = "Field of view")
    )]
    pub fov: f32,
    #[reflect(editor(order = 2, group = "aim", multi_edit = false))]
    pub near: f32,
    #[reflect(editor(hidden))]
    pub internal: u32,
    #[reflect(editor(category = "debug", display = "slider"), range(0.0..=1.0))]
    pub exposure: f32,
}

#[test]
fn editor_attributes_in_descriptor() {
    let desc = Camera::TYPE_DESC;
    let texts = |rank: usize| desc.fields[rank].texts;
    if !cfg!(feature = "descriptions") {
        // Without the level "texts", nothing of the editor is kept.
        assert_eq!(desc.texts.category(), None);
        assert!(desc.fields.iter().all(|field| field.texts.order().is_none()
            && field.texts.multi_edit().is_none()
            && field.texts.doc().is_none()));
        return;
    }
    assert_eq!(desc.texts.category(), Some("rendering"));
    assert_eq!(desc.texts.title(), Some("Camera"));
    // The order of display, read back, and the sections.
    let mut ordered: Vec<(u32, &str)> = desc
        .fields
        .iter()
        .filter_map(|field| field.texts.order().map(|order| (order, field.name)))
        .collect();
    ordered.sort_unstable();
    assert_eq!(ordered, [(1, "fov"), (2, "near"), (3, "target")]);
    assert_eq!(texts(0).group(), Some("aim"));
    assert_eq!(texts(2).group(), Some("aim"));
    assert_eq!(texts(0).doc(), Some("Where it looks."));
    assert_eq!(texts(1).title(), Some("Field of view"));
    assert_eq!(texts(1).display(), Some(EditorDisplay::Angle));
    assert_eq!(texts(3).display(), Some(EditorDisplay::Hidden));
    assert_eq!(texts(4).display(), Some(EditorDisplay::Slider));
    assert_eq!(texts(4).category(), Some("debug"));
    // A reference to an entity is never edited across objects, without saying it; a field
    // that says it is not either; any other is.
    assert_eq!(texts(0).multi_edit(), Some(false));
    assert_eq!(texts(2).multi_edit(), Some(false));
    assert_eq!(texts(1).multi_edit(), Some(true));
    // A variant keeps its title and its documentation.
    let steady = &Mode::TYPE_DESC.variants[1];
    assert_eq!(steady.texts.title(), Some("On"));
    assert_eq!(steady.texts.doc(), Some("Steady."));
    assert_eq!(
        Everything::TYPE_DESC.texts.doc(),
        Some("A type of each kind of value.")
    );
    let tint = Everything::TYPE_DESC
        .fields
        .iter()
        .find(|field| field.name == "tint")
        .map(|field| field.texts.display());
    assert_eq!(tint, Some(Some(EditorDisplay::Color)));
}

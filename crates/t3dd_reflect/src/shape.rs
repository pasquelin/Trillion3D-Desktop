//! The fingerprint of the shape of a type, computed at compile time: for each field, its
//! name, its aliases, its kind (with the kind of its item, for a list or an optional value,
//! and the source of the format of a time code), its unit and its color space; for each
//! variant, the same.
//! Bounds, texts and flags do not enter: changing them is never dangerous for a document.
//!
//! The bytes mixed, and the tags below, are a stable format: the fingerprints recorded in
//! the repository compare against them. A tag never changes, and a retired one is never
//! reused.

use t3dd_base::ColorSpace;

use crate::desc::{FieldDesc, TimecodeFormatSource, TypeKind, ValueKind, VariantDesc};
use crate::unit::Unit;

/// Fixed (standard): FNV-1a, 64 bits: the starting value (the offset basis of the published
/// algorithm).
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// Fixed (standard): FNV-1a, 64 bits: the multiplier (the prime of the published algorithm).
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

// Separators between the parts mixed, so that two different shapes never mix the same
// bytes: each a mark of the frozen format of the fingerprint.

/// Fixed (format): the mark of the end of a text.
const END_OF_TEXT: u8 = 0;
/// Fixed (format): the mark before a field.
const FIELD_MARK: u8 = 0xf1;
/// Fixed (format): the mark before a former name.
const ALIAS_MARK: u8 = 0xf2;
/// Fixed (format): the mark before a variant.
const VARIANT_MARK: u8 = 0xf3;
/// Fixed (format): the mark of a field without unit.
const NO_UNIT: u8 = 0xf4;
/// Fixed (format): the mark of a field without color space.
const NO_COLOR_SPACE: u8 = 0xf5;
/// Fixed (format): the mark before a color space a project names.
const NAMED_COLOR_SPACE: u8 = 0xf6;
/// Fixed (format): the mark before the count of items of an array.
const FIXED_COUNT_MARK: u8 = 0xf7;
/// Fixed (format): the mark before the kind of the item of a list or an optional value.
const ITEM_MARK: u8 = 0xf8;
/// Fixed (format): the mark of a time code whose format is not said.
const FORMAT_UNSET: u8 = 0xf9;
/// Fixed (format): the mark before the fixed format of a time code.
const FORMAT_FIXED: u8 = 0xfa;
/// Fixed (format): the mark before the neighbor field that holds the format of a time code.
const FORMAT_FIELD: u8 = 0xfb;

/// The stable tag of each kind of a type.
struct TypeKindTags {
    structure: u8,
    enumeration: u8,
    tuple: u8,
    opaque: u8,
}

/// Fixed (format): the stable tag of each kind of a type in the fingerprint: a tag never
/// changes, and a retired one is never reused.
const TYPE_KIND_TAGS: TypeKindTags = TypeKindTags {
    structure: 1,
    enumeration: 2,
    tuple: 3,
    opaque: 4,
};

/// The stable tag of each kind of a value.
struct ValueKindTags {
    boolean: u8,
    int: u8,
    float: u8,
    text: u8,
    name: u8,
    stable_id: u8,
    entity_handle: u8,
    world_position: u8,
    composite: u8,
    list: u8,
    optional: u8,
    relation: u8,
    asset_ref: u8,
    rate: u8,
    timecode: u8,
    timecode_format: u8,
    cell_key: u8,
    text_key: u8,
}

/// Fixed (format): the stable tag of each kind of a value in the fingerprint: a tag never
/// changes, and a retired one is never reused.
const VALUE_KIND_TAGS: ValueKindTags = ValueKindTags {
    boolean: 1,
    int: 2,
    float: 3,
    text: 4,
    name: 5,
    stable_id: 6,
    entity_handle: 7,
    world_position: 8,
    composite: 9,
    list: 10,
    optional: 11,
    relation: 12,
    asset_ref: 13,
    rate: 14,
    timecode: 15,
    timecode_format: 16,
    cell_key: 17,
    text_key: 18,
};

/// The running hash: FNV-1a over 64 bits, also the fingerprint of an exported catalog. The
/// one FNV-1a of the engine: what needs a short, stable fingerprint of a name computed at
/// compile time calls it, never a copy.
#[derive(Clone, Copy)]
pub struct Fnv(u64);

impl Fnv {
    /// The hash of nothing yet.
    pub const fn start() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    /// The hash so far.
    pub const fn value(self) -> u64 {
        self.0
    }

    const fn byte(self, byte: u8) -> Self {
        Self((self.0 ^ byte as u64).wrapping_mul(FNV_PRIME))
    }

    /// The hash with `bytes` mixed in, one by one.
    pub const fn bytes(self, bytes: &[u8]) -> Self {
        let mut hash = self;
        let mut at = 0;
        while at < bytes.len() {
            hash = hash.byte(bytes[at]);
            at += 1;
        }
        hash
    }

    pub(crate) const fn text(self, text: &str) -> Self {
        self.bytes(text.as_bytes()).byte(END_OF_TEXT)
    }

    pub(crate) const fn word(self, word: u32) -> Self {
        self.bytes(&word.to_le_bytes())
    }
}

/// The stable tag of a shape.
const fn type_kind_tag(kind: TypeKind) -> u8 {
    match kind {
        TypeKind::Struct => TYPE_KIND_TAGS.structure,
        TypeKind::Enum => TYPE_KIND_TAGS.enumeration,
        TypeKind::Tuple => TYPE_KIND_TAGS.tuple,
        TypeKind::Opaque => TYPE_KIND_TAGS.opaque,
    }
}

/// Mixes the kind of a value: its stable tag and what it carries.
const fn mix_value_kind(hash: Fnv, kind: ValueKind) -> Fnv {
    let tags = VALUE_KIND_TAGS;
    match kind {
        ValueKind::Bool => hash.byte(tags.boolean),
        ValueKind::Int { bits, signed } => hash.byte(tags.int).byte(bits).byte(signed as u8),
        ValueKind::Float { bits } => hash.byte(tags.float).byte(bits),
        ValueKind::Text => hash.byte(tags.text),
        ValueKind::Name => hash.byte(tags.name),
        ValueKind::StableId => hash.byte(tags.stable_id),
        ValueKind::EntityHandle => hash.byte(tags.entity_handle),
        ValueKind::WorldPosition => hash.byte(tags.world_position),
        ValueKind::Composite => hash.byte(tags.composite),
        ValueKind::List { fixed } => match fixed {
            Some(count) => hash.byte(tags.list).byte(FIXED_COUNT_MARK).word(count),
            None => hash.byte(tags.list),
        },
        ValueKind::Optional => hash.byte(tags.optional),
        ValueKind::Relation => hash.byte(tags.relation),
        ValueKind::AssetRef => hash.byte(tags.asset_ref),
        ValueKind::Rate => hash.byte(tags.rate),
        ValueKind::Timecode { format } => mix_format_source(hash.byte(tags.timecode), format),
        ValueKind::TimecodeFormat => hash.byte(tags.timecode_format),
        ValueKind::CellKey => hash.byte(tags.cell_key),
        ValueKind::TextKey => hash.byte(tags.text_key),
    }
}

/// Mixes where the format of a time code comes from: none, a fixed format (its rate and
/// its rule of dropped frame numbers), or the name of the neighbor field that holds it.
const fn mix_format_source(hash: Fnv, source: TimecodeFormatSource) -> Fnv {
    match source {
        TimecodeFormatSource::Unset => hash.byte(FORMAT_UNSET),
        TimecodeFormatSource::Fixed(format) => hash
            .byte(FORMAT_FIXED)
            .word(format.rate.num())
            .word(format.rate.den())
            .byte(format.drop_frame as u8),
        TimecodeFormatSource::Field(name) => hash.byte(FORMAT_FIELD).text(name),
    }
}

/// Mixes a unit by its text.
const fn mix_unit(hash: Fnv, unit: Option<Unit>) -> Fnv {
    match unit {
        Some(unit) => hash.text(unit.as_str()),
        None => hash.byte(NO_UNIT),
    }
}

/// Mixes a color space by its text; a space a project names, by its mark and its name.
const fn mix_color_space(hash: Fnv, space: Option<ColorSpace>) -> Fnv {
    match space {
        Some(ColorSpace::Named(key)) => hash.byte(NAMED_COLOR_SPACE).text(key.as_str()),
        // Every space but a named one has a known text; one without would stop the
        // compilation of its descriptor.
        Some(known) => hash.text(match known.known_text() {
            Some(text) => text,
            None => panic!("a known color space has a text"),
        }),
        None => hash.byte(NO_COLOR_SPACE),
    }
}

/// Mixes the former names of a field or a variant.
const fn mix_aliases(mut hash: Fnv, aliases: &[&str]) -> Fnv {
    let mut at = 0;
    while at < aliases.len() {
        hash = hash.byte(ALIAS_MARK).text(aliases[at]);
        at += 1;
    }
    hash
}

/// Mixes the names and kinds of fields.
const fn mix_fields(mut hash: Fnv, fields: &[FieldDesc]) -> Fnv {
    let mut at = 0;
    while at < fields.len() {
        let field = &fields[at];
        hash = mix_aliases(hash.byte(FIELD_MARK).text(field.name), field.aliases);
        hash = mix_value_kind(hash, field.value_kind);
        hash = mix_value_kind(hash.byte(ITEM_MARK), field.item_kind);
        hash = mix_unit(hash, field.unit);
        hash = mix_color_space(hash, field.color_space);
        at += 1;
    }
    hash
}

/// The fingerprint of a shape. Called by the descriptor constructors and by the
/// derivation, at compile time.
pub const fn shape_hash(
    kind: TypeKind,
    value_kind: ValueKind,
    fields: &[FieldDesc],
    variants: &[VariantDesc],
) -> u64 {
    let mut hash = Fnv::start().byte(type_kind_tag(kind));
    hash = mix_value_kind(hash, value_kind);
    hash = mix_fields(hash, fields);
    let mut at = 0;
    while at < variants.len() {
        let variant = &variants[at];
        hash = mix_aliases(hash.byte(VARIANT_MARK).text(variant.name), variant.aliases);
        hash = hash.byte(type_kind_tag(variant.kind));
        hash = mix_fields(hash, variant.fields);
        at += 1;
    }
    hash.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_matches_the_published_vectors() {
        // FNV-1a 64 of the empty text and of "a", from the published test vectors.
        assert_eq!(Fnv(FNV_OFFSET_BASIS).0, 0xcbf2_9ce4_8422_2325);
        assert_eq!(Fnv(FNV_OFFSET_BASIS).byte(b'a').0, 0xaf63_dc4c_8601_ec8c);
    }
}

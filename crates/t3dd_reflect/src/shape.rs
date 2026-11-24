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

/// FNV-1a, 64 bits: the starting value (the offset basis of the published algorithm).
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a, 64 bits: the multiplier (the prime of the published algorithm).
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Separators between the parts mixed, so that two different shapes never mix the same
/// bytes.
const END_OF_TEXT: u8 = 0;
const FIELD_MARK: u8 = 0xf1;
const ALIAS_MARK: u8 = 0xf2;
const VARIANT_MARK: u8 = 0xf3;
const NO_UNIT: u8 = 0xf4;
const NO_COLOR_SPACE: u8 = 0xf5;
const NAMED_COLOR_SPACE: u8 = 0xf6;
const FIXED_COUNT_MARK: u8 = 0xf7;
const ITEM_MARK: u8 = 0xf8;
const FORMAT_UNSET: u8 = 0xf9;
const FORMAT_FIXED: u8 = 0xfa;
const FORMAT_FIELD: u8 = 0xfb;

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
        TypeKind::Struct => 1,
        TypeKind::Enum => 2,
        TypeKind::Tuple => 3,
        TypeKind::Opaque => 4,
    }
}

/// Mixes the kind of a value: its stable tag and what it carries.
const fn mix_value_kind(hash: Fnv, kind: ValueKind) -> Fnv {
    match kind {
        ValueKind::Bool => hash.byte(1),
        ValueKind::Int { bits, signed } => hash.byte(2).byte(bits).byte(signed as u8),
        ValueKind::Float { bits } => hash.byte(3).byte(bits),
        ValueKind::Text => hash.byte(4),
        ValueKind::Name => hash.byte(5),
        ValueKind::StableId => hash.byte(6),
        ValueKind::EntityHandle => hash.byte(7),
        ValueKind::WorldPosition => hash.byte(8),
        ValueKind::Composite => hash.byte(9),
        ValueKind::List { fixed } => match fixed {
            Some(count) => hash.byte(10).byte(FIXED_COUNT_MARK).word(count),
            None => hash.byte(10),
        },
        ValueKind::Optional => hash.byte(11),
        ValueKind::Relation => hash.byte(12),
        ValueKind::AssetRef => hash.byte(13),
        ValueKind::Rate => hash.byte(14),
        ValueKind::Timecode { format } => mix_format_source(hash.byte(15), format),
        ValueKind::TimecodeFormat => hash.byte(16),
        ValueKind::CellKey => hash.byte(17),
        ValueKind::TextKey => hash.byte(18),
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

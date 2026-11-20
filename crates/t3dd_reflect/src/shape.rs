//! The fingerprint of the shape of a type, computed at compile time: for each field, its
//! name, its aliases, its kind, its unit and its color space; for each variant, the same.
//! Bounds, texts and flags do not enter: changing them is never dangerous for a document.
//!
//! The bytes mixed, and the tags below, are a stable format: the fingerprints recorded in
//! the repository compare against them. A tag never changes, and a retired one is never
//! reused.

use t3dd_base::ColorSpace;

use crate::desc::{FieldDesc, TypeKind, ValueKind, VariantDesc};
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

/// The running hash.
#[derive(Clone, Copy)]
struct Fnv(u64);

impl Fnv {
    const fn byte(self, byte: u8) -> Self {
        Self((self.0 ^ byte as u64).wrapping_mul(FNV_PRIME))
    }

    const fn text(self, text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut hash = self;
        let mut at = 0;
        while at < bytes.len() {
            hash = hash.byte(bytes[at]);
            at += 1;
        }
        hash.byte(END_OF_TEXT)
    }

    const fn word(self, word: u32) -> Self {
        let bytes = word.to_le_bytes();
        let mut hash = self;
        let mut at = 0;
        while at < bytes.len() {
            hash = hash.byte(bytes[at]);
            at += 1;
        }
        hash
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
        ValueKind::Timecode { .. } => hash.byte(15),
        ValueKind::TimecodeFormat => hash.byte(16),
        ValueKind::CellKey => hash.byte(17),
        ValueKind::TextKey => hash.byte(18),
    }
}

/// Mixes a unit by its text.
const fn mix_unit(hash: Fnv, unit: Option<Unit>) -> Fnv {
    match unit {
        Some(unit) => hash.text(unit.as_str()),
        None => hash.byte(NO_UNIT),
    }
}

/// Mixes a color space by its text; a space a project names is mixed as named, its name
/// left out (the text of a name is not readable at compile time).
const fn mix_color_space(hash: Fnv, space: Option<ColorSpace>) -> Fnv {
    match space {
        Some(space) => match space.known_text() {
            Some(text) => hash.text(text),
            None => hash.byte(NAMED_COLOR_SPACE),
        },
        None => hash.byte(NO_COLOR_SPACE),
    }
}

/// Mixes the names and kinds of fields.
const fn mix_fields(mut hash: Fnv, fields: &[FieldDesc]) -> Fnv {
    let mut at = 0;
    while at < fields.len() {
        let field = &fields[at];
        hash = hash.byte(FIELD_MARK).text(field.name);
        let mut alias = 0;
        while alias < field.aliases.len() {
            hash = hash.byte(ALIAS_MARK).text(field.aliases[alias]);
            alias += 1;
        }
        hash = mix_value_kind(hash, field.value_kind);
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
    let mut hash = Fnv(FNV_OFFSET_BASIS).byte(type_kind_tag(kind));
    hash = mix_value_kind(hash, value_kind);
    hash = mix_fields(hash, fields);
    let mut at = 0;
    while at < variants.len() {
        let variant = &variants[at];
        hash = hash.byte(VARIANT_MARK).text(variant.name);
        let mut alias = 0;
        while alias < variant.aliases.len() {
            hash = hash.byte(ALIAS_MARK).text(variant.aliases[alias]);
            alias += 1;
        }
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

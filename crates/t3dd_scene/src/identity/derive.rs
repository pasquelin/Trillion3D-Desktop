//! The derived identities (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.8, §3.9): the identity of an object of a
//! composition seen through a chain of instances, the same on every machine without any
//! exchange, never written in a source file.

use t3dd_base::StableId;
use t3dd_collections::ContentHasher;

/// What the hash of a derivation starts with: a format constant, so that no other content
/// hashed by the engine gives the same bytes, and a derived identity never changes from one
/// version of the engine to the next.
const DERIVATION_DOMAIN: &[u8] = b"t3dd.scene.derived_id.v1";

/// The bytes of a stable identity in a derivation: its 128 bits, high byte first.
const IDENTITY_BYTES: usize = size_of::<u128>();

/// The identity of the object `origin` of a composition, seen through `instances`, the chain
/// of instance identities from the outermost to the innermost: the first 128 bits of the
/// content hash of the chain then the origin, the derived bit set. Every identity has a fixed
/// length, so two chains of different lengths never give the same bytes.
pub fn derived_id(instances: &[StableId], origin: StableId) -> StableId {
    let mut hasher = ContentHasher::new();
    hasher.update(DERIVATION_DOMAIN);
    for instance in instances {
        hasher.update(&instance.to_bits().to_be_bytes());
    }
    hasher.update(&origin.to_bits().to_be_bytes());
    let first = hasher
        .finish()
        .0
        .first_chunk::<IDENTITY_BYTES>()
        .copied()
        .unwrap_or_default();
    StableId::derived_from_bits(u128::from_be_bytes(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_derived_identity_is_marked_and_depends_on_the_whole_chain() {
        let instance = StableId::from_parts(1, 2);
        let nested = StableId::from_parts(3, 4);
        let origin = StableId::from_parts(5, 6);
        let direct = derived_id(&[instance], origin);
        assert!(direct.is_derived());
        assert_eq!(direct, derived_id(&[instance], origin), "pure");
        assert_ne!(direct, derived_id(&[instance, nested], origin));
        assert_ne!(direct, derived_id(&[nested], origin));
        assert_ne!(
            derived_id(&[instance, nested], origin),
            derived_id(&[nested, instance], origin),
            "the order of the chain counts"
        );
    }
}

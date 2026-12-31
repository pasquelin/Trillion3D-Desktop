//! The check of the load fingerprint of a module (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-core-le-temps-du-film-et-de-la-video-l.md` §3.16): a module
//! rebuilt with another compiler, other options or another catalogue entry is refused with a
//! readable reason before it is loaded in its place. The fingerprint itself is a shape of the
//! foundation (`t3dd_base::LoadFingerprint`), which the generation of the list computes too.

use t3dd_base::{EngineError, LoadFingerprint, ModuleName};

use crate::codes;

/// Checks that the fingerprint `found` of `module` is the one the host expects.
///
/// # Errors
///
/// `module.fingerprint_mismatch`, which names the module and the first part that differs.
pub fn check_load_fingerprint(
    module: ModuleName,
    expected: &LoadFingerprint,
    found: &LoadFingerprint,
) -> Result<(), EngineError> {
    match expected.first_difference(found) {
        None => Ok(()),
        Some(field) => Err(EngineError::new(
            codes::FINGERPRINT_MISMATCH,
            t3dd_base::message!(
                "the module {module} was built with another {field} than this program expects",
                module = module.0,
                field = field;
                hint = "build the module {module} again with the program that loads it"
            ),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::FINGERPRINT_PART_BYTES;

    fn fingerprint(seed: u8) -> LoadFingerprint {
        LoadFingerprint {
            toolchain: [seed; FINGERPRINT_PART_BYTES],
            build_options: [seed.wrapping_add(1); FINGERPRINT_PART_BYTES],
            api_catalog: [seed.wrapping_add(2); FINGERPRINT_PART_BYTES],
        }
    }

    /// A change of one field of a fingerprint, and the name of that field.
    type Change = (&'static str, fn(&mut LoadFingerprint));

    #[test]
    fn load_fingerprint_mismatch_refused_readably() {
        let expected = fingerprint(1);
        let module = ModuleName("sky");
        assert_eq!(check_load_fingerprint(module, &expected, &expected), Ok(()));
        let changes: [Change; 3] = [
            ("toolchain", |found| found.toolchain[0] ^= 1),
            ("build_options", |found| found.build_options[7] ^= 1),
            ("api_catalog", |found| found.api_catalog[15] ^= 1),
        ];
        for (field, change) in changes {
            let mut found = expected;
            change(&mut found);
            let Err(refused) = check_load_fingerprint(module, &expected, &found) else {
                panic!("a fingerprint whose {field} differs was accepted");
            };
            assert_eq!(refused.code, codes::FINGERPRINT_MISMATCH);
            let text = refused.to_string();
            assert!(text.contains(field), "{text} does not name {field}");
            assert!(text.contains("sky"), "{text} does not name the module");
        }
    }
}

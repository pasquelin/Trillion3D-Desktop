//! The load fingerprint of a module (`docs/design/core.md` §3.16 point 5): what the
//! generated list of the modules computes for each, so that a module rebuilt with another
//! compiler, other options or another catalogue entry is refused with a readable reason
//! before it is loaded in its place.

use t3dd_base::{EngineError, ModuleName};

use crate::codes;

/// Fixed (format): the bytes of each part of a load fingerprint, as the generated list writes
/// them.
pub const FINGERPRINT_PART_BYTES: usize = 16;

/// The load fingerprint of a module: three parts, compared one by one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct LoadFingerprint {
    /// From the whole version text of the compiler.
    pub toolchain: [u8; FINGERPRINT_PART_BYTES],
    /// From the target and the features the module's crate is built with.
    pub build_options: [u8; FINGERPRINT_PART_BYTES],
    /// From the entry of the module in the catalogue of the modules.
    pub api_catalog: [u8; FINGERPRINT_PART_BYTES],
}

impl LoadFingerprint {
    /// The name of the first part that differs between `self` and `other`, in the order of
    /// the fields; `None` when they are equal.
    pub fn first_difference(&self, other: &Self) -> Option<&'static str> {
        [
            ("toolchain", self.toolchain == other.toolchain),
            ("build_options", self.build_options == other.build_options),
            ("api_catalog", self.api_catalog == other.api_catalog),
        ]
        .into_iter()
        .find(|(_, same)| !same)
        .map(|(name, _)| name)
    }
}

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

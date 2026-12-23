//! The seal of the artifacts of shaders (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14, amendment 62 line 13 (b),
//! amendment 72 line 1): the form of the signed table of a package and the public key of the
//! build, written once for the one writer of the repository (the tooling of the test shaders) and
//! for its two readers (the reference backend of `t3dd_gpu` and the boundary of Metal), which
//! each read the key of the build, verify the signature and turn a refusal into their own error.
//!
//! **The form of the signed table**: a word of 32 bits little-endian, the version
//! `SEAL_TABLE_VERSION`; the count of the artifacts; then, per artifact in the order of the
//! package, its BLAKE3 hash (32 bytes), the count of the capabilities it needs and each of them,
//! its length before its bytes of UTF-8. Every count and length is a little-endian word of 32
//! bits. A capability is named as the table of the paths names it, and only one of
//! [`crate::SEALED_NEEDS`] is read.
//!
//! **The key of the build** (`gpu.shader.trust_key`) is read by
//! [`build_trust_key!`](crate::build_trust_key!), which each reader calls, from the variable
//! [`trust_key_variable!`](crate::trust_key_variable!) names, when that reader is built
//! (`option_env!`, DEC-094), never at run time and never when this crate is built: a crate that
//! reads a variable at compile time is built again each time it changes, and the tooling, which
//! takes these words, is built with and without it. Its text is 64 lowercase hexadecimal digits,
//! that of a content hash ([`trust_key_of`], [`trust_key_text`]); absent, empty or of another text,
//! there is no key and every package is refused.
//!
//! Reading and writing allocate nothing: the reader gives each artifact to its caller, which keeps
//! it where it wants; the writer gives each run of bytes to its caller, which puts it where it
//! wants. The writer lives under the option `write`, which only the tooling and the tests of the
//! readers turn on: a shipped game holds the reader alone (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`
//! amendment 2).

use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};

use crate::path::{PathId, PathSet};

/// Fixed (format): the version of the signed table, its first word.
const SEAL_TABLE_VERSION: u32 = 1;

/// Fixed (format): the bytes of an Ed25519 signature of a table (RFC 8032).
pub const SIGNATURE_BYTES: usize = 64;

/// Fixed (format): the bytes of a count or of a length of the signed table: a word of 32 bits.
const WORD_BYTES: usize = size_of::<u32>();

/// Fixed (format): the bytes of the public key of the build, an Ed25519 key, written as a content
/// hash is: the same 32 bytes in 64 lowercase digits.
pub const TRUST_KEY_BYTES: usize = CONTENT_HASH_BYTES;

/// The name of the variable of the build setting `gpu.shader.trust_key`, written once for
/// [`build_trust_key!`](crate::build_trust_key!), whose `option_env!` takes a literal, and for
/// [`TRUST_KEY_VARIABLE`].
#[macro_export]
macro_rules! trust_key_variable {
    () => {
        "T3DD_GPU_SHADER_TRUST_KEY"
    };
}

/// The public key of the build (`gpu.shader.trust_key`), an `Option<[u8; TRUST_KEY_BYTES]>`: read
/// from the variable [`trust_key_variable!`](crate::trust_key_variable!) names when the crate that
/// calls it is built, never at run time and never when this crate is built (`option_env!` is
/// expanded in the caller); none when the variable was absent, empty or not a key, so that every
/// package is refused.
#[macro_export]
macro_rules! build_trust_key {
    () => {
        ::core::option_env!($crate::trust_key_variable!()).and_then($crate::trust_key_of)
    };
}

/// Fixed (format): the variable of the build setting `gpu.shader.trust_key`, which the tooling
/// of the test shaders exports: the public key the readers trust, in lowercase hexadecimal.
pub const TRUST_KEY_VARIABLE: &str = crate::trust_key_variable!();

/// The public key written in `text`, 64 lowercase hexadecimal digits; none for any other text
/// (upper case among them: one text per key).
pub fn trust_key_of(text: &str) -> Option<[u8; TRUST_KEY_BYTES]> {
    ContentHash::parse(text).ok().map(|key| key.0)
}

/// The text of the public key `key`, which [`trust_key_of`] reads: 64 lowercase hexadecimal
/// digits, the text of a content hash, written without allocating (its `Display`).
pub const fn trust_key_text(key: [u8; TRUST_KEY_BYTES]) -> ContentHash {
    ContentHash(key)
}

/// What the signed table says of one artifact.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SealEntry {
    /// The BLAKE3 hash of its bytes.
    pub hash: ContentHash,
    /// The paths it needs.
    pub needs: PathSet,
}

/// A signed table whose head is read: its version is this form's, its count is known. Its
/// artifacts are read by [`SealTable::read`].
#[derive(Debug)]
pub struct SealTable<'t> {
    /// The bytes not yet read.
    rest: &'t [u8],
    /// The count of the artifacts the table says it holds.
    count: u32,
}

impl<'t> SealTable<'t> {
    /// The head of `table`: `None` for another version or a table cut short of its head.
    pub fn open(table: &'t [u8]) -> Option<Self> {
        let mut head = Self {
            rest: table,
            count: 0,
        };
        if head.word()? != SEAL_TABLE_VERSION {
            return None;
        }
        head.count = head.word()?;
        Some(head)
    }

    /// The artifacts the caller may keep room for: the count the table says, capped by what its
    /// bytes can hold, so that a forged count asks no more room than the table is long.
    pub fn room(&self) -> usize {
        let fits = self.rest.len() / (CONTENT_HASH_BYTES + WORD_BYTES);
        usize::try_from(self.count).map_or(fits, |count| count.min(fits))
    }

    /// Reads every artifact, in the order of the table, giving each to `keep`. `None`, a refusal
    /// of the whole table, for a table cut short or longer than it says, or a name that is not one
    /// an artifact may need ([`PathId::sealed_need`]); what `keep` was given is then to be thrown
    /// away, never read in part.
    pub fn read(mut self, keep: &mut dyn FnMut(SealEntry)) -> Option<()> {
        for _ in 0..self.count {
            let hash = ContentHash(self.array::<CONTENT_HASH_BYTES>()?);
            let mut needs = PathSet::EMPTY;
            for _ in 0..self.word()? {
                let length = usize::try_from(self.word()?).ok()?;
                needs = needs.with(PathId::sealed_need(self.take(length)?)?);
            }
            keep(SealEntry { hash, needs });
        }
        self.rest.is_empty().then_some(())
    }

    /// The next `bytes` bytes: none past the end of the table.
    fn take(&mut self, bytes: usize) -> Option<&'t [u8]> {
        let (taken, rest) = self.rest.split_at_checked(bytes)?;
        self.rest = rest;
        Some(taken)
    }

    /// The next `N` bytes, as an array: none past the end of the table.
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (taken, rest) = self.rest.split_first_chunk::<N>()?;
        self.rest = rest;
        Some(*taken)
    }

    /// The next word of 32 bits, little-endian.
    fn word(&mut self) -> Option<u32> {
        self.array::<WORD_BYTES>().map(u32::from_le_bytes)
    }
}

/// One artifact of a table to write: its hash and the names of the capabilities it needs. Under
/// the option `write` only.
#[cfg(any(test, feature = "write"))]
#[derive(Clone, Copy, Debug)]
pub struct SealWritten<'a> {
    /// The BLAKE3 hash of its bytes.
    pub hash: ContentHash,
    /// The names of the capabilities it needs, as the table of the paths names them.
    pub needs: &'a [&'a str],
}

/// Writes the signed table of `entries`, in their order, giving each run of its bytes to `out`:
/// the one writing of its form. `Err` with the count or the length that does not fit a word of
/// 32 bits, nothing more given after it. The writer does not judge the names: the readers do.
/// Under the option `write`, which only the tooling and the tests of the readers turn on: a
/// shipped game holds no writer (`013-shaders-et-pipelines`).
#[cfg(any(test, feature = "write"))]
pub fn write_seal_table(
    entries: &[SealWritten<'_>],
    out: &mut dyn FnMut(&[u8]),
) -> Result<(), usize> {
    let word = |count: usize| {
        u32::try_from(count)
            .map(u32::to_le_bytes)
            .map_err(|_| count)
    };
    out(&SEAL_TABLE_VERSION.to_le_bytes());
    out(&word(entries.len())?);
    for entry in entries {
        out(&entry.hash.0);
        out(&word(entry.needs.len())?);
        for need in entry.needs {
            out(&word(need.len())?);
            out(need.as_bytes());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table of two artifacts the form fixes byte for byte (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §12,
    /// `signed_table_form_is_unchanged`): the version 1, the count 2, then the hash of 32 bytes
    /// `0x11`, one need `mesh_shader`, then the hash of 32 bytes `0x22`, no need.
    fn fixed_table() -> Vec<u8> {
        [
            &[1, 0, 0, 0][..],
            &[2, 0, 0, 0],
            &[0x11; 32],
            &[1, 0, 0, 0],
            &[11, 0, 0, 0],
            b"mesh_shader",
            &[0x22; 32],
            &[0, 0, 0, 0],
        ]
        .concat()
    }

    /// The table of `entries`, written.
    fn written(entries: &[SealWritten<'_>]) -> Option<Vec<u8>> {
        let mut table = Vec::new();
        write_seal_table(entries, &mut |bytes| table.extend_from_slice(bytes)).ok()?;
        Some(table)
    }

    /// The artifacts of `table`, read; `None` when it is refused.
    fn read(table: &[u8]) -> Option<Vec<SealEntry>> {
        let head = SealTable::open(table)?;
        let mut entries = Vec::with_capacity(head.room());
        head.read(&mut |entry| entries.push(entry))?;
        Some(entries)
    }

    /// `signed_table_form_is_unchanged` (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §12 and amendment 2; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// amendment 72 line 1): the writer writes the very bytes the form fixes, those the writers of
    /// the tooling and of the two readers wrote before it was written once, and the reader reads
    /// them back. Fault: a word written big-endian.
    #[test]
    fn signed_table_form_is_unchanged() {
        let entries = [
            SealWritten {
                hash: ContentHash([0x11; 32]),
                needs: &["mesh_shader"],
            },
            SealWritten {
                hash: ContentHash([0x22; 32]),
                needs: &[],
            },
        ];
        assert_eq!(written(&entries), Some(fixed_table()));
        assert_eq!(
            read(&fixed_table()),
            Some(vec![
                SealEntry {
                    hash: ContentHash([0x11; 32]),
                    needs: PathSet::EMPTY.with(PathId::MESH_SHADER),
                },
                SealEntry {
                    hash: ContentHash([0x22; 32]),
                    needs: PathSet::EMPTY,
                },
            ])
        );
    }

    /// `a_table_of_another_form_is_refused`: another version, a table cut short anywhere, bytes
    /// past its end, a name no artifact may need, a name of bytes that are not a name: each
    /// refused whole.
    #[test]
    fn a_table_of_another_form_is_refused() {
        let table = fixed_table();
        for end in 0..table.len() {
            assert_eq!(read(&table[..end]), None, "cut at {end}");
        }
        let mut longer = table.clone();
        longer.push(0);
        assert_eq!(read(&longer), None);
        let mut versioned = table.clone();
        versioned[0] = 2;
        assert_eq!(read(&versioned), None);
        for name in ["a_name_nobody_wrote", "off"] {
            let unknown = written(&[SealWritten {
                hash: ContentHash([3; 32]),
                needs: &[name],
            }]);
            assert_eq!(unknown.as_deref().and_then(read), None, "{name}");
        }
        let mut not_a_name = written(&[SealWritten {
            hash: ContentHash([3; 32]),
            needs: &["ray_query"],
        }])
        .unwrap_or_default();
        let last = not_a_name.len() - 1;
        not_a_name[last] = 0xff;
        assert_eq!(read(&not_a_name), None);
    }

    /// `a_forged_count_asks_no_room`: a count far past the bytes of the table asks room for no
    /// more artifacts than they can hold.
    #[test]
    fn a_forged_count_asks_no_room() {
        let mut table = fixed_table();
        table[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(SealTable::open(&table).map(|head| head.room()), Some(2));
        assert_eq!(read(&table), None);
    }

    /// `one_text_per_key`: the key is 64 lowercase hexadecimal digits, the text of a content hash;
    /// upper case, another length or another text is no key.
    #[test]
    fn one_text_per_key() {
        assert_eq!(trust_key_of(""), None);
        assert_eq!(trust_key_of("not a key"), None);
        assert_eq!(trust_key_of(&"AB".repeat(TRUST_KEY_BYTES)), None);
        assert_eq!(trust_key_of(&"ab".repeat(TRUST_KEY_BYTES - 1)), None);
        assert_eq!(
            trust_key_of(&"ab".repeat(TRUST_KEY_BYTES)),
            Some([0xab; TRUST_KEY_BYTES])
        );
        let key: [u8; TRUST_KEY_BYTES] =
            core::array::from_fn(|at| u8::try_from(at * 7).unwrap_or(0));
        let text = trust_key_text(key).to_string();
        assert_eq!(trust_key_of(&text), Some(key));
    }
}

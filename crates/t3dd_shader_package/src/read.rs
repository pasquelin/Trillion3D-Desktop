//! The checked reading of a package (§3.10): its bytes read whole into a buffer aligned for the
//! archived form, checked once (the byte check of `rkyv`, then the ranks of the format), then read
//! in place, without deserializing anything.

use core::fmt;
use core::ops::Range;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use rkyv::rancor;
use rkyv::util::AlignedVec;
use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_collections::{
    CONTENT_HASH_BYTES, ContentHash, ContentPart, content_is_parted, content_part_bytes,
    content_parts,
};

use crate::codes;
use crate::format::{
    AXIS_VALUE_BITS, ArchivedArchiveKind, ArchivedArtifact, ArchivedAxis, ArchivedIndexField,
    ArchivedInterface, ArchivedPackage, ArchivedPackageApi, ArchivedRecipe, INDEX_FIELD_STAGES,
    PackageApi, SIGNATURE_BYTES, STAGES_PER_PIPELINE,
};

/// Fixed (format): the version of the format of a package, written in its fixed header. A change
/// of the archived types makes it rise; a package of another version is refused
/// (`shader.package_version`), whatever its archived form. Version 1 starts with the fixed header:
/// no package of the form before it was ever delivered.
pub const PACKAGE_FORMAT_VERSION: u32 = 1;

/// Fixed (format): the extension of the file of a package, which the reading of a folder takes.
pub const PACKAGE_EXTENSION: &str = "t3dshaders";

/// Fixed (format): the alignment of the buffer a package is read into, the one `rkyv` gives its
/// own buffers (`AlignedVec::ALIGNMENT`), enough for every archived type of the format.
const PACKAGE_ALIGNMENT: usize = AlignedVec::<16>::ALIGNMENT;

/// Fixed (format): the mark a file of a package starts with.
const PACKAGE_MARK: [u8; 12] = *b"T3DD.SHADERS";

/// Fixed (format): the bytes of the version in the fixed header, a word of 32 bits.
const VERSION_BYTES: usize = PACKAGE_FORMAT_VERSION.to_le_bytes().len();

/// Fixed (format): where the version ends in the fixed header (a word of 32 bits, little endian,
/// after the mark).
const VERSION_END: usize = PACKAGE_MARK.len() + VERSION_BYTES;

/// Fixed (format): the bytes of the fixed header: the mark, the version, then the BLAKE3 hash of
/// the archived form that follows it.
pub(crate) const HEADER_BYTES: usize = VERSION_END + CONTENT_HASH_BYTES;

// The archived form starts right after the fixed header: still aligned for its reading in place.
const _: () = assert!(HEADER_BYTES.is_multiple_of(PACKAGE_ALIGNMENT));

/// The fixed header of `archived`, the archived form of a package.
#[cfg(any(test, feature = "write"))]
pub(crate) fn fixed_header(archived: &[u8]) -> [u8; HEADER_BYTES] {
    let mut header = [0; HEADER_BYTES];
    header[..PACKAGE_MARK.len()].copy_from_slice(&PACKAGE_MARK);
    header[PACKAGE_MARK.len()..VERSION_END].copy_from_slice(&PACKAGE_FORMAT_VERSION.to_le_bytes());
    header[VERSION_END..].copy_from_slice(&ContentHash::of(archived).0);
    header
}

/// One part of the archived form of a package (`PackageBytes::hash_parts`): what its own bytes
/// hash (`PackageBytes::hash_part`), and nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HashPart {
    range: Range<usize>,
    rank: usize,
    part_bytes: usize,
    source: u64,
}

/// The value of one part, made only by `PackageBytes::hash_part`: what `PackageBytes::join_hash`
/// joins, so that no value come from elsewhere makes bytes accepted unchecked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HashedPart {
    value: ContentPart,
    rank: usize,
    part_bytes: usize,
    source: u64,
}

impl HashedPart {
    /// The rank of its part in the parts of its bytes.
    pub fn rank(&self) -> usize {
        self.rank
    }
}

/// The bytes of a package, read whole, in a buffer aligned for the archived form. Owned: the module
/// keeps them as long as the package lives, or gives them back after the gate (§3.10).
pub struct PackageBytes {
    bytes: AlignedVec<PACKAGE_ALIGNMENT>,
    /// The hash of its archived form, joined from its parts hashed apart (`join_hash`): its
    /// reading does not hash it again.
    joined: Option<ContentHash>,
    /// A number drawn at its making, its own in the process: what its parts and their values
    /// carry, so that no value of other bytes joins with them (an address may be used again by
    /// bytes made after these are dropped; this number is not).
    token: u64,
}

/// The next number of a `PackageBytes`, drawn once each: one atomic addition.
fn next_token() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Opens `path` for its reading, the file only: under Unix without waiting (a named pipe opened
/// waits for a writer forever otherwise) and, unless `follow`, refusing a link.
#[cfg(unix)]
fn open_file(path: &Path, follow: bool) -> Result<File, PackageError> {
    use std::os::unix::fs::OpenOptionsExt;
    let flags = if follow {
        libc::O_NONBLOCK
    } else {
        libc::O_NONBLOCK | libc::O_NOFOLLOW
    };
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)
        .map_err(PackageError::from)
}

/// Fixed (format): the flag of Windows that opens a link itself, not what it names
/// (`FILE_FLAG_OPEN_REPARSE_POINT`).
#[cfg(windows)]
const OPEN_THE_LINK: u32 = 0x0020_0000;

/// Opens `path` for its reading, the file only: under Windows, what it names is asked first on a
/// handle opened without any access (a pipe or a device is not read), then it is opened to be read;
/// unless `follow`, a link is opened itself, and refused as no file.
#[cfg(windows)]
fn open_file(path: &Path, follow: bool) -> Result<File, PackageError> {
    use std::os::windows::fs::OpenOptionsExt;
    let flags = if follow { 0 } else { OPEN_THE_LINK };
    let probe = std::fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(flags)
        .open(path)?;
    if !probe.metadata()?.is_file() {
        return Err(PackageError::NotAFile);
    }
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)
        .map_err(PackageError::from)
}

/// Opens `path` for its reading, elsewhere: its handle is checked after.
#[cfg(not(any(unix, windows)))]
fn open_file(path: &Path, _follow: bool) -> Result<File, PackageError> {
    File::open(path).map_err(PackageError::from)
}

impl PackageBytes {
    /// Reads the file at `path` whole, in one buffer of its length, a file of at most `max_bytes`
    /// (`shader.package.max_bytes`): its length read first, then that length read at most, so that
    /// a file that grows meanwhile asks no more. Blocking: a work of the background calls it,
    /// never a step of an image.
    ///
    /// # Errors
    ///
    /// `shader.package_unreadable` when the path is not a file, when the file is longer than
    /// `max_bytes`, or when it cannot be opened or read whole.
    pub fn read_file(path: &Path, max_bytes: u64) -> Result<Self, PackageError> {
        Self::read(path, max_bytes, true)
    }

    /// `read_file` for a file listed in a folder: a link is refused (`NotAFile`), never followed,
    /// so that the listing reads the files of its folder only.
    ///
    /// # Errors
    ///
    /// As `read_file`.
    pub fn read_listed_file(path: &Path, max_bytes: u64) -> Result<Self, PackageError> {
        Self::read(path, max_bytes, false)
    }

    /// `read_file`, following a link or not.
    fn read(path: &Path, max_bytes: u64, follow: bool) -> Result<Self, PackageError> {
        // What the path names, before it is opened: opening a folder is refused by some systems
        // (an access denied), and opening a named pipe may wait for a writer.
        let named = if follow {
            std::fs::metadata(path)
        } else {
            std::fs::symlink_metadata(path)
        };
        if !named?.is_file() {
            return Err(PackageError::NotAFile);
        }
        let file = open_file(path, follow)?;
        // The decision is taken on the handle opened: the path may name another thing since.
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(PackageError::NotAFile);
        }
        let length = metadata.len();
        if length > max_bytes {
            return Err(PackageError::TooLarge {
                bytes: length,
                max_bytes,
            });
        }
        let capacity = usize::try_from(length).map_err(|_| PackageError::TooLarge {
            bytes: length,
            max_bytes,
        })?;
        let mut bytes = AlignedVec::<PACKAGE_ALIGNMENT>::with_capacity(capacity);
        let read = bytes.extend_from_reader(&mut file.take(length))?;
        if read != capacity {
            return Err(PackageError::Unreadable {
                kind: io::ErrorKind::UnexpectedEof,
            });
        }
        Ok(Self {
            bytes,
            joined: None,
            token: next_token(),
        })
    }

    /// Its archived form: what follows its fixed header (nothing when it is shorter).
    fn archived_form(&self) -> &[u8] {
        self.bytes
            .as_slice()
            .get(HEADER_BYTES..)
            .unwrap_or_default()
    }

    /// What names these bytes to their parts: their number, drawn once and never again. A part
    /// and its value carry it, so that no value of other bytes joins with them.
    fn source(&self) -> u64 {
        self.token
    }

    /// The parts its archived form is hashed in, each on a worker of its own, when it is longer
    /// than `part_bytes` (`shader.package.parallel_hash_bytes`): `most_parts` at most, larger
    /// than `part_bytes` for a long package; one, the whole, when it is not, and then its reading
    /// hashes it in one pass. Each part names these bytes: only they hash it.
    pub fn hash_parts(&self, part_bytes: usize, most_parts: usize) -> Vec<HashPart> {
        let source = self.source();
        let len = self.archived_form().len();
        let part_bytes = content_part_bytes(len, part_bytes, most_parts);
        content_parts(len, part_bytes)
            .into_iter()
            .enumerate()
            .map(|(rank, range)| HashPart {
                range,
                rank,
                part_bytes,
                source,
            })
            .collect()
    }

    /// Whether it is hashed in two parts at least under `part_bytes` (`hash_parts`), without
    /// cutting it.
    pub fn is_hashed_in_parts(&self, part_bytes: usize) -> bool {
        content_is_parted(self.archived_form().len(), part_bytes)
    }

    /// The value of `part`, one of its own `hash_parts`: off the image, on any thread. `None` for
    /// a part of other bytes, an empty one, or one off a chunk of BLAKE3.
    pub fn hash_part(&self, part: &HashPart) -> Option<HashedPart> {
        if part.source != self.source() {
            return None;
        }
        let bytes = self.archived_form().get(part.range.clone())?;
        Some(HashedPart {
            value: ContentHash::part(bytes, part.range.start)?,
            rank: part.rank,
            part_bytes: part.part_bytes,
            source: part.source,
        })
    }

    /// Joins the values of its parts, each made by its own `hash_part`, every rank once in its
    /// order, and keeps the hash: its reading (`read_package`) compares it with its fixed header
    /// without hashing again. Whether they joined: values of other bytes, of another cut, missing
    /// or out of order join nothing, and the bytes are hashed in one pass at their reading.
    pub fn join_hash(&mut self, values: &[HashedPart]) -> bool {
        let source = self.source();
        let part_bytes = values.first().map_or(0, |value| value.part_bytes);
        let own = values.iter().enumerate().all(|(rank, value)| {
            value.source == source && value.rank == rank && value.part_bytes == part_bytes
        });
        let parts: Vec<ContentPart> = values.iter().map(|value| value.value).collect();
        self.joined = own
            .then(|| ContentHash::join(self.archived_form().len(), part_bytes, &parts))
            .flatten();
        self.joined.is_some()
    }

    /// The bytes of `slice`, copied into an aligned buffer.
    #[cfg(test)]
    pub(crate) fn copy_of(slice: &[u8]) -> Self {
        let mut bytes = AlignedVec::<PACKAGE_ALIGNMENT>::with_capacity(slice.len());
        bytes.extend_from_slice(slice);
        Self {
            bytes,
            joined: None,
            token: next_token(),
        }
    }

    /// Its bytes.
    pub fn as_slice(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    /// The bytes of a file of a package whose archived form is `archived`: its fixed header, then
    /// `archived`, in one buffer of their length.
    #[cfg(any(test, feature = "write"))]
    pub(crate) fn of_archived(archived: &[u8]) -> Self {
        let mut bytes =
            AlignedVec::<PACKAGE_ALIGNMENT>::with_capacity(HEADER_BYTES + archived.len());
        bytes.extend_from_slice(&fixed_header(archived));
        bytes.extend_from_slice(archived);
        Self {
            bytes,
            joined: None,
            token: next_token(),
        }
    }
}

impl fmt::Debug for PackageBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PackageBytes")
            .field("len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// A package checked once and read in place: every rank it holds points inside its list, so a
/// reader indexes it without checking again.
#[derive(Clone, Copy)]
pub struct PackageView<'p> {
    archived: &'p ArchivedPackage,
    /// The BLAKE3 hash of its archived form, as its fixed header holds it.
    hash: ContentHash,
}

impl<'p> PackageView<'p> {
    /// The API of its artifacts.
    pub fn api(&self) -> PackageApi {
        self.archived.header.api.to_native()
    }

    /// The identity of the compiler that made its artifacts.
    pub fn compiler(&self) -> &'p str {
        self.archived.header.compiler.as_str()
    }

    /// The bytes of its signed table, as the tool wrote them.
    pub fn signed_table(&self) -> &'p [u8] {
        self.archived.seal.table.as_slice()
    }

    /// The signature of its signed table.
    pub fn signature(&self) -> &'p [u8; SIGNATURE_BYTES] {
        &self.archived.seal.signature
    }

    /// Its artifacts, in the order of the signed table.
    pub fn artifacts(&self) -> &'p [ArchivedArtifact] {
        self.archived.artifacts.as_slice()
    }

    /// Its interfaces.
    pub fn interfaces(&self) -> &'p [ArchivedInterface] {
        self.archived.interfaces.as_slice()
    }

    /// Its recipes.
    pub fn recipes(&self) -> &'p [ArchivedRecipe] {
        self.archived.recipes.as_slice()
    }

    /// Its whole archived form: inventory and archives.
    pub fn archived(&self) -> &'p ArchivedPackage {
        self.archived
    }

    /// The BLAKE3 hash of its archived form: two packages of the same hash are the same package,
    /// byte for byte.
    pub fn content_hash(&self) -> ContentHash {
        self.hash
    }

    /// The bytes the artifacts of the package hold, all together: what `shader.package.list`
    /// says it keeps.
    pub fn artifact_bytes(&self) -> u64 {
        self.artifacts()
            .iter()
            .map(|artifact| u64::try_from(artifact.bytes.len()).unwrap_or(u64::MAX))
            .sum()
    }
}

impl fmt::Debug for PackageView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PackageView")
            .field("api", &self.api())
            .field("artifacts", &self.artifacts().len())
            .field("recipes", &self.recipes().len())
            .finish_non_exhaustive()
    }
}

/// Checks the bytes of a package once and gives the view that reads them in place: the fixed
/// header (the mark, then the version of the format, read before anything of the archived form),
/// the BLAKE3 hash of the archived form, the byte check of `rkyv` (every pointer, length and
/// enumeration of the archived form), then every rank and every value of the format.
///
/// # Errors
///
/// `shader.package_version` for another version of the format; `shader.package_malformed` for
/// bytes that are not a package, an archived form changed since its writing, or a rank or a value
/// outside its list, naming the part and the rank of the faulty item.
pub fn read_package(bytes: &PackageBytes) -> Result<PackageView<'_>, PackageError> {
    let Some((head, archived)) = bytes.as_slice().split_first_chunk::<HEADER_BYTES>() else {
        return Err(malformed("fixed header", 0, None));
    };
    if head[..PACKAGE_MARK.len()] != PACKAGE_MARK {
        return Err(malformed("fixed header", 0, None));
    }
    let version = <[u8; VERSION_BYTES]>::try_from(&head[PACKAGE_MARK.len()..VERSION_END])
        .map_or(0, u32::from_le_bytes);
    if version != PACKAGE_FORMAT_VERSION {
        return Err(PackageError::Version {
            found: version,
            expected: PACKAGE_FORMAT_VERSION,
        });
    }
    #[cfg(test)]
    tests::count_check();
    // Joined from its parts hashed apart, or hashed here in one pass.
    let hash = bytes.joined.unwrap_or_else(|| ContentHash::of(archived));
    if head[VERSION_END..] != hash.0 {
        return Err(malformed("content hash", 0, None));
    }
    let archived = rkyv::access::<ArchivedPackage, rancor::Error>(archived)
        .map_err(|_| malformed("archived form", 0, None))?;
    check_ranks(archived)?;
    Ok(PackageView { archived, hash })
}

/// A rank that must lie inside a list of `len`.
fn inside(rank: u32, len: usize) -> bool {
    usize::try_from(rank).is_ok_and(|rank| rank < len)
}

/// A refusal of the part `part`, its faulty item at `rank` of its list, held by `owner`.
fn malformed(
    part: &'static str,
    rank: usize,
    owner: Option<(&'static str, usize)>,
) -> PackageError {
    PackageError::Malformed {
        part,
        rank: t3dd_base::saturated_u32(rank),
        owner: owner.map(|(part, rank)| (part, t3dd_base::saturated_u32(rank))),
    }
}

/// The bits of the values of `axis`, from the lowest; `None` for an axis of no bit or no value,
/// past the word of the values, or whose bits cannot hold its values.
fn axis_low_mask(axis: &ArchivedAxis) -> Option<u64> {
    let first = u32::from(axis.first_bit);
    let bits = u32::from(axis.bits);
    let values = axis.values.to_native();
    let fits = bits > 0 && first + bits <= AXIS_VALUE_BITS && values > 0;
    let holds = bits >= u32::BITS || values <= 1_u32 << bits;
    (fits && holds).then(|| u64::MAX >> (AXIS_VALUE_BITS - bits))
}

/// Whether `field` names a structure of its interface (or the pushed block) and stages that exist,
/// read by a stage exactly when it is said read.
fn field_holds(field: &ArchivedIndexField, structures: usize) -> bool {
    let structure = field.structure.to_native();
    let names = if field.in_push_block {
        structure == 0
    } else {
        usize::from(structure) < structures
    };
    names && field.stages & !INDEX_FIELD_STAGES == 0 && field.read == (field.stages != 0)
}

/// Every rank of the format inside its list, every field of an interface on a structure and on
/// stages that exist, every recipe whole (`check_recipe`), every entry of the inventory a variant
/// of its recipe, every archive of the sort of its API.
fn check_ranks(package: &ArchivedPackage) -> Result<(), PackageError> {
    let artifacts = package.artifacts.len();
    let interfaces = package.interfaces.len();
    for (rank, artifact) in package.artifacts.iter().enumerate() {
        if !inside(artifact.interface.to_native(), interfaces) {
            return Err(malformed("artifact interface", rank, None));
        }
    }
    for (owner, interface) in package.interfaces.iter().enumerate() {
        let structures = interface.structures.len();
        if let Some(rank) = interface
            .fields
            .iter()
            .position(|field| !field_holds(field, structures))
        {
            return Err(malformed("index field", rank, Some(("interface", owner))));
        }
    }
    for (owner, recipe) in package.recipes.iter().enumerate() {
        check_recipe(recipe, artifacts, owner)?;
    }
    // A recipe is known by its name: one name twice in a package is refused, the later rank said.
    let mut by_name: Vec<usize> = (0..package.recipes.len()).collect();
    by_name.sort_unstable_by_key(|rank| (package.recipes[*rank].name.as_str(), *rank));
    // Each rank beside the next: two of one name are neighbours once sorted.
    if let Some((_, later)) = by_name
        .iter()
        .zip(by_name.iter().skip(1))
        .find(|(first, later)| package.recipes[**first].name == package.recipes[**later].name)
    {
        return Err(malformed("recipe name", *later, None));
    }
    for (rank, entry) in package.inventory.entries.iter().enumerate() {
        let values = entry.values.to_native();
        // The variants are in ascending order of their values, checked above: one binary search.
        let names_variant = usize::try_from(entry.recipe.to_native())
            .ok()
            .and_then(|recipe| package.recipes.get(recipe))
            .is_some_and(|recipe| {
                recipe
                    .variants
                    .binary_search_by_key(&values, |variant| variant.values.to_native())
                    .is_ok()
            });
        if !names_variant {
            return Err(malformed("inventory entry", rank, None));
        }
    }
    let api = &package.header.api;
    for (rank, archive) in package.archives.iter().enumerate() {
        let of_its_sort = match archive.kind {
            ArchivedArchiveKind::MetalArchive => {
                *api == ArchivedPackageApi::Metal
                    && archive.name.is_empty()
                    && archive
                        .artifact
                        .as_ref()
                        .is_some_and(|artifact| inside(artifact.to_native(), artifacts))
            }
            ArchivedArchiveKind::StateDatabase => {
                *api == ArchivedPackageApi::Direct3d12
                    && !archive.name.is_empty()
                    && archive.artifact.is_none()
            }
        };
        if !of_its_sort {
            return Err(malformed("archive", rank, None));
        }
    }
    Ok(())
}

/// The checks of the recipe at `owner` in the list of the recipes: every axis inside the word of
/// the values without overlap, its variant with branches inside its list, every variant of at most
/// the stages of a pipeline on artifacts of the package, each value of an axis below the values of
/// that axis, the variants in strictly ascending order of their values (each values once). The
/// variant with branches is one of them, at its place in that order: `Recipe::branching` is its
/// rank in the sorted list, and a binary search by values finds it as any other.
fn check_recipe(
    recipe: &ArchivedRecipe,
    artifacts: usize,
    owner: usize,
) -> Result<(), PackageError> {
    let of_recipe = Some(("recipe", owner));
    let mut taken = 0_u64;
    // Each axis takes one bit at least, without overlap: at most one per bit of the word.
    let mut axes = [(0_u8, 0_u64, 0_u64); AXIS_VALUE_BITS as usize];
    for (rank, axis) in recipe.axes.iter().enumerate() {
        match axis_low_mask(axis) {
            Some(low) if taken & (low << axis.first_bit) == 0 => {
                taken |= low << axis.first_bit;
                axes[rank] = (axis.first_bit, low, u64::from(axis.values.to_native()));
            }
            _ => return Err(malformed("axis", rank, of_recipe)),
        }
    }
    let axes = &axes[..recipe.axes.len()];
    let branching = recipe.branching.to_native();
    if !inside(branching, recipe.variants.len()) {
        return Err(malformed(
            "branching variant",
            usize::try_from(branching).unwrap_or(usize::MAX),
            of_recipe,
        ));
    }
    let mut before: Option<u64> = None;
    for (rank, variant) in recipe.variants.iter().enumerate() {
        let values = variant.values.to_native();
        let stages_fit = !variant.stages.is_empty()
            && variant.stages.len() <= STAGES_PER_PIPELINE
            && variant
                .stages
                .iter()
                .all(|stage| inside(stage.artifact.to_native(), artifacts));
        let values_fit = values & !taken == 0
            && axes
                .iter()
                .all(|&(first_bit, low, count)| (values >> first_bit) & low < count);
        let ascending = before.is_none_or(|before| before < values);
        if !stages_fit || !values_fit || !ascending {
            return Err(malformed("variant", rank, of_recipe));
        }
        before = Some(values);
    }
    Ok(())
}

/// Why a package was refused. Small and `Copy`: it never allocates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PackageError {
    /// `shader.package_unreadable`: the file could not be read.
    Unreadable {
        /// What the system said.
        kind: io::ErrorKind,
    },
    /// `shader.package_unreadable`: the path is not a file.
    NotAFile,
    /// `shader.package_unreadable`: the file is longer than `shader.package.max_bytes`.
    TooLarge {
        /// Its bytes.
        bytes: u64,
        /// The most `shader.package.max_bytes` takes.
        max_bytes: u64,
    },
    /// `shader.package_malformed`: not a package, or a rank or a value outside its list.
    Malformed {
        /// The part of the format that is wrong.
        part: &'static str,
        /// The rank of the wrong item in its list.
        rank: u32,
        /// The part and the rank of the item whose list holds it, for an item of a nested list
        /// (an axis or a variant of a recipe, a field of an interface).
        owner: Option<(&'static str, u32)>,
    },
    /// `shader.package_version`: another version of the format.
    Version {
        /// The version the package was written in.
        found: u32,
        /// The version this engine reads.
        expected: u32,
    },
}

/// The refusal of an error of the system: unreadable, with its kind.
impl From<io::Error> for PackageError {
    fn from(error: io::Error) -> Self {
        Self::Unreadable { kind: error.kind() }
    }
}

impl HasErrorCode for PackageError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Unreadable { .. } | Self::NotAFile | Self::TooLarge { .. } => {
                codes::PACKAGE_UNREADABLE
            }
            Self::Malformed { .. } => codes::PACKAGE_MALFORMED,
            Self::Version { .. } => codes::PACKAGE_VERSION,
        }
    }
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { kind } => write!(f, "the package could not be read: {kind}"),
            Self::NotAFile => write!(f, "the path of the package is not a file"),
            Self::TooLarge { bytes, max_bytes } => write!(
                f,
                "the package holds {bytes} bytes, past shader.package.max_bytes ({max_bytes})"
            ),
            Self::Malformed { part, rank, owner } => {
                write!(f, "the package is malformed: {part} at rank {rank}")?;
                match owner {
                    Some((owner, at)) => write!(f, " of the {owner} at rank {at}"),
                    None => Ok(()),
                }
            }
            Self::Version { found, expected } => write!(
                f,
                "the package is of format version {found}; this engine reads version {expected}"
            ),
        }
    }
}

impl std::error::Error for PackageError {}

#[cfg(test)]
mod tests;

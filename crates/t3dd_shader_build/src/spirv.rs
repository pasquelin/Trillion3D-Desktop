//! What a SPIR-V module says of itself
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.4): the capabilities and the extensions it declares, and the fields of its pushed data it
//! reads. The numbers are those of the SPIR-V specification, version 1.6.

use std::collections::BTreeMap;

use crate::BuildError;
use crate::codes::{COMPILE_FAILED, UNKNOWN_CAPABILITY};

/// Fixed (standard): the first word of a module.
const MAGIC: u32 = 0x0723_0203;

/// Fixed (standard): the words of the head of a module.
const HEAD_WORDS: usize = 5;

/// Fixed (standard): the operations read.
mod op {
    /// Fixed (standard): `OpString`: a number, then a text, which a debugger reads.
    pub(super) const STRING: u32 = 7;
    /// Fixed (standard): `OpExtension`.
    pub(super) const EXTENSION: u32 = 10;
    /// Fixed (standard): `OpCapability`.
    pub(super) const CAPABILITY: u32 = 17;
    /// Fixed (standard): `OpConstant`.
    pub(super) const CONSTANT: u32 = 43;
    /// Fixed (standard): `OpVariable`.
    pub(super) const VARIABLE: u32 = 59;
    /// Fixed (standard): `OpAccessChain`.
    pub(super) const ACCESS_CHAIN: u32 = 65;
    /// Fixed (standard): `OpInBoundsAccessChain`.
    pub(super) const IN_BOUNDS_ACCESS_CHAIN: u32 = 66;
    /// Fixed (standard): the operations that name a value without using it: its name, its decorations, the entry
    /// points that list it.
    pub(super) const NAMING: [u32; 7] = [5, 6, 15, 16, 71, 72, 332];
}

/// Fixed (standard): the storage class of pushed data.
const PUSH_CONSTANT: u32 = 9;

/// Fixed (standard): the capabilities every device of the floor carries, said "without a name" and
/// listed so that they are not refused as unknown: those Vulkan 1.3 gives with no optional feature
/// or requires of each device (appendix "Vulkan Environment for SPIR-V"), and those of the
/// resources read by index, without which the engine runs no shader. One an optional feature gives
/// (`Int16`, `ClipDistance`…) is not here: it is refused by its number until a path names it.
const FLOOR_CAPABILITIES: &[u32] = &[
    0,    // Matrix
    1,    // Shader
    29,   // SampledImageArrayDynamicIndexing
    30,   // StorageBufferArrayDynamicIndexing
    43,   // Sampled1D
    44,   // Image1D
    46,   // SampledBuffer
    47,   // ImageBuffer
    50,   // ImageQuery
    51,   // DerivativeControl
    56,   // StorageImageWriteWithoutFormat, of Vulkan 1.3
    61,   // GroupNonUniform
    4427, // DrawParameters
    5301, // ShaderNonUniform
    5302, // RuntimeDescriptorArray
    5307, // SampledImageArrayNonUniformIndexing
    5308, // StorageBufferArrayNonUniformIndexing
    5309, // StorageImageArrayNonUniformIndexing
    5345, // VulkanMemoryModel
    5346, // VulkanMemoryModelDeviceScope
    5347, // PhysicalStorageBufferAddresses
    5379, // DemoteToHelperInvocation
    6016, // DotProductInputAll
    6017, // DotProductInput4x8Bit
    6018, // DotProductInput4x8BitPacked
    6019, // DotProduct
];

/// Fixed (standard): the capabilities that ask a path of the engine, and its name.
const NAMED_CAPABILITIES: &[(u32, &str)] = &[
    (11, "shader_int64"),
    (4422, "fragment_shading_rate"),
    (4472, "ray_query"),
    (5283, "mesh_shader"),
    (6022, "cooperative_matrix"),
];

/// Fixed (standard): the extensions every device of the floor carries, most of them parts of
/// Vulkan 1.3.
const FLOOR_EXTENSIONS: &[&str] = &[
    "SPV_KHR_storage_buffer_storage_class",
    "SPV_KHR_physical_storage_buffer",
    "SPV_KHR_non_semantic_info",
    "SPV_KHR_shader_draw_parameters",
    "SPV_KHR_vulkan_memory_model",
    "SPV_KHR_float_controls",
    "SPV_KHR_integer_dot_product",
    "SPV_EXT_descriptor_indexing",
    "SPV_EXT_demote_to_helper_invocation",
    "SPV_GOOGLE_user_type",
    "SPV_GOOGLE_hlsl_functionality1",
    "SPV_GOOGLE_decorate_string",
];

/// Fixed (standard): the extensions that ask a path of the engine, and its name.
const NAMED_EXTENSIONS: &[(&str, &str)] = &[
    ("SPV_KHR_fragment_shading_rate", "fragment_shading_rate"),
    ("SPV_KHR_ray_query", "ray_query"),
    ("SPV_EXT_mesh_shader", "mesh_shader"),
    ("SPV_KHR_cooperative_matrix", "cooperative_matrix"),
];

/// The fields of the pushed data a module reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PushReads {
    /// These fields, by their ranks, in ascending order.
    Fields(Vec<u32>),
    /// The block is taken whole: every field is read.
    Whole,
}

impl PushReads {
    /// Whether the field of rank `rank` is read.
    pub(crate) fn reads(&self, rank: u32) -> bool {
        match self {
            Self::Fields(fields) => fields.contains(&rank),
            Self::Whole => true,
        }
    }
}

/// A module, its words read.
#[derive(Debug)]
pub(crate) struct Module {
    words: Vec<u32>,
}

impl Module {
    /// The module of `bytes`, the artifact said `shown`.
    ///
    /// # Errors
    ///
    /// `shader_build.compile_failed` for bytes that are no module of this machine's order.
    pub(crate) fn read(bytes: &[u8], shown: &str) -> Result<Self, BuildError> {
        let (words, rest) = bytes.as_chunks::<{ size_of::<u32>() }>();
        let words: Vec<u32> = words.iter().copied().map(u32::from_le_bytes).collect();
        let module = Self { words };
        if !rest.is_empty()
            || module.words.len() < HEAD_WORDS
            || module.words.first() != Some(&MAGIC)
            || module
                .instructions()
                .any(|instruction| instruction.is_none())
        {
            return Err(BuildError::new(
                COMPILE_FAILED,
                format!("the output of `{shown}` is not a SPIR-V module"),
            ));
        }
        Ok(module)
    }

    /// Its instructions: the operation and its operands; a `None` ends a module cut short.
    fn instructions(&self) -> impl Iterator<Item = Option<(u32, &[u32])>> {
        let mut rest = self.words.get(HEAD_WORDS..).unwrap_or_default();
        core::iter::from_fn(move || {
            let first = *rest.first()?;
            let count = usize::try_from(first >> u16::BITS).unwrap_or(usize::MAX);
            let Some(instruction) = rest.get(..count).filter(|words| !words.is_empty()) else {
                rest = &[];
                return Some(None);
            };
            rest = &rest[count..];
            Some(Some((first & u32::from(u16::MAX), &instruction[1..])))
        })
    }

    /// Its bytes, each folder of `places` written by its name wherever a text a debugger reads names
    /// it: `slangc -g` keeps there the paths of the sources and its own arguments, and has no option
    /// to name them otherwise (request 324). The longest folder is read first: one may hold another.
    ///
    /// # Errors
    ///
    /// `shader_build.compile_failed` for a text longer than an instruction holds.
    pub(crate) fn without_places(&self, places: &[(String, &str)]) -> Result<Vec<u8>, BuildError> {
        let mut places: Vec<_> = places
            .iter()
            .filter(|(folder, _)| !folder.is_empty())
            .collect();
        places.sort_by_key(|(folder, _)| core::cmp::Reverse(folder.len()));
        let head = self.words.get(..HEAD_WORDS).unwrap_or_default();
        let mut written = head.to_vec();
        for (operation, operands) in self.instructions().flatten() {
            let mut operands = operands.to_vec();
            if operation == op::STRING
                && let Some((number, text)) = operands.split_first()
            {
                let held = literal(text);
                let named = places.iter().fold(held.clone(), |text, (folder, name)| {
                    folder_named(&text, folder, name)
                });
                if named != held {
                    operands = core::iter::once(*number).chain(words_of(&named)).collect();
                }
            }
            let count = u16::try_from(operands.len() + 1).map_err(|_| {
                BuildError::new(COMPILE_FAILED, "a text of the SPIR-V module is too long")
            })?;
            written.push(u32::from(count) << u16::BITS | operation);
            written.extend(operands);
        }
        Ok(written.into_iter().flat_map(u32::to_le_bytes).collect())
    }

    /// The paths of the engine its capabilities and its extensions ask, added to `needs`.
    ///
    /// # Errors
    ///
    /// `shader_build.unknown_capability` for one of neither table, named with the artifact `shown`.
    pub(crate) fn needs(
        &self,
        shown: &str,
        needs: &mut Vec<&'static str>,
    ) -> Result<(), BuildError> {
        let unknown = |what: String| {
            BuildError::new(
                UNKNOWN_CAPABILITY,
                format!("`{shown}` asks {what}, which no path of the engine names"),
            )
        };
        for (operation, operands) in self.instructions().flatten() {
            match operation {
                op::CAPABILITY => {
                    let number = operands.first().copied().unwrap_or(u32::MAX);
                    match NAMED_CAPABILITIES
                        .iter()
                        .find(|(known, _)| *known == number)
                    {
                        Some((_, name)) => needs.push(name),
                        None if FLOOR_CAPABILITIES.contains(&number) => {}
                        None => return Err(unknown(format!("the capability {number} of SPIR-V"))),
                    }
                }
                op::EXTENSION => {
                    let name = literal(operands);
                    match NAMED_EXTENSIONS.iter().find(|(known, _)| *known == name) {
                        Some((_, path)) => needs.push(path),
                        None if FLOOR_EXTENSIONS.contains(&name.as_str()) => {}
                        None => return Err(unknown(format!("the extension `{name}` of SPIR-V"))),
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The fields of its pushed data it reads: those its chains of access start with; the whole
    /// block when it is used otherwise.
    pub(crate) fn push_reads(&self) -> PushReads {
        let mut constants: BTreeMap<u32, u32> = BTreeMap::new();
        let mut block = None;
        let mut fields = Vec::new();
        for (operation, operands) in self.instructions().flatten() {
            match (operation, operands) {
                (op::CONSTANT, &[_, id, value, ..]) => {
                    constants.insert(id, value);
                }
                (op::VARIABLE, &[_, id, PUSH_CONSTANT, ..]) => block = Some(id),
                (operation, _) if op::NAMING.contains(&operation) => {}
                (op::ACCESS_CHAIN | op::IN_BOUNDS_ACCESS_CHAIN, &[_, _, base, field, ..])
                    if Some(base) == block =>
                {
                    match constants.get(&field) {
                        Some(rank) => fields.push(*rank),
                        None => return PushReads::Whole,
                    }
                }
                // Any other instruction that holds the number of the block takes it whole. A
                // literal of the same number says so too: a field said read that is not, never
                // the other way.
                (_, operands) if block.is_some_and(|block| operands.contains(&block)) => {
                    return PushReads::Whole;
                }
                _ => {}
            }
        }
        fields.sort_unstable();
        fields.dedup();
        PushReads::Fields(fields)
    }
}

/// `text`, the folder `folder` written `name` where it is a whole folder.
fn folder_named(text: &str, folder: &str, name: &str) -> String {
    let mut parts = text.split(folder);
    let mut named = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let whole = part.is_empty() || part.starts_with(['/', '\\', '"']);
        named.push_str(if whole { name } else { folder });
        named.push_str(part);
    }
    named
}

/// The words that hold `text`, ended by a zero: what [`literal`] reads.
fn words_of(text: &str) -> Vec<u32> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes.resize(bytes.len().next_multiple_of(size_of::<u32>()), 0);
    let (words, _) = bytes.as_chunks();
    words.iter().copied().map(u32::from_le_bytes).collect()
}

/// The text held by `words`, four bytes each, ended by a zero.
fn literal(words: &[u32]) -> String {
    let bytes: Vec<u8> = words
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .take_while(|byte| *byte != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

//! The reading of the AIR of a library of Metal, as `metal-objdump -d` prints it: its functions
//! and their instructions, its structures and their bytes, the marks of function constants, of
//! the read of the tile and of a function of tile, and a hash of the code that leaves out what
//! names the file.
//!
//! AIR is the intermediate form of Metal (a form of LLVM IR); the driver turns it into the code
//! of the GPU when the pipeline is made. Its instructions are a measure of the code a chain
//! gives the driver, not of the time on the GPU.

use bench_runner::{FNV_OFFSET_BASIS, fnv1a};
use std::collections::BTreeMap;

/// The AIR of one library, read.
#[derive(Debug, Default)]
pub struct Air {
    /// Each function defined, by name, and its instructions, summed over the modules that
    /// define the same name (a helper copied in each module of a library).
    pub functions: BTreeMap<String, u64>,
    /// The line of the definition of each function.
    pub signatures: BTreeMap<String, String>,
    /// Each named structure and its body, as written (`{ … }` or `<{ … }>`).
    pub structures: BTreeMap<String, String>,
    /// Whether the module declares function constants (`!air.function_constants`).
    pub function_constants: bool,
    /// Whether an argument of a function is a target read from the tile (`air.render_target` on
    /// an argument).
    pub tile_read: bool,
    /// Whether an argument of a function is an imageblock (`air.imageblock` on an argument): the
    /// mark of a function of tile, which reads and writes the pixels of its tile.
    pub tile_function: bool,
    /// The hash of the code, what names the file left out.
    pub code_hash: u64,
}

/// The mark of the function constants of a module.
const FUNCTION_CONSTANTS: &str = "!air.function_constants";
/// The mark of a target of a fragment.
const RENDER_TARGET: &str = "!\"air.render_target\"";
/// The mark of an imageblock, the memory of the tile a function of tile reads and writes.
const IMAGEBLOCK: &str = "!\"air.imageblock\"";
/// The head of the metadata of an argument: its index first.
const ARGUMENT_HEAD: &str = "!{i32 ";
/// What separates two items of a list of metadata.
const ITEM_SEPARATOR: &str = ", ";
/// Fixed (standard): the address space of AIR of the memory of the device (a buffer read or
/// written by index).
pub const DEVICE_SPACE: u32 = 1;
/// Fixed (standard): the address space of AIR of the constant memory (a constant buffer, the
/// block of push data).
pub const CONSTANT_SPACE: u32 = 2;
/// The head of the name of a function the compiler makes from the file's name.
const FILE_INITIALIZER: &str = "_GLOBAL__sub_I_";

/// Whether `line` is one that names the file or its place, left out of the hash.
fn names_the_file(line: &str) -> bool {
    line.contains("file format")
        || line.starts_with("0x")
        || line.starts_with("source_filename")
        || line.starts_with("; ModuleID")
}

/// `hash` carried over `line`, the name the compiler makes from the file's name cut to its
/// head: the pieces kept are hashed in place, nothing copied.
fn hash_without_file_name(mut hash: u64, line: &str) -> u64 {
    let mut rest = line;
    while let Some(at) = rest.find(FILE_INITIALIZER) {
        let after = at + FILE_INITIALIZER.len();
        hash = fnv1a(hash, &rest.as_bytes()[..after]);
        let tail = &rest[after..];
        let end = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
            .unwrap_or(tail.len());
        rest = &tail[end..];
    }
    fnv1a(hash, rest.as_bytes())
}

/// The name of the function a line `define … @name(…` defines.
fn defined_name(line: &str) -> Option<String> {
    let at = line.find('@')?;
    let tail = &line[at + 1..];
    let end = tail.find('(')?;
    Some(tail[..end].trim_matches('"').to_owned())
}

/// Whether a line of the body of a function is an instruction: indented, not a comment.
fn is_instruction(line: &str) -> bool {
    line.starts_with("  ") && {
        let t = line.trim();
        !t.is_empty() && !t.starts_with(';')
    }
}

/// Reads the text `text` of `metal-objdump -d`.
pub fn read(text: &str) -> Air {
    let mut air = Air::default();
    let mut hash = FNV_OFFSET_BASIS;
    let mut current: Option<String> = None;
    for line in text.lines() {
        if !names_the_file(line) {
            hash = hash_without_file_name(hash, line);
            hash = fnv1a(hash, b"\n");
        }
        if line.contains(FUNCTION_CONSTANTS) {
            air.function_constants = true;
        }
        if let Some(at) = line.find(ARGUMENT_HEAD) {
            let tail = &line[at + ARGUMENT_HEAD.len()..];
            if let Some(comma) = tail.find(ITEM_SEPARATOR) {
                let kind = &tail[comma + ITEM_SEPARATOR.len()..];
                air.tile_read |= kind.starts_with(RENDER_TARGET);
                air.tile_function |= kind.starts_with(IMAGEBLOCK);
            }
        }
        if line.starts_with("define ") {
            if let Some(name) = defined_name(line) {
                air.signatures
                    .entry(name.clone())
                    .or_insert_with(|| line.to_owned());
                air.functions.entry(name.clone()).or_insert(0);
                current = Some(name);
            }
            continue;
        }
        if line.starts_with('}') {
            current = None;
            continue;
        }
        if let Some(name) = &current {
            if is_instruction(line)
                && let Some(count) = air.functions.get_mut(name)
            {
                *count += 1;
            }
            continue;
        }
        if let Some((name, body)) = line.split_once(" = type ")
            && name.starts_with('%')
        {
            air.structures
                .insert(name.trim().to_owned(), body.trim().to_owned());
        }
    }
    air.code_hash = hash;
    air
}

/// The bytes and the alignment of a type of AIR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sized {
    /// Its bytes, padding at its end included.
    pub bytes: u64,
    /// Its alignment.
    pub align: u64,
}

/// Fixed (standard): the bits of a byte.
const BYTE_BITS: u64 = 8;
/// Fixed (standard): the bytes of a pointer of AIR (`p:64:64:64` of its layout).
const POINTER_BYTES: u64 = 8;
/// Fixed (standard): the bytes of a `half`.
const HALF_BYTES: u64 = 2;
/// Fixed (standard): the bytes of a `float`, in Metal as in Slang.
pub const FLOAT_BYTES: u64 = 4;
/// Fixed (standard): the bytes of a `double`.
const DOUBLE_BYTES: u64 = 8;

/// `value` rounded up to a multiple of `align`.
fn round_up(value: u64, align: u64) -> u64 {
    if align <= 1 {
        value
    } else {
        value.div_ceil(align) * align
    }
}

/// The fields of the body of a structure or the items of a list, split at the commas of the
/// outermost level.
fn top_level_items(body: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (at, c) in body.char_indices() {
        match c {
            '{' | '[' | '<' | '(' => depth += 1,
            '}' | ']' | '>' | ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(body[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    let last = body[start..].trim();
    if !last.is_empty() {
        items.push(last);
    }
    items
}

impl Air {
    /// The bytes and alignment of the type written `ty`, the named structures read from this
    /// module; `None` for a type this reading does not know.
    pub fn sized(&self, ty: &str) -> Option<Sized> {
        let ty = ty.trim();
        if ty.ends_with('*') {
            return Some(Sized {
                bytes: POINTER_BYTES,
                align: POINTER_BYTES,
            });
        }
        if ty.starts_with('%') {
            return self.sized(self.structures.get(ty)?);
        }
        if let Some(inner) = ty.strip_prefix("<{").and_then(|t| t.strip_suffix("}>")) {
            let bytes = top_level_items(inner)
                .iter()
                .map(|f| self.sized(f).map(|s| s.bytes))
                .sum::<Option<u64>>()?;
            return Some(Sized { bytes, align: 1 });
        }
        if let Some(inner) = ty.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
            let mut bytes = 0;
            let mut align = 1;
            for field in top_level_items(inner) {
                let s = self.sized(field)?;
                bytes = round_up(bytes, s.align) + s.bytes;
                align = align.max(s.align);
            }
            return Some(Sized {
                bytes: round_up(bytes, align),
                align,
            });
        }
        if let Some(inner) = ty.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            let (count, element) = inner.split_once(" x ")?;
            let s = self.sized(element)?;
            return Some(Sized {
                bytes: count.trim().parse::<u64>().ok()? * s.bytes,
                align: s.align,
            });
        }
        if let Some(inner) = ty.strip_prefix('<').and_then(|t| t.strip_suffix('>')) {
            let (count, element) = inner.split_once(" x ")?;
            let s = self.sized(element)?;
            let bytes = (count.trim().parse::<u64>().ok()? * s.bytes).next_power_of_two();
            return Some(Sized {
                bytes,
                align: bytes,
            });
        }
        let bytes = match ty {
            "half" => HALF_BYTES,
            "float" => FLOAT_BYTES,
            "double" => DOUBLE_BYTES,
            _ => {
                let bits = ty.strip_prefix('i')?.parse::<u64>().ok()?;
                bits.div_ceil(BYTE_BITS)
            }
        };
        Some(Sized {
            bytes,
            align: bytes,
        })
    }

    /// The bytes of the type each pointer argument of the function `name` points to, in the
    /// address space `space` (`1` device, `2` constant), in the order of the arguments; `None`
    /// when the function has no such argument, or one whose type this reading does not know (a
    /// pointer that does not write what it points to, `ptr`, included).
    pub fn pointee_bytes(&self, name: &str, space: u32) -> Option<Vec<u64>> {
        let line = self.signatures.get(name)?;
        let arguments = &line[line.find('(')? + 1..line.rfind(')')?];
        let mark = format!(" addrspace({space})");
        let bytes: Vec<u64> = top_level_items(arguments)
            .iter()
            .filter_map(|arg| arg.split_once(&mark))
            .map(|(ty, _)| self.sized(ty).map(|s| s.bytes))
            .collect::<Option<_>>()?;
        (!bytes.is_empty()).then_some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRINTED: &str = r#"probe.metallib:	file format metallib
Disassembly of section MODULE_LIST:

0x00000000000153 -- layout_main:
source_filename = "layout_main"
%struct.Shared_0 = type { <3 x float>, <3 x float>, float, [12 x i8] }
%struct.Shared_natural_0 = type { [3 x float], [3 x float], float }

define internal void @_GLOBAL__sub_I_unknown_Tx3zyT.metal() #0 section "air.static_init" {
  ret void
}
define void @layout_main(<3 x i32> noundef %0, %struct.Shared_natural_0 addrspace(1)* nocapture %1, %struct.Shared_0 addrspace(2)* nocapture %2) local_unnamed_addr #1 {
  %4 = load float, float addrspace(1)* %3, align 4
  ; a comment

5:
  ret void
}
!air.function_constants = !{!22}
!20 = !{i32 1, !"air.render_target", i32 0, !"air.arg_type_name", !"float4"}
"#;

    #[test]
    fn functions_structures_and_marks_are_read() {
        let air = read(PRINTED);
        assert_eq!(air.functions.get("layout_main"), Some(&2));
        assert!(air.function_constants);
        assert!(air.tile_read);
        assert_eq!(air.pointee_bytes("layout_main", 1), Some(vec![28]));
        assert_eq!(air.pointee_bytes("layout_main", 2), Some(vec![48]));
    }

    /// An argument whose type is not written says nothing of the layout, nor does a function
    /// without such an argument.
    #[test]
    fn a_type_not_read_gives_no_bytes() {
        let opaque = PRINTED.replace("%struct.Shared_natural_0 addrspace(1)*", "ptr addrspace(1)");
        let air = read(&opaque);
        assert_eq!(air.pointee_bytes("layout_main", 1), None);
        assert_eq!(air.pointee_bytes("layout_main", 2), Some(vec![48]));
        assert_eq!(air.pointee_bytes("layout_main", 3), None);
        let half = PRINTED.replace("nocapture %1,", "nocapture %1, ptr addrspace(1) %9,");
        assert_eq!(read(&half).pointee_bytes("layout_main", 1), None);
    }

    /// A function defined in two modules of the library counts the instructions of both.
    #[test]
    fn a_function_in_two_modules_counts_both() {
        let twice = format!("{PRINTED}{PRINTED}");
        assert_eq!(read(&twice).functions.get("layout_main"), Some(&4));
    }

    /// An argument marked as an imageblock makes a function of tile; a read of the target alone
    /// does not.
    #[test]
    fn an_imageblock_argument_is_a_tile_function() {
        let tile = read(
            "!18 = !{i32 0, !\"air.imageblock\", !\"implicit\", !\"air.arg_name\", !\"ib\"}\n",
        );
        assert!(tile.tile_function);
        assert!(!read(PRINTED).tile_function);
    }

    /// An output target alone is no read of the tile.
    #[test]
    fn an_output_target_is_no_tile_read() {
        let air = read("!17 = !{!\"air.render_target\", i32 0, i32 0}\n");
        assert!(!air.tile_read);
    }

    /// The name the compiler makes from the file and the place of the module change no hash.
    #[test]
    fn the_hash_leaves_out_the_name_of_the_file() {
        let other = PRINTED
            .replace("Tx3zyT", "Ab12Cd")
            .replace("0x00000000000153", "0x00000000000103")
            .replace("probe.metallib", "other.metallib");
        assert_eq!(read(PRINTED).code_hash, read(&other).code_hash);
        let changed = PRINTED.replace("align 4", "align 8");
        assert_ne!(read(PRINTED).code_hash, read(&changed).code_hash);
    }

    #[test]
    fn scalar_and_padded_structures_have_their_bytes() {
        let air = read(PRINTED);
        assert_eq!(
            air.sized("%struct.Shared_natural_0").map(|s| s.bytes),
            Some(28)
        );
        assert_eq!(air.sized("%struct.Shared_0").map(|s| s.bytes), Some(48));
        assert_eq!(
            air.sized("<{ [3 x float], i8 }>").map(|s| s.bytes),
            Some(13)
        );
        assert_eq!(
            air.sized("{ [1 x %struct.Shared_natural_0] }")
                .map(|s| s.bytes),
            Some(28)
        );
    }
}

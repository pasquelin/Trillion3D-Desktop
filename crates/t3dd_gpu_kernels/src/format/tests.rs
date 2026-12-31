//! The form of the kernels against its Slang source.

use super::*;

/// Fixed (test): the Slang source of the kernels.
const SOURCE: &str = include_str!("../../shaders/kernels.slang");

/// The fields of [`KernelPush`], in their order, as the source names them.
const PUSH_FIELDS: [&str; 20] = [
    "source",
    "target",
    "spine",
    "count",
    "count_word",
    "source_values",
    "target_values",
    "heads",
    "capacity",
    "tiles",
    "shift",
    "bound",
    "written_count",
    "written_count_word",
    "options",
    "grid_x",
    "digit_mask",
    "reserved0",
    "reserved1",
    "reserved2",
];

/// The value the source gives the constant `name`, `static const uint name = value;`, when the
/// value is a number.
fn constant_of(name: &str) -> Option<u64> {
    let head = format!("static const uint {name} = ");
    let line = SOURCE.lines().find(|line| line.starts_with(&head))?;
    let value = line.strip_prefix(&head)?.strip_suffix(';')?;
    if let Some(hex) = value.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).ok();
    }
    value.parse().ok()
}

/// The fields of the structure `KernelPush` of the source, in their order, each a `uint`.
fn push_fields_of_source() -> Vec<String> {
    let start = SOURCE
        .find("struct KernelPush")
        .unwrap_or_else(|| panic!("the source declares KernelPush"));
    let body = &SOURCE[start..];
    let open = body.find('{').unwrap_or_else(|| panic!("a body"));
    let close = body.find("};").unwrap_or_else(|| panic!("an end"));
    body[open + 1..close]
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let field = line
                .strip_prefix("uint ")
                .and_then(|rest| rest.strip_suffix(';'))
                .unwrap_or_else(|| panic!("a field of one word: {line}"));
            field.to_owned()
        })
        .collect()
}

/// The constants of the form, the fields of the block of pushed data and its size are those of
/// the Slang source: a field renamed, moved or added on one side alone, or a size changed on one
/// side alone, fails here. Fault seen failing: `shift` and `bound` swapped in the Rust block.
#[test]
fn format_follows_its_slang_source() {
    assert_eq!(constant_of("GROUP_THREADS"), Some(u64::from(GROUP_THREADS)));
    assert_eq!(
        constant_of("ITEMS_PER_THREAD"),
        Some(u64::from(ITEMS_PER_THREAD))
    );
    assert_eq!(constant_of("RADIX_BITS"), Some(u64::from(RADIX_BITS)));
    assert_eq!(constant_of("NO_CASE"), Some(u64::from(NO_CASE)));
    assert_eq!(constant_of("RECORD_WORDS"), Some(u64::from(RECORD_WORDS)));
    assert_eq!(constant_of("DRAW_WORDS"), Some(u64::from(DRAW_WORDS)));
    assert_eq!(
        constant_of("OPTION_ZERO_TAIL"),
        Some(u64::from(OPTION_ZERO_TAIL))
    );
    assert_eq!(
        constant_of("SPINE_WORDS_PER_TILE"),
        Some(u64::from(SPINE_WORDS_PER_TILE))
    );
    assert_eq!(
        constant_of("SPINE_TOTAL_WORD"),
        Some(u64::from(SPINE_TOTAL_WORD))
    );
    let fields = push_fields_of_source();
    assert_eq!(fields, PUSH_FIELDS);
    assert_eq!(
        u32::try_from(fields.len() * size_of::<u32>()).ok(),
        Some(PUSH_BYTES)
    );
    // Each field of the Rust block at the place of its name in the source.
    let push = KernelPush {
        source: 0,
        target: 1,
        spine: 2,
        count: 3,
        count_word: 4,
        source_values: 5,
        target_values: 6,
        heads: 7,
        capacity: 8,
        tiles: 9,
        shift: 10,
        bound: 11,
        written_count: 12,
        written_count_word: 13,
        options: 14,
        grid_x: 15,
        digit_mask: 16,
        reserved0: 17,
        reserved1: 18,
        reserved2: 19,
    };
    let words: &[u32] = bytemuck::cast_slice(push.bytes());
    let ranks: Vec<u32> = (0..20).collect();
    assert_eq!(words, ranks.as_slice());
}

/// The memory of a group the source lays out is the one the form counts, within the least a
/// device gives.
#[test]
fn group_memory_follows_its_slang_source() {
    let words = constant_of("GROUP_THREADS")
        .zip(constant_of("ITEMS_PER_THREAD"))
        .map(|(threads, items)| 4 * threads + 2 * threads * items + threads);
    assert_eq!(
        words.map(|words| words * 4),
        Some(u64::from(GROUP_MEMORY_BYTES))
    );
    assert!(SOURCE.contains("static const uint GROUP_WORDS = BINS + RADIX_BINS;"));
}

//! The tests of the source format (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/011-plan-de-tests-et-de-mesures.md §12, « format », lot scene-L1): the
//! canonical round trip byte for byte, the canonical rewriting of any valid TOML, the
//! errors with their line and column, the conflict marker, the floats to the bit, the
//! comments in their place, a block read alone, TOML 1.0 at the writing, the golden files,
//! the reserved keys, the tracks and their curves, the cell deltas, the thumbnail, the file of
//! an object that a rename or a move never changes. The tests
//! of the syntax need no engine; those of the meaning (`engine`) read and write components.

mod common;
#[path = "common/remarks.rs"]
mod remarks;

use t3dd_base::StableId;
use t3dd_base::test_support::allocations_of;
use t3dd_collections::ContentHash;
#[cfg(feature = "engine")]
use t3dd_ecs::TypeRegistry;
#[cfg(feature = "engine")]
use t3dd_scene::document::DocumentWriter;
use t3dd_scene::format::syntax::{
    CellBase, CellFingerprint, DocumentClass, LoadMode, SourceTree, SyntaxReader, TableKind,
    TreeWriter, shard_of, write_source_tree,
};
use t3dd_scene::format::{ParseProblem, SceneError, Unwritable, codes};
#[cfg(feature = "engine")]
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::scan_types;
#[cfg(feature = "engine")]
use t3dd_scene::test_support::open_document;
use t3dd_scene::test_support::tree_of;

use remarks::{said, said_at};

use t3dd_base::test_support::{Draws, Outcome};

/// The file of the design (§3.4), in the canonical form the writer gives.
const CANONICAL: &str = r#"#:schema ../.t3dd/schema/scene.schema.json
format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 60

[[include]]
document = "77aa00bb11cc22dd-0000000000000003"
path = "scenes/terrain.scene.toml"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Tower A"
instance_of = { document = "291f00000000beef-0000000000000001", path = "scenes/props/tower.scene.toml" }
variant = "ruined"

[[object.override]]
target = "291f00000000beef-0000000000000003"
component = "render.mesh_ref@4"
field = "material"
value = "5d0c11aa22bb33cc-0000000000000010"

# A crate on the floor
[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a0V"

[object."spatial.placement@1"]
position = [12.5, 0.0, -3.25] # metres
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object.track]]
component = "spatial.placement@1"
field = "position"

[object.track.curve]
kind = "hermite"
rate = "24000/1001"
keys = [
  { t = 0, v = 1.0, slope_in = 0.0, slope_out = 0.0 },
  { t = 24024, v = 0.1, slope_in = 0.0, slope_out = 0.0 },
]
"#;

/// The header of the small files of the tests.
const HEAD: &str = "format = \"t3dd.scene.v1\"\n";

/// Reads `text` and writes it again.
fn rewrite(text: &str) -> Result<String, SceneError> {
    Ok(written(&tree_of(text)?))
}

/// The text of `tree`.
fn written(tree: &SourceTree) -> String {
    let mut text = String::new();
    write_source_tree(tree, &mut text);
    text
}

/// The identities of the objects of a written text, in the order of the text.
fn ids_in(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("id = \""))
        .map(|rest| rest.trim_end_matches('"'))
        .collect()
}

#[test]
fn canonical_file_round_trips_bytes() -> Outcome {
    assert_eq!(rewrite(CANONICAL)?, CANONICAL);
    let tree = tree_of(CANONICAL)?;
    assert_eq!(tree.schema(), Some("../.t3dd/schema/scene.schema.json"));
    assert_eq!(
        tree.format().map(|format| format.class),
        Some(DocumentClass::Scene)
    );
    let tower = tree
        .object(StableId::parse("1f2c4a1b7e3d5f60-000000000000002b")?)
        .ok_or("the tower")?;
    assert_eq!(
        tower.instance_of(),
        Some(StableId::parse("291f00000000beef-0000000000000001")?)
    );
    assert_eq!(
        tree.instance_path(tower),
        Some("scenes/props/tower.scene.toml")
    );
    assert_eq!(tree.object_variant(tower), Some("ruined"));
    Ok(())
}

#[test]
fn valid_toml_not_canonical_is_written_canonically() -> Outcome {
    let written_by_hand = r#"
id = '1f2c4a1b7e3d5f60-0000000000000001'
format = "t3dd.scene.v1"
settings.values."frame.sim.rate_hz" = 0x3c

[[object]]
name = "Child"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
id = "1f2c4a1b7e3d5f60-000000000000002a"

[object."test.z@1"]
value = 1e2
[object."test.a@2"]
point.x = 1.5
point.y = -2
when = 1979-05-27 07:32Z
[object."test.a@2".inner]
deep = { b = 'x', a = [1,2,3,] }

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000007"
name = """Root"""
"#;
    let expected = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 60

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000007"
name = "Root"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Child"
parent = "1f2c4a1b7e3d5f60-0000000000000007"

[object."test.a@2"]
point = { x = 1.5, y = -2 }
when = 1979-05-27T07:32:00Z
inner = { deep = { b = "x", a = [1, 2, 3] } }

[object."test.z@1"]
value = 100.0
"#;
    let first = rewrite(written_by_hand)?;
    assert_eq!(first, expected);
    assert_eq!(
        rewrite(&first)?,
        first,
        "the canonical form is a fixed point"
    );
    Ok(())
}

#[test]
fn each_error_gives_its_line_and_column() -> Outcome {
    let broken = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\nname = = 3\n";
    match rewrite(broken) {
        Err(SceneError::ParseFailed(spot, ParseProblem::Syntax)) => {
            assert_eq!((spot.line, spot.column), (5, 8));
        }
        other => return Err(format!("a syntax error, not {other:?}").into()),
    }
    let twice = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\nname = \"a\"\nname = \"b\"\n";
    match rewrite(twice) {
        Err(SceneError::ParseFailed(spot, ParseProblem::Duplicate)) => assert_eq!(spot.line, 6),
        other => return Err(format!("a duplicate, not {other:?}").into()),
    }
    let without_id = "format = \"t3dd.scene.v1\"\n\n[[object]]\nname = \"a\"\n";
    match rewrite(without_id) {
        Err(SceneError::ParseFailed(spot, ParseProblem::Grammar(_))) => assert_eq!(spot.line, 3),
        other => return Err(format!("an object without id, not {other:?}").into()),
    }
    // A format the engine does not know is said at its key; a missing one at the header.
    let unknown = "id = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\nformat = \"t3dd.unknown.v1\"\n";
    match rewrite(unknown) {
        Err(SceneError::FormatUnknown(spot)) => assert_eq!((spot.line, spot.column), (3, 1)),
        other => return Err(format!("an unknown format, not {other:?}").into()),
    }
    match rewrite("name = \"no format\"\n") {
        Err(SceneError::FormatUnknown(spot)) => assert_eq!((spot.line, spot.column), (1, 1)),
        other => return Err(format!("a missing format, not {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_conflict_marker_has_its_own_message() -> Outcome {
    let merged = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n<<<<<<< ours\nname = \"a\"\n=======\nname = \"b\"\n>>>>>>> theirs\n";
    match rewrite(merged) {
        Err(SceneError::ParseFailed(spot, ParseProblem::ConflictMarker)) => {
            assert_eq!((spot.line, spot.column), (5, 1));
            assert!(ParseProblem::ConflictMarker.reason().contains("merge"));
        }
        other => return Err(format!("a conflict marker, not {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_format_too_new_is_refused() {
    let newer = "format = \"t3dd.scene.v2\"\n";
    assert_eq!(
        rewrite(newer),
        Err(SceneError::FormatTooNew { read: 2, engine: 1 })
    );
}

#[test]
fn floats_of_64_bits_round_trip_to_the_bit() -> Outcome {
    let values = [
        -0.0,
        0.0,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.1,
        1e300,
        -2.5e-300,
        12_345_678.901_234_567,
        // The last bit of the mantissa, past what an integer of the float holds.
        f64::from_bits(0x4340_0000_0000_0001),
    ];
    let mut text = String::from(
        "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n\n[object.\"test.n@1\"]\nvalues = [",
    );
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            text.push_str(", ");
        }
        text.push_str(&format!("{value:e}"));
    }
    text.push_str("]\n");
    let written = rewrite(&text)?;
    assert_eq!(rewrite(&written)?, written);
    let line = written
        .lines()
        .find(|line| line.starts_with("values = "))
        .ok_or("the values")?;
    let inner = line.trim_start_matches("values = [").trim_end_matches(']');
    let parts: Vec<&str> = inner.split(", ").collect();
    assert_eq!(parts.len(), values.len(), "{line}");
    for (written, value) in parts.iter().zip(values) {
        let read: f64 = written.parse()?;
        assert_eq!(read.to_bits(), value.to_bits(), "{written}");
        assert!(
            written.contains('.') || written.contains('e') || written.contains("inf"),
            "{written} has a fractional part or an exponent"
        );
    }
    Ok(())
}

#[test]
fn comments_are_put_back_in_their_place() -> Outcome {
    let text = r#"# The header
format = "t3dd.scene.v1" # the grammar

# The root
[[object]] # first
id = "1f2c4a1b7e3d5f60-0000000000000007"
# Its name
name = "Root"

# Where it lies
[object."test.p@1"] # placed
# Along x
x = 1.0 # metres
y = 2.0

# The end of the file
"#;
    assert_eq!(rewrite(text)?, text);
    let tree = tree_of(text)?;
    let root = tree
        .object(StableId::parse("1f2c4a1b7e3d5f60-0000000000000007")?)
        .ok_or("the root")?;
    let tables = tree.tables(root);
    let keys = tables.first().ok_or("the keys")?;
    let name = tree.entry(keys, "name").ok_or("the name")?;
    assert_eq!(
        tree.leading_comments(name).collect::<Vec<_>>(),
        vec!["# Its name"]
    );
    let block = tables
        .iter()
        .find(|table| table.kind() == TableKind::Component)
        .ok_or("the block")?;
    let x = tree.entry(block, "x").ok_or("x")?;
    assert_eq!(tree.trailing_comment(x), Some("# metres"));
    Ok(())
}

#[test]
fn comments_inside_values_survive_two_rewrites() -> Outcome {
    let text = r#"format = "t3dd.scene.v1"
sizes = [
  1,
  # the last size
]

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000001"
list = [
  1, # one
  # before two
  2,
] # after the list
other = 3

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000002"
last = [
  4,
  # inside the last value
]

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000003"
"#;
    let once = rewrite(text)?;
    assert_eq!(
        rewrite(&once)?,
        once,
        "the second rewriting changes nothing"
    );
    let comments = [
        "# the last size",
        "# one",
        "# before two",
        "# after the list",
        "# inside the last value",
    ];
    for comment in comments {
        assert_eq!(once.matches(comment).count(), 1, "{comment} in\n{once}");
    }
    // The comment after a value stays at the end of its line; one inside it goes above.
    assert!(
        once.contains("# one\nlist = [1, 2] # after the list\n"),
        "{once}"
    );
    Ok(())
}

#[test]
fn settings_comments_go_to_their_first_table() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n# The settings\n[settings] # all of them\n\n[settings.values]\na = 1\n";
    let written = rewrite(text)?;
    assert!(
        written.contains("# The settings\n# all of them\n[settings.values]\n"),
        "{written}"
    );
    assert_eq!(rewrite(&written)?, written);
    Ok(())
}

#[test]
fn a_block_read_alone_equals_the_block_read_in_the_file() -> Outcome {
    let whole = tree_of(CANONICAL)?;
    let start = CANONICAL
        .find("# A crate on the floor")
        .ok_or("the block")?;
    let end = CANONICAL.len();
    let alone = format!(
        "format = \"t3dd.scene.v1\"\n\n{}",
        CANONICAL.get(start..end).ok_or("the slice")?
    );
    let single = tree_of(&alone)?;
    let crate_id = StableId::parse("1f2c4a1b7e3d5f60-000000000000002a")?;
    let in_file = whole.object(crate_id).ok_or("in the file")?;
    let read_alone = single.object(crate_id).ok_or("alone")?;
    let render = |tree: &SourceTree, object| {
        let mut out = Vec::new();
        for table in tree.tables(object) {
            out.push(format!(
                "{:?} {} {}",
                table.kind(),
                tree.name(table),
                table.version()
            ));
            for entry in tree.entries(table) {
                out.push(format!("{} = {}", tree.key(entry), tree.value(entry)));
            }
        }
        out
    };
    assert_eq!(render(&whole, in_file), render(&single, read_alone));
    Ok(())
}

/// Whether `text` holds a construct of TOML 1.1 that TOML 1.0 does not read: an inline
/// table over several lines or with a trailing comma, the escapes `\e` and `\xHH`, a time
/// without seconds, or a raw control character in a string (DEL among them).
fn toml_1_1_construct(text: &str) -> Option<String> {
    /// A string being read: its closing delimiter, and whether it takes escapes.
    struct Open {
        delimiter: &'static str,
        escapes: bool,
    }
    let bytes = text.as_bytes();
    let mut open: Option<Open> = None;
    let mut inline_depth = 0_u32;
    let mut index = 0;
    while index < bytes.len() {
        let rest = text.get(index..).unwrap_or_default();
        match &open {
            Some(string) => {
                if string.escapes && rest.starts_with('\\') {
                    let escaped = rest.get(1..2).unwrap_or_default();
                    if escaped == "e" || escaped == "x" {
                        return Some(format!("the escape \\{escaped} at {index}"));
                    }
                    index += 2;
                    continue;
                }
                if rest.starts_with(string.delimiter) {
                    index += string.delimiter.len();
                    open = None;
                    continue;
                }
                let character = rest.chars().next().unwrap_or_default();
                if character.is_control() && character != '\n' && character != '\t' {
                    return Some(format!("a raw control character at {index}"));
                }
            }
            None => {
                let (delimiter, escapes) = if rest.starts_with("\"\"\"") {
                    ("\"\"\"", true)
                } else if rest.starts_with("'''") {
                    ("'''", false)
                } else if rest.starts_with('"') {
                    ("\"", true)
                } else if rest.starts_with('\'') {
                    ("'", false)
                } else {
                    ("", false)
                };
                if !delimiter.is_empty() {
                    open = Some(Open { delimiter, escapes });
                    index += delimiter.len();
                    continue;
                }
                let in_number = index
                    .checked_sub(1)
                    .and_then(|before| bytes.get(before))
                    .is_some_and(|&byte| byte.is_ascii_digit() || byte == b':');
                if !in_number && is_time_without_seconds(rest) {
                    return Some(format!("a time without seconds at {index}"));
                }
                if rest.starts_with('{') {
                    inline_depth += 1;
                } else if rest.starts_with('}') {
                    let before = text.get(..index).unwrap_or_default().trim_end();
                    if before.ends_with(',') {
                        return Some(format!("a trailing comma in an inline table at {index}"));
                    }
                    inline_depth = inline_depth.saturating_sub(1);
                } else if rest.starts_with('\n') && inline_depth > 0 {
                    return Some(format!("an inline table over two lines at {index}"));
                } else if rest.starts_with('#') {
                    index += rest.find('\n').unwrap_or(rest.len());
                    continue;
                }
            }
        }
        index += rest.chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// Whether `rest` starts with `HH:MM` not followed by `:`: a time without its seconds.
fn is_time_without_seconds(rest: &str) -> bool {
    let bytes = rest.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    digit(0)
        && digit(1)
        && bytes.get(2) == Some(&b':')
        && digit(3)
        && digit(4)
        && bytes.get(5) != Some(&b':')
}

#[test]
fn the_check_of_toml_1_1_finds_what_it_looks_for() {
    let found = |text: &str| toml_1_1_construct(text).is_some();
    assert!(found("a = 07:32\n"));
    assert!(found("a = 1979-05-27T07:32Z\n"));
    assert!(!found("a = 07:32:00\n"));
    assert!(!found("a = '07:32'\n"), "inside a literal string");
    assert!(!found("a = 'C:\\x'\n"), "a literal string takes no escape");
    assert!(found("a = \"\\x41\"\n"));
    assert!(found("a = \"\u{7f}\"\n"), "DEL raw in a string");
    assert!(found("a = { b = 1, }\n"));
    assert!(found("a = { b = 1,\n c = 2 }\n"));
}

#[test]
fn writer_emits_no_toml_1_1_construct() -> Outcome {
    let mut draws = Draws::new(0x0123_4567_89ab_cdef);
    let mut text = String::from(HEAD);
    for object in 1..=5_u64 {
        text.push_str(&format!(
            "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{object:016x}\"\n\n[object.\"test.many@1\"]\n"
        ));
        for rank in 0..80 {
            let bits = draws.number();
            let value = match rank % 8 {
                0 => {
                    // A text of a control character, escapes of 1.1 and DEL among them.
                    let code = match u32::try_from(bits % 33).unwrap_or_default() {
                        32 => 0x7f,
                        code => code,
                    };
                    format!("\"a\\u{code:04X}b \\\\ \\\" \\n end\"")
                }
                1 => format!(
                    "{:e}",
                    f64::from_bits(bits & !(0x7ff << 52) | (0x3ff << 52))
                ),
                2 => format!("{}", bits.cast_signed() >> 3),
                3 => format!(
                    "{{ a = {{ b = [1, 2, {{ c = \"x\" }}] }}, d = {} }}",
                    bits.is_multiple_of(2)
                ),
                4 => format!("{:02}:{:02}", bits % 24, (bits >> 8) % 60),
                5 => format!("1979-05-27 {:02}:{:02}Z", bits % 24, (bits >> 8) % 60),
                6 => "[\n  { t = 1, v = 2 },\n  { t = 3, v = 4 },\n]".to_owned(),
                _ => "\"\"\"line one\nline \"two\"\n\"\"\"".to_owned(),
            };
            text.push_str(&format!("v{rank} = {value}\n"));
        }
    }
    let written = rewrite(&text)?;
    assert_eq!(ids_in(&written).len(), 5);
    if let Some(construct) = toml_1_1_construct(&written) {
        return Err(format!("the writer wrote {construct}").into());
    }
    assert_eq!(rewrite(&written)?, written);
    Ok(())
}

#[test]
fn texts_with_lines_like_headers_or_comments_stay_on_one_line() -> Outcome {
    let texts = [
        "x\n# todo",
        "[[object]]\nnext",
        "a\n  [b]",
        "a\n\t# c",
        "# first\nb",
        "a\nb",
    ];
    let mut tree = SourceTree::new();
    tree.begin_head();
    tree.push_text("format", "t3dd.scene.v1");
    tree.end_head();
    for (rank, notes) in texts.iter().enumerate() {
        tree.begin_object(StableId::from_parts(1, u64::try_from(rank)? + 1));
        tree.push_text("notes", notes);
        tree.end_object();
    }
    let written = written(&tree);
    // Only the last text, whose lines are safe, takes several lines.
    assert_eq!(written.matches("\"\"\"").count(), 2, "{written}");
    let read = tree_of(&written)?;
    let mut notes = Vec::new();
    for object in read.objects() {
        let keys = read.tables(object).first().ok_or("the keys")?;
        let entry = read.entry(keys, "notes").ok_or("the notes")?;
        notes.push(read.text(entry).ok_or("a text")?);
    }
    assert_eq!(notes, texts);
    assert_eq!(rewrite(&written)?, written);
    Ok(())
}

/// The golden files of every published version, under `tests/golden`, are what the writer
/// writes, in TOML 1.0.
#[test]
fn golden_files_are_writer_output() -> Outcome {
    let golden = common::golden("")?;
    assert!(
        golden.len() >= 2,
        "a golden scene and a golden save at least"
    );
    for (path, text) in golden {
        assert_eq!(rewrite(&text)?, text, "{}", path.display());
        if let Some(construct) = toml_1_1_construct(&text) {
            return Err(format!("{} holds {construct}", path.display()).into());
        }
    }
    Ok(())
}

#[test]
fn reserved_keys_round_trip_bytes() -> Outcome {
    let text = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"
sublayers = ["a", "b"]
up_axis = "z"
meters_per_unit = 0.01
source_units = "cm"
purpose = "ui_screen"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
instance_of = { document = "291f00000000beef-0000000000000001", time_offset = 48, time_scale = 0.5 }
load = "deferred"
"#;
    let tree = tree_of(text)?;
    assert_eq!(rewrite(text)?, text);
    let kept = said(tree.remarks(), codes::RESERVED_KEY_KEPT);
    assert_eq!(
        kept,
        vec![
            "sublayers",
            "up_axis",
            "meters_per_unit",
            "source_units",
            "purpose",
            "time_offset",
            "time_scale"
        ]
    );
    let deferred = tree
        .object(StableId::parse("1f2c4a1b7e3d5f60-000000000000002b")?)
        .ok_or("the object")?;
    assert_eq!(deferred.load(), LoadMode::Deferred);
    Ok(())
}

#[test]
fn a_key_at_the_start_of_a_file_is_said_where_it_starts() -> Outcome {
    let text = "sublayers = [\"a\"]\nformat = \"t3dd.scene.v1\"\n";
    let tree = tree_of(text)?;
    let spots: Vec<(u32, u32)> = tree
        .remarks()
        .of(codes::RESERVED_KEY_KEPT)
        .map(|remark| (remark.spot.line, remark.spot.column))
        .collect();
    assert_eq!(spots, vec![(1, 1)]);
    Ok(())
}

#[test]
fn an_unknown_load_is_said_and_kept() -> Outcome {
    let text = format!(
        "{HEAD}\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002b\"\nload = \"lazy\"\n"
    );
    let tree = tree_of(&text)?;
    let said = said_at(tree.remarks(), codes::VALUE_INVALID);
    assert_eq!(said, vec![("load", 5)]);
    let object = tree.objects().first().ok_or("the object")?;
    assert_eq!(object.load(), LoadMode::Eager);
    assert_eq!(rewrite(&text)?, text, "kept as written");
    Ok(())
}

#[test]
fn shards_are_a_power_of_two() -> Outcome {
    // A power of two from 2 to 65 536, as the setting of the count of shards.
    for refused in ["0", "1", "3", "-4", "131072", "\"4\""] {
        assert!(
            matches!(
                rewrite(&format!("{HEAD}shards = {refused}\n")),
                Err(SceneError::ParseFailed(_, ParseProblem::Grammar(_)))
            ),
            "{refused}"
        );
    }
    for read in ["2", "4", "65536"] {
        let text = format!("{HEAD}shards = {read}\n");
        assert_eq!(rewrite(&text)?, text);
    }
    // The writer refuses as much: nothing written.
    let tree = tree_of(&shuffled_hierarchy())?;
    let mut writer = TreeWriter::new();
    for count in [0, 1, 3] {
        let mut outs = vec![String::new(); count];
        assert_eq!(
            writer.write_shards(&tree, &mut outs),
            Err(SceneError::ValueUnwritable(Unwritable::ShardCount)),
            "{count}"
        );
        assert!(outs.iter().all(String::is_empty));
    }
    Ok(())
}

#[test]
fn thumbnail_key_round_trips() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nthumbnail = \"5d0c11aa22bb33cc5d0c11aa22bb33cc\"\n";
    assert_eq!(rewrite(text)?, text);
    let tree = tree_of(text)?;
    assert_eq!(
        tree.head_text("thumbnail"),
        Some("5d0c11aa22bb33cc5d0c11aa22bb33cc")
    );
    assert_eq!(tree.remarks().of(codes::RESERVED_KEY_KEPT).count(), 1);
    Ok(())
}

#[test]
fn format_tables_in_another_form_are_refused() {
    let id = "\"1f2c4a1b7e3d5f60-000000000000002a\"";
    let cases = [
        "\n[include]\ndocument = \"77aa00bb11cc22dd-0000000000000003\"\n".to_owned(),
        "include = 3\n".to_owned(),
        "\n[override]\nfield = \"mass\"\n".to_owned(),
        "\n[removed]\ntarget = \"x\"\n".to_owned(),
        "\n[[variant]]\nname = \"a\"\n\n[variant.override]\nfield = \"x\"\n".to_owned(),
        "\n[[settings]]\nvalues = 1\n".to_owned(),
        format!("\n[object]\nid = {id}\n"),
        format!("\n[[object]]\nid = {id}\n\n[object.override]\nfield = \"x\"\n"),
        format!("\n[[object]]\nid = {id}\n\n[object.track]\nfield = \"x\"\n"),
    ];
    for case in cases {
        let read = rewrite(&format!("{HEAD}{case}"));
        assert!(
            matches!(
                read,
                Err(SceneError::ParseFailed(_, ParseProblem::Grammar(_)))
            ),
            "{case}: {read:?}"
        );
    }
}

#[test]
fn inline_forms_of_format_tables_are_read_as_tables() -> Outcome {
    let inline = "format = \"t3dd.scene.v1\"\nsettings = { values = { \"frame.sim.rate_hz\" = 60 } }\ninclude = [{ document = \"77aa00bb11cc22dd-0000000000000003\", path = \"scenes/terrain.scene.toml\" }]\nobject = [{ id = \"1f2c4a1b7e3d5f60-000000000000002a\", name = \"Crate\" }]\n";
    let expected = "format = \"t3dd.scene.v1\"\n\n[settings.values]\n\"frame.sim.rate_hz\" = 60\n\n[[include]]\ndocument = \"77aa00bb11cc22dd-0000000000000003\"\npath = \"scenes/terrain.scene.toml\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\nname = \"Crate\"\n";
    assert_eq!(rewrite(inline)?, expected);
    Ok(())
}

#[test]
fn dotted_keys_inside_an_inline_table_share_their_table() -> Outcome {
    let block =
        "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n\n[object.\"test.p@1\"]\n";
    let text = format!("{HEAD}{block}p = {{ a.x = 1, a.y = 2, b = 3 }}\n");
    let expected = format!("{HEAD}{block}p = {{ a = {{ x = 1, y = 2 }}, b = 3 }}\n");
    assert_eq!(rewrite(&text)?, expected);
    let twice = format!("{HEAD}{block}p = {{ a.x = 1, a = 2 }}\n");
    assert!(matches!(
        rewrite(&twice),
        Err(SceneError::ParseFailed(_, ParseProblem::Duplicate))
    ));
    Ok(())
}

/// A file with one track, its curve as given.
fn track_file(curve: &str) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n\n[[object.track]]\ncomponent = \"test.light@1\"\nfield = \"power\"\n{curve}"
    )
}

#[test]
fn unknown_curve_kind_kept() -> Outcome {
    let text = track_file(
        "\n[object.track.curve]\nkind = \"spline_x\"\nrate = \"60\"\nbefore = \"bounce\"\nkeys = [\n  { t = 0, v = 1.0, tension = 0.5 },\n]\n",
    );
    assert_eq!(rewrite(&text)?, text);
    let tree = tree_of(&text)?;
    let unknown = said(tree.remarks(), codes::CURVE_KIND_UNKNOWN);
    assert_eq!(unknown, vec!["spline_x", "bounce"]);
    Ok(())
}

#[test]
fn track_curve_written_as_subtable() -> Outcome {
    let text = track_file(
        "\n[object.track.curve]\nkind = \"bezier\"\nrate = \"24\"\nkeys = [\n  { t = 0, v = 0.0, handle_in = [0.0, 0.0], handle_out = [0.33, 0.1] },\n  { t = 48, v = 1.0, handle_in = [0.66, -0.1], handle_out = [1.0, 0.0] },\n]\n",
    );
    let written = rewrite(&text)?;
    assert_eq!(written, text);
    assert!(written.contains("\n[object.track.curve]\n"));
    assert!(!written.contains("curve = {"));
    let tree = tree_of(&written)?;
    let object = tree
        .object(StableId::parse("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the object")?;
    let kinds: Vec<TableKind> = tree
        .tables(object)
        .iter()
        .map(|table| table.kind())
        .collect();
    assert_eq!(
        kinds,
        vec![TableKind::ObjectKeys, TableKind::Track, TableKind::Curve]
    );
    Ok(())
}

#[test]
fn two_tracks_of_the_same_target_keep_their_curves() -> Outcome {
    let curve = |kind: &str| {
        format!(
            "\n[object.track.curve]\nkind = \"{kind}\"\nrate = \"24\"\nkeys = [\n  {{ t = 0, v = 1.0 }},\n]\n"
        )
    };
    let second = "\n[[object.track]]\ncomponent = \"test.light@1\"\nfield = \"power\"\n";
    let text = track_file(&format!("{}{second}{}", curve("step"), curve("linear")));
    assert_eq!(rewrite(&text)?, text);
    Ok(())
}

#[test]
fn track_curve_inline_read() -> Outcome {
    let inline = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n\n[[object.track]]\ncomponent = \"test.light@1\"\nfield = \"power\"\ncurve = { kind = \"linear\", rate = \"30000/1001\", keys = [{ t = 0, v = 0.0 }, { t = 1001, v = 1.0 }] }\n";
    let expected = track_file(
        "\n[object.track.curve]\nkind = \"linear\"\nrate = \"30000/1001\"\nkeys = [\n  { t = 0, v = 0.0 },\n  { t = 1001, v = 1.0 },\n]\n",
    );
    assert_eq!(rewrite(inline)?, expected);
    Ok(())
}

#[test]
fn track_keys_round_trip_bits() -> Outcome {
    // Ticks over 24 hours at the rates a track meets, one curve each, the times rising;
    // values of 32 and 64 bits.
    let day_seconds: u64 = 24 * 60 * 60;
    let rates: [(u32, u32); 5] = [
        (24, 1),
        (24_000, 1001),
        (60, 1),
        (48_000, 1),
        (1_000_000_000, 1),
    ];
    let mut draws = Draws::new(0xdead_beef_cafe_f00d);
    let mut text = String::from(
        "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n",
    );
    let mut expected = Vec::new();
    for (rank, (num, den)) in rates.into_iter().enumerate() {
        let rate = if den == 1 {
            num.to_string()
        } else {
            format!("{num}/{den}")
        };
        text.push_str(&format!(
            "\n[[object.track]]\ncomponent = \"test.light@1\"\nfield = \"power{rank}\"\n\n[object.track.curve]\nkind = \"linear\"\nrate = \"{rate}\"\nkeys = [\n"
        ));
        let last = day_seconds * u64::from(num) / u64::from(den);
        for step in 0..8 {
            let ticks = i64::try_from(last / 7 * step)?;
            let bits = draws.number();
            let single = f32::from_bits(u32::try_from(bits >> 41)? | 0x3f00_0000);
            let double = f64::from_bits(bits >> 2 | 0x3000_0000_0000_0000);
            // An `f32` as the writer of components writes it: its own shortest digits.
            text.push_str(&format!(
                "  {{ t = {ticks}, v = [{single:?}, {double:?}] }},\n"
            ));
            expected.push((ticks, single.to_bits(), double.to_bits()));
        }
        text.push_str("]\n");
    }
    let written = rewrite(&text)?;
    assert_eq!(rewrite(&written)?, written);
    let mut read = Vec::new();
    for line in written.lines().filter(|line| line.starts_with("  { t = ")) {
        let ticks: i64 = line
            .trim_start_matches("  { t = ")
            .split(',')
            .next()
            .ok_or("ticks")?
            .parse()?;
        let values = line
            .split("v = [")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .ok_or("values")?;
        let mut parts = values.split(", ");
        let single: f32 = parts.next().ok_or("single")?.parse()?;
        let double: f64 = parts.next().ok_or("double")?.parse()?;
        read.push((ticks, single.to_bits(), double.to_bits()));
    }
    assert_eq!(read, expected);
    Ok(())
}

#[test]
fn sound_track_event_curve_round_trips() -> Outcome {
    let text = track_file(
        "target = \"1f2c4a1b7e3d5f60-0000000000000031\"\n\n[object.track.curve]\nkind = \"event\"\nrate = \"48000\"\nkeys = [\n  { t = 0, v = { event = \"weapon.rifle.fire\" } },\n  { t = 24000, v = { event = \"weapon.rifle.reload\" } },\n]\n",
    )
    .replace("test.light@1", "audio.emitter@1")
    .replace("\"power\"", "\"event\"");
    assert_eq!(rewrite(&text)?, text);
    assert!(tree_of(&text)?.remarks().is_empty());
    let with_path = text.replace("weapon.rifle.reload", "sounds/rifle/reload.wav");
    let tree = tree_of(&with_path)?;
    let refused = said(tree.remarks(), codes::ASSET_PATH_REFUSED);
    assert_eq!(refused, vec!["sounds/rifle/reload.wav"]);
    assert_eq!(rewrite(&with_path)?, with_path, "refused, kept as it is");
    Ok(())
}

/// A delta of a cell, written against `base`.
fn cell_delta(base: &str) -> String {
    format!(
        r#"format = "t3dd.cell_delta.v1"
cell = "L3:12,-4,0"
base = "{base}"

[[override]]
target = "1f2c4a1b7e3d5f60-0000000000000040"
component = "test.placement@1"
field = "position"
value = [1.0, 2.0, 3.0]

[[removed]]
target = "1f2c4a1b7e3d5f60-0000000000000041"

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000050"
name = "Added"
"#
    )
}

#[test]
fn cell_delta_round_trips() -> Outcome {
    let base = ContentHash::of(b"the cooked cell");
    let mut hex = [0_u8; t3dd_collections::CONTENT_HASH_TEXT_BYTES];
    base.write_text(&mut hex);
    let text = cell_delta(core::str::from_utf8(&hex)?);
    assert_eq!(rewrite(&text)?, text);
    let mut tree = tree_of(&text)?;
    assert_eq!(
        tree.format().map(|format| format.class),
        Some(DocumentClass::CellDelta)
    );
    assert_eq!(tree.cell_key(), Some("L3:12,-4,0"));
    assert_eq!(tree.cell_base(), Some(CellFingerprint(base)));
    assert_eq!(
        tree.check_cell_base(CellFingerprint(base)),
        CellBase::Matches
    );
    let kinds: Vec<TableKind> = tree
        .head_tables()
        .iter()
        .map(|table| table.kind())
        .collect();
    assert_eq!(
        kinds,
        vec![TableKind::Head, TableKind::Override, TableKind::Removed]
    );
    Ok(())
}

#[test]
fn cell_delta_base_mismatch_kept() -> Outcome {
    let written_against = ContentHash::of(b"the cell before");
    let mut hex = [0_u8; t3dd_collections::CONTENT_HASH_TEXT_BYTES];
    written_against.write_text(&mut hex);
    let text = cell_delta(core::str::from_utf8(&hex)?);
    let mut tree = tree_of(&text)?;
    let now = CellFingerprint(ContentHash::of(b"the cell after"));
    assert_eq!(tree.check_cell_base(now), CellBase::Changed);
    assert_eq!(
        tree.check_cell_base(now),
        CellBase::Changed,
        "checked again"
    );
    let said: Vec<(&str, u32, u32)> = tree
        .remarks()
        .of(codes::CELL_DELTA_BASE_CHANGED)
        .map(|remark| {
            (
                tree.remarks().subject(remark),
                remark.spot.line,
                remark.spot.column,
            )
        })
        .collect();
    assert_eq!(said, vec![(core::str::from_utf8(&hex)?, 1, 1)], "said once");
    assert_eq!(written(&tree), text, "kept as it is, never applied");
    Ok(())
}

#[test]
fn variants_keep_their_overrides_sorted_after_them() -> Outcome {
    let shuffled = r#"format = "t3dd.scene.v1"

[[variant]]
name = "ruined"

[[variant.override]]
target = "291f00000000beef-0000000000000004"
component = "test.crate@2"
field = "mass"
value = 1.0

[[variant.override]]
target = "291f00000000beef-0000000000000003"
component = "test.crate@2"
field = "label"
value = "broken"

[[variant]]
name = "new"
"#;
    let expected = r#"format = "t3dd.scene.v1"

[[variant]]
name = "ruined"

[[variant.override]]
target = "291f00000000beef-0000000000000003"
component = "test.crate@2"
field = "label"
value = "broken"

[[variant.override]]
target = "291f00000000beef-0000000000000004"
component = "test.crate@2"
field = "mass"
value = 1.0

[[variant]]
name = "new"
"#;
    assert_eq!(rewrite(shuffled)?, expected);
    Ok(())
}

#[test]
fn merge_conflicts_end_the_file() -> Outcome {
    let text = r#"format = "t3dd.scene.v1"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"

[[merge_conflict]]
kind = "field"
object = "1f2c4a1b7e3d5f60-000000000000002a"
component = "test.crate@2"
field = "mass"
base = "1.0"
ours = "2.0"
theirs = "3.0"
"#;
    assert_eq!(rewrite(text)?, text);
    let tree = tree_of(text)?;
    let trailer = tree.trailer_tables();
    assert_eq!(trailer.len(), 1);
    assert_eq!(
        trailer.first().map(|table| table.kind()),
        Some(TableKind::Other { array: true })
    );
    let after = format!("{text}\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002b\"\n");
    assert!(
        matches!(
            rewrite(&after),
            Err(SceneError::ParseFailed(_, ParseProblem::Grammar(_)))
        ),
        "the objects come before the tables that end the file"
    );
    Ok(())
}

/// Objects out of the order of the hierarchy: children before parents, siblings out of
/// order, an orphan, a cycle of two.
fn shuffled_hierarchy() -> String {
    let object = |id: &str, parent: Option<&str>, order: &str| {
        let parent = parent.map_or(String::new(), |parent| {
            format!("parent = \"1f2c4a1b7e3d5f60-{parent}\"\n")
        });
        format!("\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{id}\"\n{parent}order = \"{order}\"\n")
    };
    let mut shuffled = String::from(HEAD);
    shuffled.push_str(&object("0000000000000005", Some("0000000000000002"), "b"));
    shuffled.push_str(&object("0000000000000004", Some("0000000000000002"), "a"));
    shuffled.push_str(&object("0000000000000002", None, "b"));
    shuffled.push_str(&object("0000000000000001", None, "a"));
    shuffled.push_str(&object("0000000000000003", Some("00000000000000ff"), "c"));
    shuffled.push_str(&object("0000000000000009", Some("0000000000000008"), "a"));
    shuffled.push_str(&object("0000000000000008", Some("0000000000000009"), "a"));
    shuffled.push_str(&object("000000000000000a", Some("0000000000000001"), "b"));
    shuffled.push_str(&object("000000000000000b", Some("0000000000000001"), "a"));
    shuffled
}

#[test]
fn objects_are_written_in_the_order_of_the_hierarchy() -> Outcome {
    let written = rewrite(&shuffled_hierarchy())?;
    let order: Vec<&str> = ids_in(&written)
        .into_iter()
        .map(|id| id.trim_start_matches("1f2c4a1b7e3d5f60-"))
        .collect();
    assert_eq!(
        order,
        vec![
            "0000000000000001",
            "000000000000000b",
            "000000000000000a",
            "0000000000000002",
            "0000000000000004",
            "0000000000000005",
            "0000000000000003",
            "0000000000000008",
            "0000000000000009",
        ]
    );
    Ok(())
}

#[test]
fn shards_hold_their_objects_only_in_the_same_order() -> Outcome {
    let tree = tree_of(&shuffled_hierarchy())?;
    let mut writer = TreeWriter::new();
    let mut whole = String::new();
    writer.write_objects(&tree, &mut whole);
    let whole_order = ids_in(&whole);
    let mut shards = vec![String::new(); 4];
    writer.write_shards(&tree, &mut shards)?;
    let mut all = Vec::new();
    for (shard, out) in shards.iter().enumerate() {
        let order = ids_in(out);
        let expected: Vec<&str> = whole_order
            .iter()
            .copied()
            .filter(|id| order.contains(id))
            .collect();
        assert_eq!(order, expected, "shard {shard}: the order of the whole");
        for text in order {
            let object = StableId::parse(text)?;
            assert_eq!(shard_of(object, 4), u32::try_from(shard)?);
            all.push(object);
        }
    }
    all.sort();
    let mut every: Vec<StableId> = tree.objects().iter().map(|object| object.id()).collect();
    every.sort();
    assert_eq!(all, every);
    Ok(())
}

/// The session part of the identities of the shelves and their crates.
const SHELF_SESSION: u64 = 0x1f2c_4a1b_7e3d_5f60;

/// The rank of the first shelf.
const SHELF_A: u64 = 0x01;

/// The rank of the second shelf: in another file than the first, among four.
const SHELF_B: u64 = 0x04;

/// The rank of the crate that is renamed and moved: in a file of neither shelf, among four.
const MOVED_CRATE: u64 = 0x0c;

/// Two shelves and their crates, as an author leaves them: the crate `MOVED_CRATE` named
/// `name` under the shelf `parent`, the first shelf under `shelf_a_parent` (`None`: a root).
fn shelves(name: &str, parent: u64, shelf_a_parent: Option<u64>) -> String {
    let object = |rank: u64, name: &str, parent: Option<u64>, order: &str| {
        let parent = parent.map_or(String::new(), |parent| {
            format!("parent = \"{SHELF_SESSION:016x}-{parent:016x}\"\n")
        });
        format!(
            "\n[[object]]\nid = \"{SHELF_SESSION:016x}-{rank:016x}\"\nname = \"{name}\"\n{parent}order = \"{order}\"\n\n[object.\"test.crate@2\"]\nmass = 1.0\n"
        )
    };
    let mut text = String::from(HEAD);
    text.push_str(&object(SHELF_A, "Shelf A", shelf_a_parent, "a0"));
    text.push_str(&object(SHELF_B, "Shelf B", None, "a1"));
    for rank in (SHELF_A + 1..MOVED_CRATE).filter(|&rank| rank != SHELF_B) {
        let shelf = if rank % 2 == 0 { SHELF_B } else { SHELF_A };
        let order = format!("a{rank}");
        text.push_str(&object(rank, &format!("Crate {rank}"), Some(shelf), &order));
    }
    text.push_str(&object(MOVED_CRATE, name, Some(parent), "z0"));
    text
}

#[test]
fn move_keeps_file() -> Outcome {
    /// The count of shards of the test.
    const SHARDS: usize = 4;
    let shards_of = |text: &str| -> Result<Vec<String>, SceneError> {
        let tree = tree_of(text)?;
        let mut shards = vec![String::new(); SHARDS];
        TreeWriter::new().write_shards(&tree, &mut shards)?;
        Ok(shards)
    };
    let holding = |shards: &[String], object: &str| {
        shards
            .iter()
            .position(|text| ids_in(text).contains(&object))
    };
    // Every object of a writing lies in the file its identity gives, and in no other.
    let placed_by_identity = |shards: &[String]| -> Outcome {
        let mut objects = 0;
        for (shard, text) in shards.iter().enumerate() {
            for object in ids_in(text) {
                assert_eq!(
                    usize::try_from(shard_of(StableId::parse(object)?, u32::try_from(SHARDS)?))?,
                    shard,
                    "{object}"
                );
                objects += 1;
            }
        }
        assert_eq!(objects, MOVED_CRATE, "each object once");
        Ok(())
    };
    // The identities prove the rule only if the two shelves lie in two files, and the crate in
    // a third: else a writer that puts a child in the file of its parent would pass.
    let count = u32::try_from(SHARDS)?;
    let shard = |rank: u64| shard_of(StableId::from_parts(SHELF_SESSION, rank), count);
    assert_ne!(shard(SHELF_A), shard(SHELF_B));
    assert_ne!(shard(MOVED_CRATE), shard(SHELF_A));
    assert_ne!(shard(MOVED_CRATE), shard(SHELF_B));
    let before = shards_of(&shelves("Crate", SHELF_A, None))?;
    placed_by_identity(&before)?;
    assert!(
        before.iter().filter(|text| !text.is_empty()).count() > 1,
        "the objects lie in several files"
    );
    // The crate renamed and moved to the other shelf: it stays in its file, and no other file
    // moves by a byte.
    let after = shards_of(&shelves("Spare crate", SHELF_B, None))?;
    placed_by_identity(&after)?;
    let moved = format!("{SHELF_SESSION:016x}-{MOVED_CRATE:016x}");
    let home = holding(&before, &moved).ok_or("the file of the crate")?;
    assert_eq!(u32::try_from(home)?, shard(MOVED_CRATE));
    assert_eq!(holding(&after, &moved), Some(home));
    for (shard, (old, new)) in before.iter().zip(&after).enumerate() {
        if shard != home {
            assert_eq!(old, new, "shard {shard}");
        }
    }
    assert!(
        after
            .get(home)
            .is_some_and(|text| text.contains("name = \"Spare crate\"")),
        "the change is in the file of the crate"
    );
    // A whole shelf moved under the other, its crates with it: every object keeps its file.
    let nested = shards_of(&shelves("Spare crate", SHELF_B, Some(SHELF_B)))?;
    placed_by_identity(&nested)?;
    for (shard, (old, new)) in before.iter().zip(&nested).enumerate() {
        let mut was = ids_in(old);
        let mut is = ids_in(new);
        was.sort_unstable();
        is.sort_unstable();
        assert_eq!(was, is, "shard {shard}");
    }
    Ok(())
}

#[test]
fn scan_types_reads_the_headers_of_blocks() -> Outcome {
    let text = format!(
        "{CANONICAL}\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002c\"\n\n[object.\"spatial.placement@2\"]\nposition = [0.0, 0.0, 0.0]\n\n[object.\"audio.emitter@1\"]\nevent = \"x\"\n"
    );
    let used = scan_types(text.as_bytes())?;
    let found: Vec<(&str, u32, u32)> = used.iter().collect();
    assert_eq!(
        found,
        vec![("audio.emitter", 1, 1), ("spatial.placement", 1, 2)]
    );
    assert!(used.contains("audio.emitter"));
    assert!(!used.contains("audio"));
    assert!(scan_types(b"format = \"t3dd.scene.v1\"\n[[object\n").is_err());
    Ok(())
}

#[test]
fn scan_types_sees_blocks_written_inline_or_dotted() -> Outcome {
    let text = format!(
        "{HEAD}\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n\"test.inline@3\" = {{ a = 1 }}\n\"test.dotted@2\".b = 2\nname = \"x\"\n\n[object.\"test.header@1\"]\nc = {{ \"test.not_a_block@9\" = 1 }}\n"
    );
    let used = scan_types(text.as_bytes())?;
    let found: Vec<(&str, u32, u32)> = used.iter().collect();
    assert_eq!(
        found,
        vec![
            ("test.dotted", 2, 2),
            ("test.header", 1, 1),
            ("test.inline", 3, 3)
        ]
    );
    assert!(used.contains("test.inline"));
    assert!(!used.contains("test.not_a_block"));
    Ok(())
}

#[test]
fn scan_types_sees_objects_written_inline_in_the_header() -> Outcome {
    let text = format!(
        "{HEAD}settings = {{ values = {{ \"test.not_a_block@7\" = 1 }} }}\nobject = [{{ id = \"1f2c4a1b7e3d5f60-000000000000002a\", \"test.head@4\" = {{ a = {{ \"test.inner@8\" = 1 }} }}, \"test.dotted@5\".x = 1 }}]\n"
    );
    let used = scan_types(text.as_bytes())?;
    let found: Vec<(&str, u32, u32)> = used.iter().collect();
    assert_eq!(found, vec![("test.dotted", 5, 5), ("test.head", 4, 4)]);
    Ok(())
}

#[test]
fn a_warm_reader_reads_again_without_allocating() -> Outcome {
    let mut reader = SyntaxReader::new();
    let mut tree = SourceTree::new();
    let mut writer = TreeWriter::new();
    let mut out = String::new();
    reader.read(CANONICAL, &mut tree)?;
    writer.write(&tree, &mut out);
    let mut result = Ok(());
    let counted = allocations_of!(|| {
        result = reader.read(CANONICAL, &mut tree);
        out.clear();
        writer.write(&tree, &mut out);
    });
    result?;
    assert_eq!(out, CANONICAL);
    assert_eq!(counted, 0);
    Ok(())
}

#[cfg(feature = "engine")]
mod meaning {
    //! The meaning: components read straight into their values, written back through the
    //! walk of the reflection.

    use t3dd_base::{AssetId, RawHandle, StableId};
    use t3dd_ecs::test_support::types_of;
    use t3dd_ecs::{Component, ComponentSet};
    use t3dd_math::WorldPosition;
    use t3dd_scene::format::syntax::{DocumentFormat, SourceTree, Table, TableKind, cut_blocks};
    use t3dd_scene::format::{
        ComponentWriter, EntityIds, KeptReason, NoEntities, ReadContext, ReadReport, RecordReader,
        SceneError, codes,
    };
    use t3dd_scene::migrate::MigrationRegistry;

    use super::common::types::{
        Crate, EffectInstance, Kind, Numbers, Path, Records, SECOND_OBJECT, Speed, one_object,
        read, types,
    };
    use super::{Outcome, said, written};

    /// A tree with the header of a scene and the object `id` open.
    fn open_tree(id: StableId) -> SourceTree {
        let mut tree = SourceTree::new();
        tree.begin_head();
        tree.push_text("format", "t3dd.scene.v1");
        tree.begin_object(id);
        tree
    }

    /// The first component block of the first object of `tree`.
    fn first_block(tree: &SourceTree) -> Result<&Table, &'static str> {
        let object = tree.objects().first().ok_or("the object")?;
        tree.tables(object)
            .iter()
            .find(|table| table.kind() == TableKind::Component)
            .ok_or("the block")
    }

    #[test]
    fn components_are_read_with_every_kind_of_field() -> Outcome {
        let text = one_object(
            "\n# The crate\n[object.\"test.crate@2\"] # its block\nlabel = \"Crate\"\nmass = 2.5 # kilograms\nkind = { capsule = { radius = 0.4, height = 1.8 } }\ntags = [\"a\", \"b\"]\n# Past the signed integers\ncount = \"18446744073709551615\"\nnote = \"fragile\"\n",
        );
        let (records, report) = read(&text)?;
        assert_eq!(records.objects.len(), 1);
        assert_eq!(records.ended, 1);
        assert_eq!(
            records.all::<Crate>(),
            vec![Crate {
                label: "Crate".to_owned(),
                mass: 2.5,
                kind: Kind::Capsule {
                    radius: 0.4,
                    height: 1.8
                },
                tags: vec!["a".to_owned(), "b".to_owned()],
                count: u64::MAX,
                target: None,
                note: Some("fragile".to_owned()),
            }]
        );
        assert!(records.kept.is_empty(), "{:?}", records.kept);
        assert_eq!(report.components, 1);
        let comments: Vec<(Option<&str>, bool, &str)> = records
            .comments
            .iter()
            .map(|(field, trailing, text)| (field.as_deref(), *trailing, text.as_str()))
            .collect();
        assert_eq!(
            comments,
            vec![
                (None, false, "# The crate"),
                (None, true, "# its block"),
                (Some("mass"), true, "# kilograms"),
                (Some("count"), false, "# Past the signed integers"),
            ]
        );
        Ok(())
    }

    #[test]
    fn texts_and_variants_without_data_are_written_as_toml_reads_them() -> Outcome {
        let source = Crate {
            label: "Crate \"A\"".to_owned(),
            kind: Kind::Dynamic,
            count: u64::MAX,
            note: Some("plain".to_owned()),
            ..Crate::default()
        };
        let mut tree = open_tree(StableId::from_parts(1, 2));
        ComponentWriter::new().write_component(&source, &NoEntities, &mut tree)?;
        tree.end_object();
        let block = first_block(&tree)?;
        let text_of = |key: &str| {
            tree.entry(block, key)
                .and_then(|entry| tree.text(entry))
                .map(str::to_owned)
        };
        assert_eq!(text_of("label").as_deref(), Some("Crate \"A\""));
        assert_eq!(text_of("kind").as_deref(), Some("dynamic"));
        assert_eq!(text_of("note").as_deref(), Some("plain"));
        assert_eq!(
            text_of("count").as_deref(),
            Some("18446744073709551615"),
            "a quoted number has its text"
        );
        let text = written(&tree);
        assert!(text.contains("\nkind = \"dynamic\"\n"), "{text}");
        let (records, _) = read(&text)?;
        assert_eq!(records.all::<Crate>(), vec![source]);
        Ok(())
    }

    /// Finite values here; an infinity in a field of a component is kept as well, read and
    /// written again (`infinities_in_a_component_round_trip` in the tests of the document), and
    /// the syntax keeps it too (`floats_of_64_bits_round_trip_to_the_bit`).
    #[test]
    fn floats_of_32_and_64_bits_round_trip_to_the_bit() -> Outcome {
        let values = [
            (-0.0_f32, -0.0_f64),
            (f32::from_bits(1), f64::from_bits(1)),
            (f32::MIN_POSITIVE, f64::MIN_POSITIVE),
            (f32::MAX, f64::MAX),
            (f32::MIN, f64::MIN),
            (0.1, 0.1),
            // The last bit of the mantissa, past what an integer of the float holds.
            (
                f32::from_bits(0x4b80_0001),
                f64::from_bits(0x4340_0000_0000_0001),
            ),
        ];
        for (single, double) in values {
            let numbers = Numbers {
                single,
                double,
                big: u64::MAX,
                small: i64::MIN,
            };
            let mut tree = open_tree(StableId::from_parts(1, 2));
            ComponentWriter::new().write_component(&numbers, &NoEntities, &mut tree)?;
            tree.end_object();
            let text = written(&tree);
            let (records, _) = read(&text)?;
            let read = records.all::<Numbers>();
            let read = read.first().ok_or("the numbers")?;
            assert_eq!(read.single.to_bits(), single.to_bits(), "{text}");
            assert_eq!(read.double.to_bits(), double.to_bits(), "{text}");
            assert_eq!((read.big, read.small), (u64::MAX, i64::MIN));
        }
        Ok(())
    }

    #[test]
    fn lists_of_positions_and_empty_wrapped_values_are_written() -> Outcome {
        let points = vec![
            WorldPosition::from_array([1.0, 2.0, 3.0]),
            WorldPosition::from_array([4.5, -5.0, 6.25]),
        ];
        for speed in [Speed(Some(2.5)), Speed(None)] {
            let path = Path {
                speed: speed.clone(),
                points: points.clone(),
            };
            let mut tree = open_tree(StableId::from_parts(1, 3));
            ComponentWriter::new().write_component(&path, &NoEntities, &mut tree)?;
            tree.end_object();
            let text = written(&tree);
            assert_eq!(
                super::rewrite(&text)?,
                text,
                "the writer of components and that of the tree agree"
            );
            assert_eq!(text.contains("speed"), speed.0.is_some(), "{text}");
            let (records, _) = read(&text)?;
            assert_eq!(records.all::<Path>(), vec![path]);
        }
        Ok(())
    }

    #[test]
    fn blocks_the_code_does_not_know_are_kept_byte_for_byte() -> Outcome {
        let absent = "[object.\"audio.emitter@1\"]\nevent   =   'weapon.fire'  # odd spacing kept\nloop = true";
        let retired = "# retired\n[object.\"test.heater@1\"]\nglow = 0.5";
        let text = one_object(&format!(
            "\n{absent}\n\n{retired}\n\n[object.\"test.crate@2\"]\nlabel = \"x\"\ncolor = {{ r = 1, g = 0 }}\n"
        ));
        let (records, report) = read(&text)?;
        let kept: Vec<(KeptReason, &str, &str)> = records
            .kept
            .iter()
            .map(|(reason, name, text)| (*reason, name.as_str(), text.as_str()))
            .collect();
        assert_eq!(
            kept,
            vec![
                (KeptReason::ModuleAbsent, "audio.emitter", absent),
                (KeptReason::TypeRetired, "test.heater", retired),
            ]
        );
        assert_eq!(
            records.unknown,
            vec![(
                "#".to_owned(),
                "color".to_owned(),
                "{ r = 1, g = 0 }".to_owned()
            )]
        );
        assert_eq!(report.remarks.of(codes::MODULE_MISSING).count(), 1);
        assert_eq!(report.remarks.of(codes::TYPE_RETIRED).count(), 1);
        assert_eq!(report.remarks.of(codes::FIELD_UNKNOWN).count(), 1);
        assert_eq!(records.all::<Crate>().len(), 1);
        Ok(())
    }

    #[test]
    fn a_kept_block_stops_before_the_comments_that_end_the_file() -> Outcome {
        let newer = "[object.\"test.crate@3\"]\nlabel = \"from a newer engine\"";
        let text = one_object(&format!("\n{newer}\n\n# The end of the file\n"));
        let (records, _) = read(&text)?;
        assert_eq!(
            records.kept,
            vec![(
                KeptReason::TooNew,
                "test.crate".to_owned(),
                newer.to_owned()
            )]
        );
        Ok(())
    }

    #[test]
    fn objects_written_inline_in_the_header_are_read_as_records() -> Outcome {
        let invalid = "{ id = \"not an identity\", \"test.crate@2\" = { label = \"kept\" } }";
        let text = format!(
            "{}object = [{{ id = \"1f2c4a1b7e3d5f60-000000000000002c\", name = \"Inline\", \"test.crate@2\" = {{ label = \"inline\" }} }}, {invalid}]\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002b\"\n\n[object.\"test.crate@2\"]\nlabel = \"in a block\"\n",
            super::HEAD
        );
        let (records, report) = read(&text)?;
        let names: Vec<Option<&str>> = records
            .objects
            .iter()
            .map(|(_, name)| name.as_deref())
            .collect();
        assert_eq!(names, vec![Some("Inline"), None]);
        assert_eq!(records.ended, 2);
        let labels: Vec<String> = records
            .all::<Crate>()
            .into_iter()
            .map(|found| found.label)
            .collect();
        assert_eq!(labels, vec!["inline".to_owned(), "in a block".to_owned()]);
        // Kept as a block of its own, in canonical text: written back after the objects of
        // the file, it stays TOML the file reads.
        let kept =
            "[[object]]\nid = \"not an identity\"\n\n[object.\"test.crate@2\"]\nlabel = \"kept\"";
        assert_eq!(
            records.kept,
            vec![(KeptReason::ParseFailed, String::new(), kept.to_owned())]
        );
        assert_eq!(report.objects, 2);
        Ok(())
    }

    #[test]
    fn comments_of_a_sub_table_go_to_its_field() -> Outcome {
        let text = one_object(
            "\n[object.\"test.crate@2\"]\nlabel = \"x\"\n\n# the kind\n[object.\"test.crate@2\".kind]\ncapsule = { radius = 0.4, height = 1.8 } # a capsule\n",
        );
        let (records, _) = read(&text)?;
        assert_eq!(records.all::<Crate>().len(), 1);
        assert_eq!(
            records.comments,
            vec![
                (Some("kind".to_owned()), false, "# the kind".to_owned()),
                (Some("kind".to_owned()), true, "# a capsule".to_owned()),
            ]
        );
        Ok(())
    }

    #[test]
    fn comments_inside_an_unknown_field_are_kept_on_both_readings() -> Outcome {
        let value = "[\n  1, # one\n  # before two\n  2,\n]";
        // Read directly, then through the tree.
        for extra in ["", SECOND_OBJECT] {
            let text = one_object(&format!(
                "\n[object.\"test.crate@2\"]\nlabel = \"x\"\ncolor = {value}\n{extra}"
            ));
            let (records, _) = read(&text)?;
            assert_eq!(
                records.unknown,
                vec![("#".to_owned(), "color".to_owned(), value.to_owned())],
                "{extra}"
            );
        }
        Ok(())
    }

    #[test]
    fn comments_around_a_list_of_tables_of_a_component_go_to_its_field() -> Outcome {
        let text = one_object(
            "\n[object.\"test.crate@2\"]\nlabel = \"x\"\n\n# the first item\n[[object.\"test.crate@2\".items]]\nname = \"a\" # its name\n",
        );
        let (records, _) = read(&text)?;
        assert_eq!(records.all::<Crate>().len(), 1);
        assert_eq!(
            records.comments,
            vec![
                (
                    Some("items".to_owned()),
                    false,
                    "# the first item".to_owned()
                ),
                (Some("items".to_owned()), true, "# its name".to_owned()),
            ]
        );
        Ok(())
    }

    #[test]
    fn an_unknown_table_written_apart_is_given_in_canonical_text() -> Outcome {
        // A table opened by its own header, read through the tree.
        let text = one_object(
            "\n[object.\"test.crate@2\"]\nlabel = \"x\"\n\n[object.\"test.crate@2\".color]\nr = 1\n",
        );
        let (records, _) = read(&text)?;
        assert_eq!(
            records.unknown,
            vec![("#".to_owned(), "color".to_owned(), "{ r = 1 }".to_owned())]
        );
        Ok(())
    }

    #[test]
    fn an_unknown_table_of_dotted_keys_is_given_in_canonical_text() -> Outcome {
        // A table made of dotted keys inside an inline table.
        let text = one_object(
            "\n[object.\"test.crate@2\"]\nlabel = \"x\"\nkind = { capsule = { radius = 0.4, height = 1.8, extra.a = 1 } }\n",
        );
        let (records, _) = read(&text)?;
        assert_eq!(
            records.unknown,
            vec![(
                "#2/2".to_owned(),
                "extra".to_owned(),
                "{ a = 1 }".to_owned()
            )]
        );
        Ok(())
    }

    #[test]
    fn a_comment_before_the_first_object_kept_inline_is_said() -> Outcome {
        let text = format!(
            "{}object = [\n  # about the object\n  {{ id = \"not an identity\" }},\n]\n",
            super::HEAD
        );
        let (records, report) = read(&text)?;
        assert_eq!(records.kept.len(), 1);
        assert_eq!(report.remarks.of(codes::PARSE_FAILED).count(), 2);
        Ok(())
    }

    #[test]
    fn an_object_kept_inline_whose_comments_cannot_follow_says_so() -> Outcome {
        let text = format!(
            "{}object = [\n  {{ id = \"not an identity\", \"test.crate@2\" = {{ label = \"kept\" }} }}, # kept, not this\n]\n",
            super::HEAD
        );
        let (records, report) = read(&text)?;
        assert_eq!(records.kept.len(), 1);
        let said = said(&report.remarks, codes::PARSE_FAILED);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said.iter().any(|subject| subject.contains("comment")),
            "{said:?}"
        );
        // Without a comment, the object kept says nothing more.
        let quiet = text.replace(" # kept, not this", "");
        let (_, report) = read(&quiet)?;
        assert_eq!(report.remarks.of(codes::PARSE_FAILED).count(), 1);
        Ok(())
    }

    #[test]
    fn an_unknown_key_keeps_its_name_whatever_it_starts_with() -> Outcome {
        // Read directly, then through the tree.
        for extra in ["", SECOND_OBJECT] {
            let text = one_object(&format!(
                "\n[object.\"test.crate@2\"]\nlabel = \"x\"\n\"\\u0000x\" = 1\n{extra}"
            ));
            let (records, _) = read(&text)?;
            assert_eq!(
                records.unknown,
                vec![("#".to_owned(), "\u{0}x".to_owned(), "1".to_owned())],
                "{extra}"
            );
        }
        Ok(())
    }

    #[test]
    fn an_object_with_an_invalid_head_is_kept_whole() -> Outcome {
        let invalid =
            "[[object]]\nid = \"not an identity\"\n\n[object.\"test.crate@2\"]\nlabel = \"kept\"";
        let text = format!(
            "{}\n{invalid}\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002b\"\n\n[object.\"test.crate@2\"]\nlabel = \"read\"\n",
            super::HEAD
        );
        let (records, report) = read(&text)?;
        assert_eq!(
            records.kept,
            vec![(KeptReason::ParseFailed, String::new(), invalid.to_owned())]
        );
        let labels: Vec<String> = records
            .all::<Crate>()
            .into_iter()
            .map(|found| found.label)
            .collect();
        assert_eq!(labels, vec!["read".to_owned()]);
        assert_eq!(records.objects.len(), 1);
        assert_eq!(report.remarks.of(codes::PARSE_FAILED).count(), 1);
        Ok(())
    }

    #[test]
    fn an_invalid_value_keeps_its_block_and_says_where() -> Outcome {
        let block = "[object.\"test.crate@2\"]\nlabel = \"x\"\nmass = \"heavy\"";
        let text = one_object(&format!("\n{block}\n"));
        let (records, report) = read(&text)?;
        assert!(records.all::<Crate>().is_empty());
        assert_eq!(records.kept.len(), 1);
        assert_eq!(
            records.kept.first().map(|kept| kept.2.as_str()),
            Some(block)
        );
        let invalid: Vec<_> = report.remarks.of(codes::VALUE_INVALID).collect();
        assert_eq!(invalid.len(), 1);
        let spot = invalid.first().ok_or("the remark")?.spot;
        assert_eq!((spot.line, spot.column), (8, 8));
        assert!(
            report
                .remarks
                .subject(invalid.first().ok_or("the remark")?)
                .contains("mass")
        );
        Ok(())
    }

    #[test]
    fn a_type_without_a_starting_value_is_said_on_every_path() -> Outcome {
        // Read directly, then through the tree (a block of two objects).
        for extra in ["", SECOND_OBJECT] {
            let text = one_object(&format!("\n[object.\"test.raw@1\"]\nlevel = 1.0\n{extra}"));
            let (records, report) = read(&text)?;
            let said = said(&report.remarks, codes::VALUE_INVALID);
            assert_eq!(said, vec!["a type without a starting value"], "{extra}");
            let reasons: Vec<KeptReason> = records.kept.iter().map(|kept| kept.0).collect();
            assert_eq!(reasons, vec![KeptReason::ValueInvalid]);
        }
        Ok(())
    }

    #[test]
    fn absent_fields_are_filled_and_said() -> Outcome {
        let text = one_object("\n[object.\"test.crate@2\"]\nlabel = \"x\"\n");
        let (records, report) = read(&text)?;
        assert_eq!(records.filled, vec!["mass", "kind", "tags", "count"]);
        assert_eq!(report.filled.len(), 4);
        Ok(())
    }

    #[test]
    fn a_block_read_alone_equals_the_block_read_in_the_file() -> Outcome {
        let types = types()?;
        let text = super::CANONICAL.replace("spatial.placement@1", "test.crate@2")
            .replace("position = [12.5, 0.0, -3.25] # metres\nrotation = [0.0, 0.0, 0.0, 1.0]\nscale = [1.0, 1.0, 1.0]", "label = \"Crate\"\nmass = 3.0");
        let migrations = MigrationRegistry::new();
        let mut blocks = t3dd_scene::format::syntax::Blocks::new();
        cut_blocks(&text, &mut blocks);
        let mut whole = Records::default();
        let mut entities = NoEntities;
        let mut context = ReadContext {
            types: &types,
            migrations: &migrations,
            entities: &mut entities,
        };
        let mut reader = RecordReader::new();
        let mut report = ReadReport::new();
        reader.read(&text, &mut context, &mut whole, &mut report)?;
        let whole_crates = whole.all::<Crate>();
        assert!(!whole_crates.is_empty());
        let format = DocumentFormat::current(t3dd_scene::format::syntax::DocumentClass::Scene);
        let mut crates_alone = 0;
        for block in &blocks.objects {
            let mut alone = Records::default();
            let piece = text.get(block.clone()).ok_or("the block")?;
            let whole_piece = 0..piece.len();
            reader.read_objects(
                piece,
                core::slice::from_ref(&whole_piece),
                format,
                &mut context,
                &mut alone,
                &mut report,
            )?;
            let (id, _) = alone.objects.first().ok_or("one object")?;
            let at = whole
                .objects
                .iter()
                .position(|(whole_id, _)| whole_id == id)
                .ok_or("in the file")?;
            assert_eq!(alone.objects.first(), whole.objects.get(at));
            for read in alone.all::<Crate>() {
                assert!(whole_crates.contains(&read), "{read:?}");
                crates_alone += 1;
            }
        }
        assert_eq!(crates_alone, whole_crates.len());
        Ok(())
    }

    #[test]
    fn effect_instance_round_trips_seed() -> Outcome {
        let block = "[object.\"effects.instance@1\"]\neffect = \"5d0c11aa22bb33cc5d0c11aa22bb33cc\"\nseed = 9007199254740993\nspawn_step = 1200\n";
        let text = one_object(&format!("\n{block}"));
        let (records, _) = read(&text)?;
        let effects = records.all::<EffectInstance>();
        let effect = effects.first().ok_or("the effect")?;
        assert_eq!(effect.seed, 9_007_199_254_740_993);
        assert_eq!(effect.spawn_step, 1200);
        assert_eq!(
            effect.effect,
            AssetId::from_bits(0x5d0c_11aa_22bb_33cc_5d0c_11aa_22bb_33cc)
        );
        // Written again: the seed, the type and the step of birth, and no other state.
        let mut with_particles = effect.clone();
        with_particles.particles = 5000;
        let mut tree = open_tree(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2a));
        ComponentWriter::new().write_component(&with_particles, &NoEntities, &mut tree)?;
        tree.end_object();
        assert_eq!(written(&tree), text);
        Ok(())
    }

    /// The handles of two objects of a document.
    struct TwoObjects {
        ids: [StableId; 2],
        handles: [RawHandle; 2],
    }

    impl EntityIds for TwoObjects {
        fn handle_of(&mut self, id: StableId) -> Option<RawHandle> {
            self.ids
                .iter()
                .position(|found| *found == id)
                .and_then(|at| self.handles.get(at).copied())
        }

        fn id_of(&self, handle: RawHandle) -> Option<StableId> {
            self.handles
                .iter()
                .position(|found| *found == handle)
                .and_then(|at| self.ids.get(at).copied())
        }
    }

    #[test]
    fn references_to_entities_are_written_as_identities() -> Outcome {
        let types = types()?;
        let first = core::num::NonZeroU32::new(3).ok_or("generation")?;
        let mut entities = TwoObjects {
            ids: [StableId::from_parts(1, 1), StableId::from_parts(1, 2)],
            handles: [RawHandle::new(10, first), RawHandle::new(11, first)],
        };
        let text = one_object(
            "\n[object.\"test.crate@2\"]\nlabel = \"x\"\ntarget = \"0000000000000001-0000000000000002\"\n",
        );
        let migrations = MigrationRegistry::new();
        let mut context = ReadContext {
            types: &types,
            migrations: &migrations,
            entities: &mut entities,
        };
        let mut records = Records::default();
        let mut report = ReadReport::new();
        RecordReader::new().read(&text, &mut context, &mut records, &mut report)?;
        let crates = records.all::<Crate>();
        let read = crates.first().ok_or("the crate")?;
        assert_eq!(read.target, Some(RawHandle::new(11, first)));
        let mut tree = open_tree(StableId::from_parts(1, 9));
        ComponentWriter::new().write_component(read, &entities, &mut tree)?;
        // A refusal inside the open object leaves the tree as it was.
        let before = tree.objects().to_vec();
        let mut outside = read.clone();
        outside.target = Some(RawHandle::new(99, first));
        let refused = ComponentWriter::new().write_component(&outside, &entities, &mut tree);
        assert!(matches!(refused, Err(SceneError::ValueUnwritable(_))));
        assert_eq!(tree.objects(), before.as_slice());
        tree.end_object();
        let block = first_block(&tree)?;
        let target = tree.entry(block, "target").ok_or("the target")?;
        assert_eq!(tree.text(target), Some("0000000000000001-0000000000000002"));
        let mut expected = open_tree(StableId::from_parts(1, 9));
        ComponentWriter::new().write_component(read, &entities, &mut expected)?;
        expected.end_object();
        let out = written(&tree);
        assert_eq!(out, written(&expected), "nothing of the refused block");
        assert!(
            out.contains("target = \"0000000000000001-0000000000000002\""),
            "{out}"
        );
        Ok(())
    }

    /// The crate, alone in its module.
    static CRATES: ComponentSet = ComponentSet {
        module: "test",
        components: &[Crate::DECL],
    };

    /// The effect, alone in its module.
    static EFFECTS: ComponentSet = ComponentSet {
        module: "effects",
        components: &[EffectInstance::DECL],
    };

    /// A reader kept from one freeze of the types to another, where the crate and the effect
    /// exchange their ranks, reads the same records under each: the values it keeps by rank
    /// of type are those of the freeze it reads with (`005-projection-chargement-et-enregistrement.md` A23.1).
    #[test]
    fn a_kept_reader_reads_the_same_records_under_two_freezes() -> Outcome {
        let crates_first = types_of(&[&CRATES, &EFFECTS])?;
        let effects_first = types_of(&[&EFFECTS, &CRATES])?;
        assert_eq!(
            crates_first.key_of::<Crate>(),
            effects_first.key_of::<EffectInstance>(),
            "the ranks exchanged"
        );
        let text = one_object(
            "\n[object.\"test.crate@2\"]\nlabel = \"Crate\"\nmass = 2.5\n\n[object.\"effects.instance@1\"]\neffect = \"5d0c11aa22bb33cc5d0c11aa22bb33cc\"\nseed = 7\nspawn_step = 3\n",
        );
        let crate_read = Crate {
            label: "Crate".to_owned(),
            mass: 2.5,
            ..Crate::default()
        };
        let effect_read = EffectInstance {
            effect: AssetId::from_bits(0x5d0c_11aa_22bb_33cc_5d0c_11aa_22bb_33cc),
            seed: 7,
            spawn_step: 3,
            particles: 0,
        };
        let migrations = MigrationRegistry::new();
        let mut reader = RecordReader::new();
        for types in [&crates_first, &effects_first, &crates_first] {
            let mut entities = NoEntities;
            let mut context = ReadContext {
                types,
                migrations: &migrations,
                entities: &mut entities,
            };
            let mut records = Records::default();
            let mut report = ReadReport::new();
            reader.read(&text, &mut context, &mut records, &mut report)?;
            assert!(
                records.kept.is_empty(),
                "no block refused: {:?}",
                records.kept
            );
            assert_eq!(records.all::<Crate>(), vec![crate_read.clone()]);
            assert_eq!(records.all::<EffectInstance>(), vec![effect_read.clone()]);
        }
        Ok(())
    }
}

/// An object of many kept blocks, of a module absent, is written again by a warm writer
/// without allocating: its blocks ordered in place.
#[cfg(feature = "engine")]
#[test]
fn many_kept_blocks_are_written_again_without_allocating() -> Outcome {
    let mut text =
        "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n"
            .to_owned();
    for rank in (0..400_u32).rev() {
        text.push_str(&format!(
            "\n[object.\"gone.thing{rank:03}@1\"]\nnote = {rank}\n"
        ));
    }
    let types = TypeRegistry::new().freeze()?;
    let (document, _) = open_document(&text, &types, &MigrationRegistry::new())?;
    let mut writer = DocumentWriter::new();
    let mut out = String::new();
    writer.write_text(&document, &mut out)?;
    let mut result = Ok(());
    let counted = allocations_of!(|| {
        out.clear();
        result = writer.write_text(&document, &mut out).map(drop);
    });
    result?;
    assert_eq!(counted, 0);
    Ok(())
}

/// A text a person forgot to close ends at the delimiter of the next one, as TOML has it: the
/// objects between are said, with the block at fault, and written back as they were.
#[cfg(feature = "engine")]
#[test]
fn objects_swallowed_by_a_text_never_closed_are_said_and_kept() -> Outcome {
    let object = |rank: u32, rest: &str| {
        format!("[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\n{rest}\n")
    };
    let swallowed = format!(
        "{}{}{}",
        object(1, "note = '''forgotten\n"),
        object(2, ""),
        object(3, "note = '''\nclosed\n'''\n"),
    );
    let text = format!("format = \"t3dd.scene.v1\"\n\n{swallowed}{}", object(4, ""));
    let types = TypeRegistry::new().freeze()?;
    let (document, report) = open_document(&text, &types, &MigrationRegistry::new())?;
    assert_eq!(document.slots().count(), 1, "the object after them is read");
    assert_eq!(report.kept, 1);
    assert!(!report.remarks.is_empty(), "the block is said");
    let mut written = String::new();
    DocumentWriter::new().write_text(&document, &mut written)?;
    assert!(written.contains(swallowed.trim_end()), "{written}");
    Ok(())
}

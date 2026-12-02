//! A guard over the sources of the window: no file outside the components (`widgets/`) draws
//! anything itself. Words, a glyph, a rule, a ground, a card, a field, a button, a list, a line:
//! each is drawn by its component, which every panel and window places.
//!
//! How it tells: it reads every source file under `src/` outside `widgets/`, but for the files
//! set aside below, each with its reason; it drops the lines of comments and the module of tests
//! at the end of a file, joins the rest without its spaces (a call cut over several lines is read
//! whole), and looks for the primitives of drawing: filling, blending or mixing pixels, writing
//! words, laying a glyph, the shapes of the components called from outside them. One is enough
//! to fail, with the file and the primitive.
//!
//! Its limits: it reads words, not meaning. A drawing through a name it does not know escapes it
//! (a new primitive must be added to its list); a call of one of these names that draws nothing
//! fails it, and is renamed.

use std::path::Path;

/// The files and folders under `src/` that draw by nature, each with its reason.
const ASIDE: [(&str, &str); 9] = [
    ("canvas.rs", "the canvas: the primitives themselves"),
    (
        "bands.rs",
        "the scene of the view drawn on several cores, a band of its rows to each",
    ),
    ("text.rs", "the text: it lays the letters"),
    ("text", "the text: its parts and tests"),
    ("font.rs", "the text without a font: it lays its dots"),
    ("icons.rs", "the glyphs: it draws each one"),
    (
        "space.rs",
        "the scene of the view: the world drawn in 3D, not an element of the interface",
    ),
    ("widgets.rs", "the root of the components and their look"),
    ("guard.rs", "this guard: it names the primitives"),
];

/// The primitives of drawing, as written without spaces.
const PRIMITIVES: [&str; 16] = [
    ".fill(",
    ".fill_rounded(",
    ".blend(",
    "mix(",
    "span_mut(",
    "row_mut(",
    "text.draw(",
    ".draw_within(",
    ".draw_right(",
    ".draw_fitted(",
    "text.icon(",
    "font::draw(",
    "paint::",
    "rounded(",
    "rail_tool(",
    "fnround(",
];

/// The source `source` as the guard reads it: without its comments and its module of tests,
/// without spaces.
fn read(source: &str) -> String {
    let body = source
        .find("#[cfg(test)]\nmod ")
        .map_or(source, |end| &source[..end]);
    body.lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
        .flat_map(|line| line.chars().filter(|one| !one.is_whitespace()))
        .collect()
}

/// The primitives `source` calls, outside its comments and its tests.
fn found(source: &str) -> Vec<&'static str> {
    let read = read(source);
    PRIMITIVES
        .iter()
        .copied()
        .filter(|primitive| read.contains(primitive))
        .collect()
}

/// Every source file under `folder`, its path from `src/` with `/`, outside `widgets/` and the
/// files set aside.
fn sources(folder: &Path, from: &str, out: &mut Vec<(String, std::path::PathBuf)>) {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => panic!("{}: {error}", folder.display()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let named = format!("{from}{name}");
        if named == "widgets" || ASIDE.iter().any(|(aside, _)| *aside == named) {
            continue;
        }
        if path.is_dir() {
            sources(&path, &format!("{named}/"), out);
        } else if name.ends_with(".rs") {
            out.push((named, path));
        }
    }
}

#[test]
fn no_file_outside_the_components_draws_anything_itself() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&folder, "", &mut files);
    assert!(files.len() > 10, "the sources are read: {files:?}");
    let mut drawn = Vec::new();
    for (name, path) in files {
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(error) => panic!("{}: {error}", path.display()),
        };
        for primitive in found(&source) {
            drawn.push(format!("{name}: {primitive}"));
        }
    }
    drawn.sort();
    assert!(
        drawn.is_empty(),
        "drawn by hand outside the components: place the component of widgets/ (or write the one \
         that is missing there): {drawn:?}"
    );
}

#[test]
fn the_guard_sees_a_drawing_cut_over_lines_and_not_a_comment_nor_a_test() {
    assert_eq!(
        found("paint\n    .canvas\n    .fill(x, y, w, h, ink);"),
        [".fill("]
    );
    assert_eq!(
        found("text.draw_within(canvas, at, style, ink, words, room, cut);"),
        [".draw_within("]
    );
    assert_eq!(
        found("paint.text.icon(canvas, icon, x, y, side, ink);"),
        ["text.icon("]
    );
    assert_eq!(
        found("// canvas.fill(0, 0, 1, 1, ink);"),
        Vec::<&str>::new()
    );
    assert_eq!(
        found("widgets::Rule::across(canvas, look, at, width);"),
        Vec::<&str>::new()
    );
    assert_eq!(
        found("fn a() {}\n#[cfg(test)]\nmod tests {\n    canvas.fill(0, 0, 1, 1, ink);\n}"),
        Vec::<&str>::new()
    );
}

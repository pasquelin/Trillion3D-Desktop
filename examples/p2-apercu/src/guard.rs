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
//!
//! A second guard reads every source under `src/`, the components too (but their tests), for a
//! component written twice, by the signs of its writing ([`ONCE`]): a second editing of a line of
//! text (an edit made, the caret of a text kept), a second filter of a list by the words typed
//! (letters compared in small letters), a second floating list (a surface framed whose lines are
//! laid by the file itself). It sees those signs only: a second list written with other words, a
//! search written without comparing small letters, a second component of another sort (a button,
//! a line) escape it.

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

/// A component written once: what it is, the signs of its writing as written without spaces (all
/// of them in one file is the component written there; several sets, any of them), and the one file
/// that writes it.
struct Once {
    what: &'static str,
    signs: &'static [&'static [&'static str]],
    home: &'static str,
}

/// The components a second writing of fails the second guard.
const ONCE: [Once; 4] = [
    Once {
        what: "the editing of a line of text",
        signs: &[&["Edit::with_capacity("]],
        home: "widgets/field.rs",
    },
    Once {
        what: "the caret and the selection of a text edited",
        signs: &[&["caret:usize", "anchor:usize"]],
        home: "widgets/edit.rs",
    },
    Once {
        what: "the filter of a list by the words typed",
        signs: &[&["char::to_lowercase"], &["to_lowercase().eq("]],
        home: "widgets/found.rs",
    },
    Once {
        what: "the floating list",
        signs: &[&["surface_frame(", "Rows{"], &["surface_frame(", ".seen()"]],
        home: "widgets/menu.rs",
    },
];

/// The files that write a component of [`ONCE`] a second time for now, each with its reason: each
/// is a debt, never a rule.
const SECOND: [(&str, &str, &str); 1] = [(
    "widgets/status.rs",
    "the floating list",
    "the flyout of the status bar: on the web its panel holds the rows of the journal, not the \
     lines of a menu; which list it lays is still to be decided",
)];

/// The components of [`ONCE`] the file `name`, read as `read`, writes outside their home.
fn written_again(name: &str, read: &str) -> Vec<&'static str> {
    ONCE.iter()
        .filter(|once| once.home != name)
        .filter(|once| {
            once.signs
                .iter()
                .any(|set| set.iter().all(|sign| read.contains(sign)))
        })
        .filter(|once| {
            !SECOND
                .iter()
                .any(|(file, what, _)| *file == name && *what == once.what)
        })
        .map(|once| once.what)
        .collect()
}

/// Every source file under `folder`, its path from `src/` with `/`, the files of tests left out.
fn every_source(folder: &Path, from: &str, out: &mut Vec<(String, std::path::PathBuf)>) {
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
        if path.is_dir() {
            every_source(&path, &format!("{named}/"), out);
        } else if name.ends_with(".rs")
            && !name.ends_with("tests.rs")
            && name != "test_kit.rs"
            && name != "guard.rs"
        {
            out.push((named, path));
        }
    }
}

#[test]
fn no_component_is_written_twice() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    every_source(&folder, "", &mut files);
    assert!(
        files.iter().any(|(name, _)| name == "widgets/menu.rs"),
        "the components are read: {files:?}"
    );
    let mut twice = Vec::new();
    for (name, path) in files {
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(error) => panic!("{}: {error}", path.display()),
        };
        for what in written_again(&name, &read(&source)) {
            twice.push(format!("{name}: {what}"));
        }
    }
    twice.sort();
    assert!(
        twice.is_empty(),
        "a component written a second time: place the one of widgets/ (or extend it with what it \
         lacks): {twice:?}"
    );
    // Each debt still holds: one paid is taken off the list.
    for (file, what, _) in SECOND {
        let path = folder.join(file);
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        let read = read(&source);
        let still = ONCE.iter().any(|once| {
            once.what == what
                && once
                    .signs
                    .iter()
                    .any(|set| set.iter().all(|sign| read.contains(sign)))
        });
        assert!(
            still,
            "{file} no longer writes {what}: take it off the debts"
        );
    }
}

#[test]
fn the_second_guard_sees_a_list_an_edit_and_a_filter_written_again() {
    let list = read("paint::surface_frame(canvas, look, frame);\nfor place in rows.seen() {}");
    assert_eq!(written_again("panels.rs", &list), ["the floating list"]);
    assert!(written_again("widgets/menu.rs", &list).is_empty());
    let edit = read("struct Line {\n    caret: usize,\n    anchor: usize,\n}");
    assert_eq!(
        written_again("widgets/tree.rs", &edit),
        ["the caret and the selection of a text edited"]
    );
    let made = read("let edit = Edit::with_capacity(64);");
    assert_eq!(
        written_again("config.rs", &made),
        ["the editing of a line of text"]
    );
    let filter = read("let same = |a: char, b: char| a.to_lowercase().eq(b.to_lowercase());");
    assert_eq!(
        written_again("panels.rs", &filter),
        ["the filter of a list by the words typed"]
    );
    // A list placed, a field placed, a search read through the filter: nothing.
    let placed = read("let found = widgets::holds(name, searched);\nmenu.draw_framed(canvas, at);");
    assert!(written_again("panels.rs", &placed).is_empty());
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

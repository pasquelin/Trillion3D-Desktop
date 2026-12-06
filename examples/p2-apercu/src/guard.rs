//! A guard over the sources of the window: no file of the editor draws anything itself, the
//! components (`t3dd_controls`) drawing for it. Words, a glyph, a rule, a ground, a card, a field,
//! a button, a list, a line: each is drawn by its component, which every panel and window places.
//!
//! How it tells: it reads every source file under `src/`, but for the files set aside below, each
//! with its reason; it drops the lines of comments and the module of tests
//! at the end of a file, joins the rest without its spaces (a call cut over several lines is read
//! whole), and looks for the primitives of drawing: filling, blending or mixing pixels, writing
//! words, laying a glyph, the shapes of the components called from outside them. One is enough
//! to fail, with the file and the primitive.
//!
//! Its limits: it reads words, not meaning. A drawing through a name it does not know escapes it
//! (a new primitive must be added to its list); a call of one of these names that draws nothing
//! fails it, and is renamed.
//!
//! A second guard reads every source under `src/` and those of the components (but their tests),
//! for a component written twice, by the signs of its writing ([`ONCE`]): a second editing of a line of
//! text (an edit made, the caret of a text kept), a second filter of a list by the words typed
//! (letters compared in small letters), a second floating list (a surface framed whose lines are
//! laid by the file itself). It sees those signs only: a second list written with other words, a
//! search written without comparing small letters, a second component of another sort (a button,
//! a line) escape it.
//!
//! A third guard reads the sources of every crate of the engine (but their tests and their
//! comments) for the sets of settings they declare (a structure marked `#[settings(…)]`, by the
//! stable name its `#[reflect(name = …)]` gives it), and fails, naming the set, when one is
//! neither in the list the editor inscribes (`engine_settings::inscribed`) nor left out with its
//! reason (`engine_settings::LEFT_OUT`): a set added to the engine shows in the editor, or is said
//! not to. A set whose stable name it cannot read fails it too, with its file.

use std::path::Path;

/// The files under `src/` that draw by nature, each with its reason.
const ASIDE: [(&str, &str); 3] = [
    (
        "bands.rs",
        "the scene of the view drawn on several cores, a band of its rows to each",
    ),
    (
        "space.rs",
        "the scene of the view: the world drawn in 3D, not an element of the interface",
    ),
    ("guard.rs", "this guard: it names the primitives"),
];

/// The sources of the components, beside those of the editor.
fn controls_sources() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/t3dd_controls/src")
}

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

/// The source `source` as the guard reads it: without its comments and its modules of tests
/// (wherever they lie, the code after them read too), without spaces.
fn read(source: &str) -> String {
    let mut body = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find("#[cfg(test)]\nmod ") {
        body.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = &rest[module_end(rest)..];
    }
    body.push_str(rest);
    body.lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
        .flat_map(|line| line.chars().filter(|one| !one.is_whitespace()))
        .collect()
}

/// The byte just past the module that starts `module`: past its semicolon (a module in a file of
/// its own), or past the brace that closes its first (the braces of its comments, its texts, its
/// raw texts and its characters in quotes not counted); its end when it is never closed.
fn module_end(module: &str) -> usize {
    // Every sign looked for is ASCII, which no byte of another character is: read by bytes.
    let bytes = module.as_bytes();
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(&one) = bytes.get(at) {
        at += 1;
        match one {
            // A comment is not code: passed to the end of its line.
            b'/' if bytes.get(at) == Some(&b'/') => {
                at = bytes[at..]
                    .iter()
                    .position(|sign| *sign == b'\n')
                    .map_or(bytes.len(), |end| at + end);
            }
            // A raw text (`r"…"`, `r#"…"#`) is not code: passed to its quote and as many `#`.
            b'r' => at += raw_text_end(&bytes[at..]).unwrap_or(0),
            // A text is not code: passed to its closing quote, each sign escaped passed over.
            b'"' => {
                while let Some(&inner) = bytes.get(at) {
                    at += if inner == b'\\' { 2 } else { 1 };
                    if inner == b'"' {
                        break;
                    }
                }
            }
            // A character in quotes (`'{'`, `'"'`, `'\''`) is not code: passed whole. A quote
            // that opens none (a lifetime) is passed alone.
            b'\'' => {
                let after = &module[at..];
                at += match after.as_bytes() {
                    // Past the sign escaped, to the quote that closes it.
                    [b'\\', _, rest @ ..] => rest
                        .iter()
                        .position(|sign| *sign == b'\'')
                        .map_or(0, |end| end + 3),
                    _ => after
                        .chars()
                        .next()
                        .filter(|first| after[first.len_utf8()..].starts_with('\''))
                        .map_or(0, |first| first.len_utf8() + 1),
                };
            }
            b';' if depth == 0 => return at,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }
    }
    module.len()
}

/// The bytes of the raw text that `after` (what follows an `r`) opens, its `#` and its quotes
/// counted; none when it opens none (or is never closed).
fn raw_text_end(after: &[u8]) -> Option<usize> {
    let hashes = after.iter().take_while(|sign| **sign == b'#').count();
    if after.get(hashes) != Some(&b'"') {
        return None;
    }
    let body = hashes + 1;
    let closing = after[body..]
        .windows(hashes + 1)
        .position(|end| end[0] == b'"' && end[1..].iter().all(|sign| *sign == b'#'))?;
    Some(body + closing + hashes + 1)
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

/// Every source file under `folder`, its path from `src/` with `/`, but the files and folders
/// `skip` leaves out (by that path).
fn sources(
    folder: &Path,
    from: &str,
    skip: fn(&str) -> bool,
    out: &mut Vec<(String, std::path::PathBuf)>,
) {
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
        if skip(&named) {
            continue;
        }
        if path.is_dir() {
            sources(&path, &format!("{named}/"), skip, out);
        } else if name.ends_with(".rs") {
            out.push((named, path));
        }
    }
}

#[test]
fn no_file_outside_the_components_draws_anything_itself() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    // But the files set aside.
    let set_aside = |named: &str| ASIDE.iter().any(|(aside, _)| *aside == named);
    sources(&folder, "", set_aside, &mut files);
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
        "drawn by hand outside the components: place the component of t3dd_controls (or ask for \
         the one that is missing there): {drawn:?}"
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
        signs: &[
            &["char::to_lowercase"],
            &["to_lowercase().eq("],
            // The words lowered into a room of their own (`room.extend(letter.to_lowercase());`),
            // to be looked for there.
            &["to_lowercase());"],
        ],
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
    "the flyout of the status bar: on the web it shows the lines of the journal, each its glyph \
     of level and its words (`Tagged`, as the panel of the journal draws them); its host does not \
     give it the level of a line yet",
)];

impl Once {
    /// Whether the source `read` (as [`read`] gives it) holds a set of its signs.
    fn written_in(&self, read: &str) -> bool {
        self.signs
            .iter()
            .any(|set| set.iter().all(|sign| read.contains(sign)))
    }
}

/// The components of [`ONCE`] the file `name`, read as `read`, writes outside their home.
fn written_again(name: &str, read: &str) -> Vec<&'static str> {
    ONCE.iter()
        .filter(|once| once.home != name && once.written_in(read))
        .filter(|once| {
            !SECOND
                .iter()
                .any(|(file, what, _)| *file == name && *what == once.what)
        })
        .map(|once| once.what)
        .collect()
}

#[test]
fn no_component_is_written_twice() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    // The files of tests left out, and this guard, which names the signs.
    let tests = |named: &str| {
        named.ends_with("tests.rs") || named.ends_with("test_kit.rs") || named == "guard.rs"
    };
    let controls = controls_sources();
    sources(&folder, "", tests, &mut files);
    sources(&controls, "", tests, &mut files);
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
        "a component written a second time: place the one of t3dd_controls (or ask for what it \
         lacks): {twice:?}"
    );
    // Each debt still holds: one paid is taken off the list.
    for (file, what, _) in SECOND {
        let path = controls.join(file);
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        let read = read(&source);
        let still = ONCE
            .iter()
            .any(|once| once.what == what && once.written_in(&read));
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
    // The filter the window of settings had: the words lowered into a room, then looked for.
    let lowered = read(
        "for letter in search.chars() {\n    self.query.extend(letter.to_lowercase());\n}\n\
         if row.words.contains(self.query.as_str()) {}",
    );
    assert_eq!(
        written_again("config.rs", &lowered),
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

#[test]
fn the_guard_reads_the_code_after_a_module_of_tests_in_the_middle_of_a_file() {
    // In the module of tests, each a brace or a quote the count must pass over, then a primitive
    // (`.draw_right(`) written nowhere else: it is never found, and what follows the module is.
    let source = "fn a() {}\n#[cfg(test)]\nmod tests {\n    let open = '{';\n    \
                  let words = \"}}\";\n    let quote = '\\'';\n    // a brace } and a quote \"\n    \
                  let raw = r#\"}\" } \"#;\n    fn b() { text.draw_right(canvas, at, words); }\n}\n\
                  fn c(canvas: &mut Canvas) {\n    canvas.fill(0, 0, 1, 1, ink);\n}\n\
                  #[cfg(test)]\nmod more;\nfn d() { text.icon(canvas, icon, x, y, side, ink); }";
    assert_eq!(found(source), [".fill(", "text.icon("]);
}

/// The stable names of the sets of settings `source` declares, read as [`read`] reads it (without
/// its comments, its tests nor its spaces): each `#[settings(domain…` with the name the
/// `#[reflect(name = "…")]` before it gives; `None` for a set whose name is not read there.
fn sets_declared(source: &str) -> Vec<Option<String>> {
    const SET: &str = "#[settings(domain=";
    const REFLECT: &str = "#[reflect(";
    const NAME: &str = "name=\"";
    let mut names = Vec::new();
    let mut past = 0;
    while let Some(at) = source[past..].find(SET).map(|at| past + at) {
        let before = &source[past..at];
        let name = before
            .rfind(REFLECT)
            .map(|reflect| &before[reflect + REFLECT.len()..])
            .and_then(|attribute| attribute.strip_prefix(NAME))
            .and_then(|named| named.split('"').next())
            .map(str::to_owned);
        names.push(name);
        past = at + SET.len();
    }
    names
}

#[test]
fn every_set_a_crate_of_the_engine_declares_is_inscribed_or_left_out() {
    let inscribed = match crate::engine_settings::inscribed() {
        Ok(inscribed) => inscribed,
        Err(message) => panic!("{message}"),
    };
    // The registry's own settings: its builder declares them itself, before any set inscribed.
    let own = t3dd_settings::RegistrySettings::DECL.type_name;
    let named = |name: &str| {
        name == own
            || inscribed.sets.iter().any(|(_, set)| set.type_name == name)
            || crate::engine_settings::LEFT_OUT
                .iter()
                .any(|(left, _)| *left == name)
    };
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates");
    let entries = match std::fs::read_dir(&crates) {
        Ok(entries) => entries,
        Err(error) => panic!("{}: {error}", crates.display()),
    };
    let tests = |named: &str| named.ends_with("tests.rs") || named.ends_with("tests");
    let mut declared = Vec::new();
    for entry in entries.flatten() {
        let folder = entry.path().join("src");
        // The derivations' own crates write the attributes they read, as texts.
        let derives = entry.file_name().to_string_lossy().ends_with("_macros");
        if derives || !folder.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        sources(&folder, "", tests, &mut files);
        for (name, path) in files {
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            for set in sets_declared(&read(&source)) {
                declared.push((
                    format!("{}/{name}", entry.file_name().to_string_lossy()),
                    set,
                ));
            }
        }
    }
    assert!(
        declared
            .iter()
            .any(|(_, set)| set.as_deref() == Some("gpu.settings")),
        "the sets of the crates are read: {declared:?}"
    );
    let missing: Vec<_> = declared
        .iter()
        .filter(|(_, set)| !set.as_deref().is_some_and(named))
        .collect();
    assert!(
        missing.is_empty(),
        "sets of the engine the editor neither inscribes nor leaves out with a reason \
         (engine_settings::inscribed, engine_settings::LEFT_OUT): {missing:?}"
    );
    // Each set left out is still declared: one inscribed since leaves the list.
    for (left, _) in crate::engine_settings::LEFT_OUT {
        let still = declared.iter().any(|(_, set)| set.as_deref() == Some(left));
        let inscribed = inscribed.sets.iter().any(|(_, set)| set.type_name == left);
        assert!(still && !inscribed, "{left} is left out for nothing");
    }
}

#[test]
fn the_third_guard_reads_the_name_of_a_set_and_not_one_in_a_comment_nor_a_test() {
    let source = "#[derive(Settings, Reflect)]\n#[reflect(\n    name = \"a.settings\",\n    version = 1,\n)]\n\
                  #[settings(domain = \"a\", group = none)]\npub struct A {}\n\
                  /// #[reflect(name = \"doc.settings\")]\n/// #[settings(domain = \"doc\")]\n\
                  #[derive(Settings)]\n#[settings(domain = \"b\", group = none)]\npub struct B {}\n\
                  #[cfg(test)]\nmod tests {\n    #[reflect(name = \"t.settings\")]\n    \
                  #[settings(domain = \"t\")]\n    struct T {}\n}\n";
    assert_eq!(
        sets_declared(&read(source)),
        [Some("a.settings".to_owned()), None]
    );
}

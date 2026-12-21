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

use crate::test_kit::text_of;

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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../t3dd_controls/src")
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
        .filter(|line| !t3dd_base::test_support::is_comment_line(line))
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

/// Every source file of the editor under `src/` and its text, its path from `src/` with `/`, but
/// the files and folders `aside` leaves out ([`sources`]); enough of them to be its sources.
#[track_caller]
fn read_sources(aside: fn(&str) -> bool) -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&folder, "", aside, &mut files);
    assert!(files.len() > 10, "the sources are read: {files:?}");
    files
        .into_iter()
        .map(|(name, path)| (name, text_of(&path)))
        .collect()
}

#[test]
fn no_file_outside_the_components_draws_anything_itself() {
    // But the files set aside.
    let set_aside = |named: &str| ASIDE.iter().any(|(aside, _)| *aside == named);
    let mut drawn = Vec::new();
    for (name, source) in read_sources(set_aside) {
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
        let source = text_of(&path);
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
        let source = text_of(&path);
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
/// its comments, its tests nor its spaces): each item one of whose attributes is `#[settings(…)]`
/// with an argument `domain`, wherever it lies among the others, with the name the argument
/// `name = "…"` of the `#[reflect(…)]` of the same item gives; `None` for a set whose name is not
/// read there.
fn sets_declared(source: &str) -> Vec<Option<String>> {
    let mut names = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find("#[") {
        // The attributes of one item: written one after another, nothing between them.
        let mut item = Vec::new();
        rest = &rest[at..];
        while let Some(inside) = rest.strip_prefix("#[") {
            let Some(end) = bracket_end(inside) else {
                rest = "";
                break;
            };
            item.push(&inside[..end]);
            rest = &inside[end + 1..];
        }
        let set = item
            .iter()
            .any(|attribute| argument(attribute, "settings", "domain").is_some());
        if set {
            let name = item
                .iter()
                .find_map(|attribute| argument(attribute, "reflect", "name"))
                .and_then(|value| value.strip_prefix('"')?.strip_suffix('"'))
                .map(str::to_owned);
            names.push(name);
        }
    }
    names
}

/// The sets of settings the source file at `path` declares ([`sets_declared`]); the reason, with
/// the file, when it cannot be read: a file not read is never taken for one that declares nothing.
fn sets_in(path: &Path) -> Result<Vec<Option<String>>, String> {
    std::fs::read_to_string(path)
        .map(|source| sets_declared(&read(&source)))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The byte of `inside` (what follows a `#[`) at the bracket that closes the attribute: the
/// brackets inside it and those of its texts passed over; none when it is never closed.
fn bracket_end(inside: &str) -> Option<usize> {
    let bytes = inside.as_bytes();
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(&one) = bytes.get(at) {
        match one {
            b'"' => at += text_end(&bytes[at + 1..]),
            b'[' => depth += 1,
            b']' if depth == 0 => return Some(at),
            b']' => depth -= 1,
            _ => {}
        }
        at += 1;
    }
    None
}

/// The bytes of the text a quote opened, `after` being what follows it, up to its closing quote
/// (each sign escaped passed over); all of `after` when it is never closed.
fn text_end(after: &[u8]) -> usize {
    let mut at = 0;
    while let Some(&one) = after.get(at) {
        match one {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    after.len()
}

/// The value of the argument `key` of the attribute `attribute` (the words inside its `#[…]`),
/// when that attribute is `head(…)`: among its arguments of the first level, wherever it lies; the
/// whole argument's after its `=`, empty for an argument with no value.
fn argument<'a>(attribute: &'a str, head: &str, key: &str) -> Option<&'a str> {
    let inner = attribute
        .strip_prefix(head)?
        .strip_prefix('(')?
        .strip_suffix(')')?;
    let bytes = inner.as_bytes();
    let (mut depth, mut from, mut at) = (0_usize, 0, 0);
    loop {
        let one = bytes.get(at).copied();
        match one {
            // The end of an argument of the first level: is it the one looked for?
            None | Some(b',') if depth == 0 => {
                let value = match inner[from..at].strip_prefix(key) {
                    Some("") => Some(""),
                    Some(after) => after.strip_prefix('='),
                    None => None,
                };
                if value.is_some() || one.is_none() {
                    return value;
                }
                from = at + 1;
            }
            None => return None,
            Some(b'"') => at += text_end(&bytes[at + 1..]),
            Some(b'(' | b'[') => depth += 1,
            Some(b')' | b']') => depth = depth.saturating_sub(1),
            Some(_) => {}
        }
        at += 1;
    }
}

#[test]
fn every_set_a_crate_of_the_engine_declares_is_inscribed_or_left_out() {
    let carried = match crate::engine_settings::linked_sets() {
        Ok(carried) => carried,
        Err(message) => panic!("{message}"),
    };
    // The registry's own settings: its builder declares them itself, before any set inscribed.
    let own = t3dd_settings::RegistrySettings::DECL.type_name;
    let named = |name: &str| {
        name == own
            || carried.iter().any(|set| set.type_name == name)
            || crate::engine_settings::LEFT_OUT
                .iter()
                .any(|(left, _)| *left == name)
    };
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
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
            let sets = match sets_in(&path) {
                Ok(sets) => sets,
                Err(message) => panic!("{message}"),
            };
            for set in sets {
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
        "sets of the engine the host of the editor neither carries nor leaves out with a reason \
         (engine_settings::linked_sets, engine_settings::LEFT_OUT): {missing:?}"
    );
    // Each set left out is still declared: one inscribed since leaves the list. A set left out
    // because the editor does not take the option `federation` of the facade is left out for
    // nothing only once the manifest of the editor asks for that option itself: the option lit
    // by the unification of a build of several crates (every option at once) is not the
    // editor's (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let manifest = text_of(&manifest);
    let takes_federation = asks_federation_of_the_facade(&manifest);
    // The same for the option `rollback` of the world (`004-monde-entites-et-composants` 82.1).
    let takes_rollback = asks_rollback_of_the_world(&manifest);
    for (left, why) in crate::engine_settings::LEFT_OUT {
        let still = declared.iter().any(|(_, set)| set.as_deref() == Some(left));
        let carried = carried.iter().any(|set| set.type_name == left);
        let for_nothing = if why == crate::engine_settings::FEDERATION_LEFT_OUT {
            takes_federation
        } else if why == crate::engine_settings::ROLLBACK_LEFT_OUT {
            takes_rollback
        } else {
            carried
        };
        assert!(still && !for_nothing, "{left} is left out for nothing");
    }
}

/// Whether the manifest `manifest` of the editor asks the facade for its option `federation`:
/// on the line of its dependency on `t3dd_engine`, or by a feature that names
/// `t3dd_engine/federation`. Comments aside.
fn asks_federation_of_the_facade(manifest: &str) -> bool {
    manifest
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .any(|line| {
            line.contains("t3dd_engine/federation")
                || (line.trim_start().starts_with("t3dd_engine") && line.contains("\"federation\""))
        })
}

/// Whether the manifest `manifest` of the editor asks the world for its option `rollback`: on
/// the line of its dependency on `t3dd_ecs`, or by a feature that names `t3dd_ecs/rollback`.
/// Comments aside.
fn asks_rollback_of_the_world(manifest: &str) -> bool {
    manifest
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .any(|line| {
            line.contains("t3dd_ecs/rollback")
                || (line.trim_start().starts_with("t3dd_ecs") && line.contains("\"rollback\""))
        })
}

#[test]
fn the_guard_reads_whether_the_editor_asks_for_the_rollback() {
    assert!(!asks_rollback_of_the_world(
        "t3dd_ecs = { path = \"../t3dd_ecs\" }\n# t3dd_ecs/rollback later\n"
    ));
    assert!(asks_rollback_of_the_world(
        "t3dd_ecs = { path = \"../t3dd_ecs\", features = [\"rollback\"] }\n"
    ));
    assert!(asks_rollback_of_the_world(
        "[features]\nrollback = [\"t3dd_ecs/rollback\"]\n"
    ));
}

#[test]
fn the_guard_reads_whether_the_editor_asks_for_the_federation() {
    assert!(!asks_federation_of_the_facade(
        "t3dd_engine = { path = \"../t3dd_engine\" }\n# t3dd_engine/federation later\n"
    ));
    assert!(asks_federation_of_the_facade(
        "t3dd_engine = { path = \"../t3dd_engine\", features = [\"federation\"] }\n"
    ));
    assert!(asks_federation_of_the_facade(
        "[features]\nfederation = [\"t3dd_engine/federation\"]\n"
    ));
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

#[test]
fn the_third_guard_reads_the_domain_anywhere_and_the_name_of_the_same_item() {
    // The domain after another argument, the reflection after the settings: still a set, named.
    let late = "#[derive(Settings, Reflect)]\n#[settings(group = none, domain = \"a\")]\n\
                #[reflect(version = 1, name = \"a.settings\", editor(title = \"A, b\"))]\n\
                pub struct A {}\n";
    assert_eq!(sets_declared(&read(late)), [Some("a.settings".to_owned())]);
    // An item with no name never takes the one of the item before it, nor of a field.
    let apart = "#[reflect(name = \"a.values\")]\npub struct A {\n    \
                 #[reflect(name = \"field\")]\n    pub one: f32,\n}\n\
                 #[derive(Settings)]\n#[settings(domain = \"b\")]\npub struct B {}\n";
    assert_eq!(sets_declared(&read(apart)), [None]);
    // An argument that only starts with the word, or the word as a value, is not the domain.
    let other = "#[settings(domains = \"c\", group = domain)]\npub struct C {}\n";
    assert_eq!(sets_declared(&read(other)), Vec::<Option<String>>::new());
}

#[test]
fn the_third_guard_fails_on_a_file_it_cannot_read() {
    let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/no_such_file.rs");
    let refused = sets_in(&missing);
    assert!(
        refused
            .as_ref()
            .is_err_and(|message| message.contains("no_such_file.rs")),
        "{refused:?}"
    );
}

/// The files whose texts are not the words of the window, each with its reason: the guard of the
/// texts shown reads every other source of the editor.
const TEXTS_ASIDE: [(&str, &str); 12] = [
    (
        "command/scene_tests.rs",
        "the tests of the commands of the scene: what they look for in the world",
    ),
    (
        "settings_target/tests.rs",
        "the tests of where the window keeps a value: the files of settings they write",
    ),
    (
        "selftest.rs",
        "the self-test: what it reports goes to the terminal",
    ),
    (
        "labels.rs",
        "the one table of the words of the window, in the fifteen languages",
    ),
    (
        "sample_data.rs",
        "the data of example (names of documents, of licences, of languages in their own words)",
    ),
    (
        "args.rs",
        "the help of the command line, written in the terminal",
    ),
    (
        "bundle.rs",
        "the property list of the bundle, read by the system",
    ),
    (
        "settings.rs",
        "the declarations of the settings: their help, the engine's own words",
    ),
    ("guard.rs", "this guard: it names what it looks for"),
    (
        "child/tests.rs",
        "the tests of the programs of the test images: the scripts of shell they write",
    ),
    (
        "rescue/tests.rs",
        "the tests of the rescue copies: the texts of the files they write and read",
    ),
    (
        "scene_file/tests.rs",
        "the tests of the files of the scenes: the texts of the files they write and read",
    ),
];

/// How a module of tests starts: its code is no text of the window.
const TEST_MODULES: [&str; 2] = ["#[cfg(test)]\nmod ", "#[cfg(all(test"];

/// The texts that go to the terminal or to the journal of the events by a name a function gives
/// them, never to the window, each with where it goes.
const TEXTS_NOT_SHOWN: [(&str, &str); 30] = [
    (
        "trillion3d-editor-recent-projects 1",
        "a file: the first line of the file of the projects opened, what it is and its version",
    ),
    (
        "trillion3d-editor-shortcuts 2",
        "a file: the first line of the file of the shortcuts, what it is and its version",
    ),
    (
        "the swarm moves",
        "the journal of the events: why the view is drawn image after image",
    ),
    (
        "a world is being made",
        "the journal of the events: why the view is drawn image after image",
    ),
    (
        "the camera flies",
        "the journal of the events: why the view is drawn image after image",
    ),
    (
        "trillion3d-editor-shortcuts 1",
        "a file: the first line of the file of the shortcuts of the version before, still read",
    ),
    (
        "Library/Application Support",
        "the folder of macOS the files of the editor are kept in",
    ),
    (
        "panel window",
        "the journal of the events: the name of a window",
    ),
    (
        "hidden window",
        "the journal of the events: the name of a window",
    ),
    (
        "the system",
        "the journal of the events: why an image was drawn",
    ),
    (
        "images asked one after another",
        "the journal of the events: why the loop woke",
    ),
    ("an event", "the journal of the events: why the loop woke"),
    ("its time", "the journal of the events: why the loop woke"),
    (
        "the opening",
        "the journal of the events: why the loop woke",
    ),
    (
        "the layout",
        "the terminal: what a file that does not read held",
    ),
    (
        "the shortcuts",
        "the terminal: what a file that does not read held",
    ),
    (
        "the recent projects",
        "the terminal: what a file that does not read held",
    ),
    (
        "self-test: ended before its last step",
        "the terminal: the end of the self-test",
    ),
    (
        "Metal 3",
        "the terminal: the path of Metal of the last line of a measured run",
    ),
    (
        "Metal 4",
        "the terminal: the path of Metal of the last line of a measured run",
    ),
    (
        "closed without waiting for it",
        "the terminal and the journal: a saving not written as the editor closes",
    ),
    (
        "the thread of presentation did not end in time: the graphics card is silent",
        "the terminal and the journal: a window whose display did not end",
    ),
    (
        "the disk did not answer in time (editor.scene_file.close_wait_most_ms)",
        "the terminal and the journal: a saving not finished as the editor closes",
    ),
    (
        "the disk did not answer in time",
        "the terminal and the journal: a file not finished as the editor closes",
    ),
    (
        "the scene of the rescue copy is shown, not saved",
        "the plan of a command, read by who calls it",
    ),
    (
        "the rescue copy is removed",
        "the plan of a command, read by who calls it",
    ),
    (
        "trillion3d-editor-rescue 1",
        "a file: the first line of a rescue copy, what it is and its version",
    ),
    (
        "it is cut",
        "the terminal and the log: why a rescue copy does not read",
    ),
    (
        "id = ",
        "a file: how the line of the identity of a document begins",
    ),
    (
        "editor.scene_file.rescue_wait_most_ms, editor.scene_file.close_wait_most_ms",
        "the names of two settings, in no language",
    ),
];

/// The calls whose texts go to the terminal, to a journal, to a file or to an error, never to the
/// window: a text inside one of them, at any depth, is not read as shown; `#[` is an attribute.
const NOT_SHOWN: [&str; 25] = [
    "eprintln!",
    "println!",
    "format!",
    "format_args!",
    "message!",
    "panic!",
    "assert!",
    "assert_eq!",
    "assert_ne!",
    "debug_assert!",
    "debug_assert_eq!",
    "Err",
    "map_err",
    "ok_or",
    "ok_or_else",
    "expect",
    "fact",
    "write!",
    "writeln!",
    "#[",
    "concat!",
    "refused",
    "failed",
    "unreachable!",
    "env!",
];

/// Fixed (format): the attribute that keeps the item after it to the tests.
const TEST_ATTRIBUTE: &str = "[cfg(test)]";

/// The texts of `source` that read as words of a language, outside its comments, its tests and
/// the calls that write elsewhere than the window ([`NOT_SHOWN`]): a text with a letter outside its
/// places for values (`{…}`) and a space or a letter beyond ASCII. The signs of the keys of macOS
/// before a letter (`⌘X`, `⇧⌘G`) are no words.
fn texts_shown(source: &str) -> Vec<String> {
    let mut code = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = TEST_MODULES.iter().filter_map(|head| rest.find(head)).min() {
        code.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = &rest[module_end(rest)..];
    }
    code.push_str(rest);
    literals(&code)
        .into_iter()
        .filter(|(_, aside)| !aside)
        .map(|(text, _)| text)
        .filter(|text| worded(text))
        .map(str::to_owned)
        .collect()
}

/// Whether the text `text`, as written, reads as words of a language ([`texts_shown`]).
fn worded(text: &str) -> bool {
    let mut plain = String::new();
    let mut depth = 0_usize;
    for one in text.chars() {
        match one {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(one),
            _ => {}
        }
    }
    let keys = plain
        .trim_start_matches(['⌘', '⇧', '⌃', '⌥'])
        .chars()
        .all(|one| one.is_ascii_uppercase());
    let lettered = plain.chars().any(char::is_alphabetic);
    let spaced = plain.contains(' ') || !plain.is_ascii();
    let aside = TEXTS_NOT_SHOWN.iter().any(|(said, _)| *said == text);
    lettered && spaced && !keys && !aside
}

/// The texts written in `code`, as written (escapes kept), each with whether a call of
/// [`NOT_SHOWN`] holds it: read sign by sign, past the comments, the characters (`'"'`) and the
/// lifetimes, a text to its closing quote (an escaped quote, a raw text's hashes).
fn literals(code: &str) -> Vec<(&str, bool)> {
    let bytes = code.as_bytes();
    let mut found = Vec::new();
    // The open brackets, each with whether it sets its texts aside.
    let mut open: Vec<bool> = Vec::new();
    // The depth of an item of the tests (`#[cfg(test)]` before it), read until it ends.
    let mut test_item: Option<usize> = None;
    let mut at = 0;
    while let Some(&one) = bytes.get(at) {
        let next = bytes.get(at + 1).copied();
        match one {
            b'/' if next == Some(b'/') => {
                at = code[at..].find('\n').map_or(bytes.len(), |end| at + end);
            }
            b'/' if next == Some(b'*') => {
                at = code[at..]
                    .find("*/")
                    .map_or(bytes.len(), |end| at + end + "*/".len());
            }
            b'\'' => at = past_quote(bytes, at),
            b'"' | b'r' | b'b' => match string_start(bytes, at) {
                Some((from, hashes)) => {
                    let end = string_end(bytes, from, hashes);
                    let aside = test_item.is_some() || open.contains(&true);
                    found.push((code.get(from..end).unwrap_or_default(), aside));
                    at = end + 1 + hashes.unwrap_or(0);
                }
                None => at += 1,
            },
            b'(' | b'[' | b'{' => {
                let callee = callee_before(code, at);
                if callee == "#[" && code[at..].starts_with(TEST_ATTRIBUTE) && test_item.is_none() {
                    test_item = Some(open.len());
                }
                let whole = NOT_SHOWN.contains(&callee);
                open.push(whole);
                at += 1;
            }
            b')' | b']' | b'}' => {
                open.pop();
                // The item ends with its body, or with the brackets that held it (a field, a
                // variant).
                if test_item.is_some_and(|depth| open.len() < depth)
                    || (one == b'}' && test_item == Some(open.len()))
                {
                    test_item = None;
                }
                at += 1;
            }
            // A statement ends it, or a comma at its depth (a field, a variant, an argument).
            b';' | b',' => {
                if test_item == Some(open.len()) {
                    test_item = None;
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    found
}

/// Past the quote at `at`: a character (`'"'`, `'\''`, `'\u{2318}'`) is skipped whole, a lifetime
/// (`'a`) by its quote alone.
fn past_quote(bytes: &[u8], at: usize) -> usize {
    if bytes.get(at + 1) == Some(&b'\\') {
        let mut end = at + 3;
        while bytes.get(end).is_some_and(|one| *one != b'\'') {
            end += 1;
        }
        return end + 1;
    }
    // One character, of one to four bytes, then a quote.
    let width = bytes
        .get(at + 1)
        .map_or(1, |lead| match lead.leading_ones() {
            0 => 1,
            ones => ones as usize,
        });
    if bytes.get(at + 1 + width) == Some(&b'\'') {
        at + width + 2
    } else {
        at + 1
    }
}

/// A text that starts at `at` (`"`, `b"`, `r"`, `r#"`, `br"`): where its content starts, and for
/// a raw text its hashes; none when no text starts there (a name that holds an `r` or a `b`).
fn string_start(bytes: &[u8], at: usize) -> Option<(usize, Option<usize>)> {
    let named = at
        .checked_sub(1)
        .and_then(|before| bytes.get(before))
        .is_some_and(|before| before.is_ascii_alphanumeric() || *before == b'_');
    let mut from = at;
    if bytes.get(from) != Some(&b'"') {
        if named {
            return None;
        }
        if bytes.get(from) == Some(&b'b') {
            from += 1;
        }
    }
    let raw = bytes.get(from) == Some(&b'r');
    if raw {
        from += 1;
    }
    let mut hashes = 0;
    while raw && bytes.get(from) == Some(&b'#') {
        hashes += 1;
        from += 1;
    }
    (bytes.get(from) == Some(&b'"')).then_some((from + 1, raw.then_some(hashes)))
}

/// The end of the content of a text whose content starts at `from`: its closing quote, past the
/// escaped ones; for a raw text of `hashes` hashes, the quote they follow.
fn string_end(bytes: &[u8], from: usize, hashes: Option<usize>) -> usize {
    let mut at = from;
    while let Some(&one) = bytes.get(at) {
        match hashes {
            None if one == b'\\' => at += 2,
            None if one == b'"' => return at,
            Some(count)
                if one == b'"' && (1..=count).all(|more| bytes.get(at + more) == Some(&b'#')) =>
            {
                return at;
            }
            _ => at += 1,
        }
    }
    bytes.len()
}

/// The name of the call or the macro whose bracket opens at `at` (`format!`, `map_err`), or `#[`
/// for an attribute; empty for a bracket of another sort.
fn callee_before(code: &str, at: usize) -> &str {
    let before = code[..at].trim_end();
    if before.ends_with('#') || before.ends_with("#!") {
        return "#[";
    }
    let start = before
        .rfind(|one: char| !(one.is_alphanumeric() || one == '_' || one == '!'))
        .map_or(0, |at| at + 1);
    &before[start..]
}

/// Every word the window shows is in the one table of the words (`labels.rs`), in its fifteen
/// languages: no source of the editor writes a text the window shows (écart C 9 of
/// docs/specs/A-FAIRE-DANS-L-ORDRE.md, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md §14.1, lot E2). The data of example and the texts
/// that go to the terminal, a journal or an error are not shown in the window.
#[test]
fn no_text_shown_is_written_in_the_code() {
    let aside = |named: &str| TEXTS_ASIDE.iter().any(|(file, _)| *file == named);
    let mut written = Vec::new();
    for (name, source) in read_sources(aside) {
        written.extend(
            texts_shown(&source)
                .into_iter()
                .map(|text| (name.clone(), text)),
        );
    }
    assert!(
        written.is_empty(),
        "texts the window shows written outside the table of the words: {written:?}"
    );
}

#[test]
fn the_guard_of_the_texts_sees_a_word_and_not_a_log_a_comment_a_key_nor_a_test() {
    let source = "let a = \"Bonjour le monde\";\n\
                  // let b = \"a comment\";\n\
                  eprintln!(\"to the terminal\");\n\
                  let c = \"⇧⌘G\";\n\
                  let d = \"{shown} / {}\";\n\
                  let e = \"plain_name\";\n\
                  #[cfg(test)]\nmod tests {\n    let f = \"in a test\";\n}\n\
                  let g = \" m/s\";\n";
    assert_eq!(texts_shown(source), ["Bonjour le monde", " m/s"]);
}

/// A text is read to its true end, past an escaped quote and beside a quote written as a
/// character; a call that goes to the terminal sets aside its own texts, not those of the rest of
/// the statement (finding 25).
#[test]
fn the_guard_of_the_texts_reads_strings_whole_and_sets_aside_a_call_alone() {
    let source = "let a = \"a \\\"quoted\\\" word\";\n\
                  let q = '\"'; let b = \"Salut le monde\";\n\
                  let c = (log(format!(\"not shown {a}\")), \"Shown here\");\n\
                  let d = Some(\"Texte affiché\");\n\
                  window.set_title(\"Réglages du jeu\");\n\
                  let k = Some(\"system\");\n\
                  let e = Err(\"to the error\");\n\
                  let f: &'static str = \"the end of it\";\n\
                  #[cfg(test)]\nconst T: &str = \"a text of the tests\";\n\
                  let g = r#\"a raw \"text\" here\"#;\n\
                  let h = Kept { #[cfg(test)]\nseen: 0 };\n\
                  let i = \"after a field of the tests\";\n";
    assert_eq!(
        texts_shown(source),
        [
            "a \\\"quoted\\\" word",
            "Salut le monde",
            "Shown here",
            "Texte affiché",
            "Réglages du jeu",
            "the end of it",
            "a raw \"text\" here",
            "after a field of the tests"
        ]
    );
}

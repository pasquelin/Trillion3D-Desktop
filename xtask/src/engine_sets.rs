//! The half of the guard of the sets of settings of the engine that the tooling runs; the third
//! guard of the editor (`crates/t3dd_editor/src/guard.rs`) holds the other half.
//!
//! It reads the sources of every crate of the engine (but their tests and their comments) for the
//! sets of settings they declare: each item marked `#[settings(…)]` with an argument `domain`, by
//! the stable name its `#[reflect(name = …)]` gives it. It fails, naming the set, when one is
//! neither carried nor left out in the file the editor pins ([`PINNED_SETS`]), and when a set left
//! out there is declared by no crate; a set whose stable name it cannot read fails it too, with its
//! file. The editor's half compares that file with what its host carries.
//!
//! A test of the tooling, so that it runs on every change of a crate (the step `tooling-tests` of
//! `tools/check.sh`) without building the editor: a set added to the engine shows in the editor,
//! or is said not to, whatever crate declares it.
//!
//! Its limits: it reads words, not meaning, as the guard of the editor did before it was split. A
//! set declared through a macro that writes the attributes for it escapes it.

use std::path::Path;

use t3dd_base::test_support::bare_code;

use crate::crate_graph::read::ENGINE_DIRECTORY;
use crate::error::{Error, Result};
use crate::words::action;

/// Fixed (structure): the file the editor pins its sets in, from the root of the repository.
const PINNED_SETS: &str = "crates/t3dd_editor/tests/fixtures/engine-sets.txt";

/// Fixed (format): the word of a line of [`PINNED_SETS`] for a set the host of the editor carries.
const CARRIED_WORD: &str = "carried";

/// Fixed (format): the word of a line of [`PINNED_SETS`] for a set the editor leaves out.
const LEFT_OUT_WORD: &str = "left-out";

/// Fixed (format): what starts a line of [`PINNED_SETS`] that says what the file is.
const PINNED_COMMENT: char = '#';

/// Fixed (structure): what ends the name of the crates of derivations, which write the attributes
/// they read as texts: their sources are not read.
const DERIVATIONS_SUFFIX: &str = "_macros";

/// Fixed (structure): what ends the name of a folder or a file of tests, left out.
const TESTS_SUFFIX: &str = "tests";

/// Fixed (structure): the folder of the sources of a crate.
const SOURCES_FOLDER: &str = "src";

/// Fixed (structure): a set every crate of the engine declares today, found when the sources are
/// read at all.
const WITNESS_SET: &str = "gpu.settings";

/// The stable names of the sets of settings `source` declares, read as [`bare_code`] reads it
/// (without its comments, its tests nor its spaces): each item one of whose attributes is
/// `#[settings(…)]` with an argument `domain`, wherever it lies among the others, with the name the
/// argument `name = "…"` of the `#[reflect(…)]` of the same item gives; `None` for a set whose name
/// is not read there.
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

/// The sets of settings the source file at `path` declares ([`sets_declared`]); refused, with the
/// file, when it cannot be read: a file not read is never taken for one that declares nothing.
fn sets_in(path: &Path) -> Result<Vec<Option<String>>> {
    std::fs::read_to_string(path)
        .map(|source| sets_declared(&bare_code(&source)))
        .map_err(Error::io(action::READ, path))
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

/// Every set of settings the sources of the crates under `crates` declare, each with its file
/// (`<crate>/<path from src/>`): the sources of a crate of derivations, and the folders and files
/// of tests, left out.
fn declared_sets(crates: &Path) -> Result<Vec<(String, Option<String>)>> {
    let entries = std::fs::read_dir(crates).map_err(Error::io(action::READ, crates))?;
    let mut declared = Vec::new();
    for entry in entries {
        let entry = entry.map_err(Error::io(action::READ, crates))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let folder = entry.path().join(SOURCES_FOLDER);
        if name.ends_with(DERIVATIONS_SUFFIX) || !folder.is_dir() {
            continue;
        }
        let files = crate::math_api::rust_files_except(&folder, &|_, inner| {
            inner
                .file_name()
                .is_some_and(|inner| inner.to_string_lossy().ends_with(TESTS_SUFFIX))
        })?;
        for path in files {
            let tests_file = path
                .file_stem()
                .is_some_and(|stem| stem.to_string_lossy().ends_with(TESTS_SUFFIX));
            if tests_file {
                continue;
            }
            let within = path.strip_prefix(&folder).unwrap_or(&path);
            let file = format!("{name}/{}", crate::math_api::joined(within));
            for set in sets_in(&path)? {
                declared.push((file.clone(), set));
            }
        }
    }
    Ok(declared)
}

/// The lines of [`PINNED_SETS`] `text` holds, each `(carried, name)`: the sets the editor carries
/// (`true`) and those it leaves out; refused, with the line, when a line is neither.
fn pinned_sets(text: &str) -> Result<Vec<(bool, &str)>> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with(PINNED_COMMENT))
        .map(|line| match line.split_once(' ') {
            Some((CARRIED_WORD, name)) if !name.is_empty() => Ok((true, name)),
            Some((LEFT_OUT_WORD, name)) if !name.is_empty() => Ok((false, name)),
            _ => Err(Error::Usage(format!(
                "`{line}` in {PINNED_SETS} is neither `{CARRIED_WORD} <name>` nor \
                 `{LEFT_OUT_WORD} <name>`"
            ))),
        })
        .collect()
}

#[test]
fn every_set_a_crate_of_the_engine_declares_is_carried_or_left_out_by_the_editor() -> Result<()> {
    let root = bench_runner::test_support::repository_root();
    let pinned_path = root.join(PINNED_SETS);
    let pinned_text =
        std::fs::read_to_string(&pinned_path).map_err(Error::io(action::READ, &pinned_path))?;
    let pinned = pinned_sets(&pinned_text)?;
    let declared = declared_sets(&root.join(ENGINE_DIRECTORY))?;
    assert!(
        declared
            .iter()
            .any(|(_, set)| set.as_deref() == Some(WITNESS_SET)),
        "the sets of the crates are read: {declared:?}"
    );
    let named = |name: &str| pinned.iter().any(|(_, pinned)| *pinned == name);
    let missing: Vec<_> = declared
        .iter()
        .filter(|(_, set)| !set.as_deref().is_some_and(named))
        .collect();
    assert!(
        missing.is_empty(),
        "sets of the engine the host of the editor neither carries nor leaves out with a reason \
         (engine_settings::linked_sets, engine_settings::LEFT_OUT of t3dd_editor, pinned in \
         {PINNED_SETS}): {missing:?}"
    );
    // Each set left out is still declared: one no crate declares leaves the list.
    for (_, left) in pinned.iter().filter(|(carried, _)| !carried) {
        let still = declared
            .iter()
            .any(|(_, set)| set.as_deref() == Some(*left));
        assert!(
            still,
            "{left} is left out for nothing: no crate declares it"
        );
    }
    Ok(())
}

#[test]
fn the_pinned_sets_are_read_and_a_line_of_another_form_is_refused() -> Result<()> {
    let text = "# what the file is\n\ncarried a.settings\nleft-out b.settings\n";
    assert_eq!(
        pinned_sets(text)?,
        [(true, "a.settings"), (false, "b.settings")]
    );
    assert!(pinned_sets("carried\n").is_err());
    assert!(pinned_sets("kept a.settings\n").is_err());
    Ok(())
}

#[test]
fn the_guard_reads_the_name_of_a_set_and_not_one_in_a_comment_nor_a_test() {
    let source = "#[derive(Settings, Reflect)]\n#[reflect(\n    name = \"a.settings\",\n    version = 1,\n)]\n\
                  #[settings(domain = \"a\", group = none)]\npub struct A {}\n\
                  /// #[reflect(name = \"doc.settings\")]\n/// #[settings(domain = \"doc\")]\n\
                  #[derive(Settings)]\n#[settings(domain = \"b\", group = none)]\npub struct B {}\n\
                  #[cfg(test)]\nmod tests {\n    #[reflect(name = \"t.settings\")]\n    \
                  #[settings(domain = \"t\")]\n    struct T {}\n}\n";
    assert_eq!(
        sets_declared(&bare_code(source)),
        [Some("a.settings".to_owned()), None]
    );
}

#[test]
fn the_guard_reads_the_domain_anywhere_and_the_name_of_the_same_item() {
    // The domain after another argument, the reflection after the settings: still a set, named.
    let late = "#[derive(Settings, Reflect)]\n#[settings(group = none, domain = \"a\")]\n\
                #[reflect(version = 1, name = \"a.settings\", editor(title = \"A, b\"))]\n\
                pub struct A {}\n";
    assert_eq!(
        sets_declared(&bare_code(late)),
        [Some("a.settings".to_owned())]
    );
    // An item with no name never takes the one of the item before it, nor of a field.
    let apart = "#[reflect(name = \"a.values\")]\npub struct A {\n    \
                 #[reflect(name = \"field\")]\n    pub one: f32,\n}\n\
                 #[derive(Settings)]\n#[settings(domain = \"b\")]\npub struct B {}\n";
    assert_eq!(sets_declared(&bare_code(apart)), [None]);
    // An argument that only starts with the word, or the word as a value, is not the domain.
    let other = "#[settings(domains = \"c\", group = domain)]\npub struct C {}\n";
    assert_eq!(
        sets_declared(&bare_code(other)),
        Vec::<Option<String>>::new()
    );
}

#[test]
fn the_guard_fails_on_a_file_it_cannot_read() {
    let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/no_such_file.rs");
    let refused = sets_in(&missing);
    assert!(
        refused
            .as_ref()
            .is_err_and(|error| error.to_string().contains("no_such_file.rs")),
        "{refused:?}"
    );
}

/// The folders and files of tests and the crates of derivations are left out; every other source
/// of a crate is read, under its folder.
#[test]
fn the_sources_read_are_those_of_the_crates_but_their_tests() -> Result<()> {
    let directory = crate::test_support::TemporaryDirectory::create("engine-sets");
    let set = |name: &str| {
        format!("#[settings(domain = \"d\")]\n#[reflect(name = \"{name}\")]\npub struct S {{}}\n")
    };
    directory.write("crates/a/src/lib.rs", &set("a.settings"));
    directory.write("crates/a/src/inner/deep.rs", &set("deep.settings"));
    directory.write("crates/a/src/inner_tests.rs", &set("file.settings"));
    directory.write("crates/a/src/l2_tests/one.rs", &set("folder.settings"));
    directory.write("crates/a_macros/src/lib.rs", &set("macro.settings"));
    directory.write("crates/b/tests/outside.rs", &set("outside.settings"));
    let mut declared = declared_sets(&directory.path().join("crates"))?;
    declared.sort();
    assert_eq!(
        declared,
        [
            (
                "a/inner/deep.rs".to_owned(),
                Some("deep.settings".to_owned())
            ),
            ("a/lib.rs".to_owned(), Some("a.settings".to_owned())),
        ]
    );
    Ok(())
}

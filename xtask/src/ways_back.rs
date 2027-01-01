//! The guard of the commands that take something away, a test of the tooling, which the full check
//! runs.
//!
//! The registry checks what a command says of its way back; it cannot know that a command takes
//! something away and says nothing. This guard asks each command that acts for an answer: how it is
//! undone, the mark that nothing undoes it, or a line of [`TAKES_NOTHING`] with a reason. A new
//! command without one fails here, and so does a line that names no such command.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proc_macro2::TokenTree;
use syn::visit::{self, Visit};

use crate::crate_graph::read::ENGINE_DIRECTORY;
use crate::engine_sets::engine_sources;
use crate::error::{Error, Result};
use crate::hardcoded::reader::test_only;
use crate::settings_reach::{TEST_AIDS_PREFIX, after_word};
use crate::words::action;

/// Fixed (format): the list of the commands that act and take nothing away.
const TAKES_NOTHING: &str = "tools/commandes-sans-retrait.tsv";

/// Fixed (format): what starts a comment of the list.
const COMMENT: char = '#';

/// Fixed (structure): the sources of the commands of the tooling.
const TOOLING_SOURCES: &str = "xtask/src";

/// Fixed (format): the attribute that declares a command.
const COMMAND: &str = "command";

/// Fixed (format): the arguments of it that say how the command is undone, or that nothing does.
const WAYS_BACK: [&str; 3] = ["way_back", "undone_by", "no_way_back"];

/// The commands of a source that are not of the class `observe`, each with whether it says its way
/// back.
#[derive(Default)]
struct Acting(BTreeMap<String, bool>);

impl<'ast> Visit<'ast> for Acting {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        if !test_only(&module.attrs) {
            visit::visit_item_mod(self, module);
        }
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        // The token after the `=` of `word = …`.
        let value = |word| after_word(&item.attrs, COMMAND, word).and_then(|mut it| it.nth(1));
        let (Some(TokenTree::Literal(name)), Some(effect)) = (value("name"), value("effect"))
        else {
            return;
        };
        if effect.to_string() != "observe" {
            let says = WAYS_BACK
                .iter()
                .any(|word| after_word(&item.attrs, COMMAND, word).is_some());
            self.0
                .insert(name.to_string().trim_matches('"').to_owned(), says);
        }
    }
}

/// The commands that act of the source `text`.
fn acting(text: &str) -> syn::Result<Acting> {
    let mut found = Acting::default();
    found.visit_file(&syn::parse_file(text)?);
    Ok(found)
}

/// The commands that act of the engine and of its tooling, under `root`.
fn all_acting(root: &Path) -> Result<BTreeMap<String, bool>> {
    let engine = engine_sources(&root.join(ENGINE_DIRECTORY))?
        .into_iter()
        .filter(|(file, _)| {
            !file
                .split('/')
                .any(|part| part.starts_with(TEST_AIDS_PREFIX))
        })
        .map(|(_, path)| path);
    let tooling = crate::math_api::rust_files_except(&root.join(TOOLING_SOURCES), &|_, _| false)?;
    let mut found = BTreeMap::new();
    for path in engine.chain(tooling).collect::<Vec<PathBuf>>() {
        let text = std::fs::read_to_string(&path).map_err(Error::io(action::READ, &path))?;
        let source =
            acting(&text).map_err(|error| Error::Usage(format!("{}: {error}", path.display())))?;
        found.extend(source.0);
    }
    Ok(found)
}

/// What is wrong between the commands `acting` and the lines of `list`.
fn unsaid(acting: &BTreeMap<String, bool>, list: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut listed = BTreeSet::new();
    for line in list.lines().filter(|line| !line.starts_with(COMMENT)) {
        match line.split_once('\t') {
            Some((name, reason)) if !reason.trim().is_empty() => {
                if acting.get(name) != Some(&false) || !listed.insert(name) {
                    wrong.push(format!(
                        "{name}: a line of {TAKES_NOTHING} for no command that needs it"
                    ));
                }
            }
            _ => wrong.push(format!("`{line}` of {TAKES_NOTHING} gives no reason")),
        }
    }
    for (name, says) in acting {
        if !says && !listed.contains(name.as_str()) {
            wrong.push(format!(
                "{name}: say how it is undone (`undone_by`, `way_back`), or that nothing does \
                 (`no_way_back`), or give {TAKES_NOTHING} a line that says why it takes nothing away"
            ));
        }
    }
    wrong
}

/// Every command of the engine that acts says what it takes away. Fault this test is made to see: a
/// command that removes, added without a word.
#[test]
fn every_command_says_what_it_takes_away() -> Result<()> {
    let root = bench_runner::test_support::repository_root();
    let list = root.join(TAKES_NOTHING);
    let list = std::fs::read_to_string(&list).map_err(Error::io(action::READ, &list))?;
    let wrong = unsaid(&all_acting(&root)?, &list);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

/// The guard sees a command that says nothing, one that says its way back, one that only reads, and
/// one of a module of tests. Faults this test is made to see: an attribute under a condition of tests
/// judged; a line for a command gone kept.
#[test]
fn a_command_that_says_nothing_is_seen() -> syn::Result<()> {
    let source = acting(
        r#"
        mod set {
            #[command(name = "a.thing.remove", effect = control, example(args = "{}"))]
            fn remove() {}
            #[command(name = "a.thing.erase", effect = persist, undone_by = "backup.restore")]
            fn erase() {}
            #[command(name = "a.thing.get", effect = observe)]
            fn get() {}
        }
        #[cfg(test)]
        mod tests {
            #[command(name = "a.trial.remove", effect = control)]
            fn trial() {}
        }
        "#,
    )?;
    let said = [("a.thing.erase", true), ("a.thing.remove", false)];
    assert_eq!(
        source.0,
        said.map(|(name, says)| (name.to_owned(), says)).into()
    );
    assert_eq!(unsaid(&source.0, "# a comment").len(), 1);
    assert_eq!(unsaid(&source.0, "a.thing.remove\tit hides").len(), 0);
    assert_eq!(unsaid(&source.0, "a.thing.remove\t").len(), 2);
    let gone = "a.thing.remove\tit hides\na.thing.erase\tit hides\na.gone.set\tit hides";
    assert_eq!(unsaid(&source.0, gone).len(), 2);
    Ok(())
}

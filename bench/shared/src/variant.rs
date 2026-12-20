//! The result file of a variant of a bench: the published name with the defaults; a variant
//! (some of the parts, another class, other series) adds its parts after it, so that a measure
//! again never takes the name of a published result. `bench-runner` asks for the result file
//! after the settings ([`crate::Bench::default_output`] after [`crate::Bench::settings`]), and
//! wants it `'static`: a bench keeps one [`VariantOutput`] in a `static`, names it once in
//! `settings`, and gives it back in `default_output`.

use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::list_items;

/// The extension of a result file.
const EXTENSION: &str = ".json";

/// The result file of a bench whose name depends on its settings.
pub struct VariantOutput {
    published: &'static str,
    named: OnceLock<String>,
}

impl VariantOutput {
    /// A result file whose name with the defaults is `published`, relative to the root.
    pub const fn new(published: &'static str) -> Self {
        Self {
            published,
            named: OnceLock::new(),
        }
    }

    /// Names the variant from its `parts` ([`variant_name`]), once: a later call keeps the first
    /// name, which the result file of the run already is.
    pub fn name(&self, parts: &[String]) {
        self.named
            .get_or_init(|| variant_name(self.published, parts));
    }

    /// The result file with the defaults, whatever the variant named.
    pub const fn published(&self) -> &'static str {
        self.published
    }

    /// The result file: the variant's once named, the published one before.
    pub fn get(&'static self) -> &'static str {
        self.named.get().map_or(self.published, String::as_str)
    }
}

/// `published` when `parts` is empty; otherwise its name without the extension, each part after
/// a dash, then the extension: `prep-x.json` with `a` and `critical` gives
/// `prep-x-a-critical.json`.
pub fn variant_name(published: &str, parts: &[String]) -> String {
    if parts.is_empty() {
        return published.to_owned();
    }
    let stem = published.strip_suffix(EXTENSION).unwrap_or(published);
    format!("{stem}-{}{EXTENSION}", parts.join("-"))
}

/// What a choice among the names `all` (the parts, the builds, the transports of a bench) adds to
/// the name of its result: nothing when `chosen` takes them all, in any order; otherwise those it
/// takes, in the order of `all`, joined by dashes: a measure of a part never takes the name of the
/// whole.
pub fn chosen_part(all: &[&str], chosen: &dyn Fn(&str) -> bool) -> Option<String> {
    let taken: Vec<&str> = all.iter().copied().filter(|name| chosen(name)).collect();
    (taken.len() < all.len()).then(|| taken.join("-"))
}

/// The list settings given to this run that leave out a value of their default ([`list_text`]).
static SHORT_LISTS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The text of the list setting `name` (sizes, rates, counts): `given`, or `default` when it is
/// unset. A list given that leaves out a value of its default measures a part of the bench: its name
/// is kept, and the run is refused the name of the whole result ([`crate::Bench::full_output`]).
pub fn list_text(name: &str, given: Option<String>, default: &str) -> String {
    let Some(given) = given else {
        return default.to_owned();
    };
    if leaves_out(&given, default) {
        SHORT_LISTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(name.to_owned());
    }
    given
}

/// Whether the list `given` lacks a value of the list `default`, an empty default holding none.
fn leaves_out(given: &str, default: &str) -> bool {
    list_items(default).any(|value| !value.is_empty() && !list_items(given).any(|g| g == value))
}

/// The list settings of this run that leave out a value of their default, sorted.
pub fn short_lists() -> Vec<String> {
    SHORT_LISTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_of_some_names_is_said_and_the_whole_is_not() {
        let part = |chosen: &[&str]| chosen_part(&["a", "b", "c"], &|name| chosen.contains(&name));
        assert_eq!(part(&["c", "a", "b"]), None);
        assert_eq!(part(&["c", "a"]).as_deref(), Some("a-c"));
    }

    /// A list that lacks a value of its default is kept, whatever else it holds; the default, its
    /// values in another order or with more beside them, and a list without a default are not.
    #[test]
    fn a_list_that_leaves_out_a_default_value_is_kept() {
        let read = |name: &str, given: Option<&str>, default: &str| {
            let text = list_text(name, given.map(str::to_owned), default);
            assert_eq!(text, given.unwrap_or(default));
            short_lists().iter().any(|kept| kept == name)
        };
        assert!(!read("UNSET", None, "1,20"));
        assert!(!read("SAME", Some("20, 1"), "1,20"));
        assert!(!read("MORE", Some("1,2,20"), "1,20"));
        assert!(!read("NO_DEFAULT", Some("4"), ""));
        assert!(read("SHORT", Some("1,2"), "1,20"));
        assert!(read("EMPTY", Some(""), "1,20"));
    }

    #[test]
    fn a_variant_adds_its_parts_and_the_defaults_keep_the_published_name() {
        let parts = |list: &[&str]| list.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
        assert_eq!(variant_name("r/b.json", &[]), "r/b.json");
        assert_eq!(
            variant_name("r/b.json", &parts(&["a", "critical"])),
            "r/b-a-critical.json"
        );
        static OUTPUT: VariantOutput = VariantOutput::new("r/b.json");
        assert_eq!(OUTPUT.get(), "r/b.json");
        OUTPUT.name(&parts(&["d"]));
        OUTPUT.name(&parts(&["other"]));
        assert_eq!(OUTPUT.get(), "r/b-d.json");
        assert_eq!(OUTPUT.published(), "r/b.json");
    }
}

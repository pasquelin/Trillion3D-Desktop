//! The result file of a variant of a bench: the published name with the defaults; a variant
//! (some of the parts, another class, other series) adds its parts after it, so that a measure
//! again never takes the name of a published result. `bench-runner` asks for the result file
//! after the settings ([`crate::Bench::default_output`] after [`crate::Bench::settings`]), and
//! wants it `'static`: a bench keeps one [`VariantOutput`] in a `static`, names it once in
//! `settings`, and gives it back in `default_output`.

use std::sync::OnceLock;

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

#[cfg(test)]
mod tests {
    use super::*;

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

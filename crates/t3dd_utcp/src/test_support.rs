//! What the tests of this crate share between its own tests and its integration tests, and nothing
//! the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates).

use crate::{Template, TemplateSet};

/// The set of the templates `templates`.
pub fn asked(templates: &[Template]) -> TemplateSet {
    templates
        .iter()
        .fold(TemplateSet::EMPTY, |set, template| set.with(*template))
}

//! Section 1, provenance: no C or C++ file, no file of a kind the project refuses, in any case; and
//! no symbolic link git follows, which the check would not read.

use super::{Found, extension_in};
use crate::maintainer_rules::C_EXTENSIONS;
use crate::repository::{File, Repository};
use crate::vocabulary_patterns::{REFUSED_FILE, REFUSED_FILE_ENDINGS, is_listed};

/// Fixed (structure): the most parts of an ending, each after a point (`module.kind.cs`: `cs` and
/// `kind.cs`).
const MOST_ENDING_PARTS: usize = 2;

/// Refuses `file` by its name: the section reads no text.
pub fn file(file: &File, found: &mut Found) {
    let extension = file.extension();
    if extension_in(extension, C_EXTENSIONS) {
        found.error(
            "c-or-cpp-file",
            &file.path,
            0,
            "a C or C++ file in the repository (docs/regles/04-stack-imposee.md, \"Langage\")"
                .to_owned(),
        );
    } else if refused_ending(file.name()) {
        found.error("refused-file", &file.path, 0, REFUSED_FILE.to_owned());
    }
}

/// Whether what follows the last point of `name`, or the last but one, is refused, in any case.
fn refused_ending(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.rmatch_indices('.')
        .take(MOST_ENDING_PARTS)
        .filter_map(|(at, point)| name.get(at + point.len()..))
        .any(|ending| is_listed(ending, &[REFUSED_FILE_ENDINGS]))
}

/// Refuses each symbolic link git follows, once the files are checked.
pub fn conclude(repository: &Repository, found: &mut Found) {
    for link in &repository.tracked_links {
        found.error(
            "tracked-symlink",
            link,
            0,
            "a symbolic link git follows: the check does not read through it; put the file \
             itself in the repository"
                .to_owned(),
        );
    }
}

//! Section 1, provenance: no C or C++ file, no file of the studied engine, in any case; and no
//! symbolic link git follows, which the check would not read.

use super::{Found, extension_in};
use crate::maintainer_rules::C_EXTENSIONS;
use crate::repository::{File, Repository};
use crate::vocabulary_patterns::{ENGINE_BUILD_FILE_ENDINGS, ENGINE_FILE, ENGINE_FILE_EXTENSIONS};

/// Refuses `file` by its name: the section reads no text.
pub fn file(file: &File, found: &mut Found) {
    let extension = file.extension();
    if extension_in(extension, &C_EXTENSIONS) {
        found.error(
            "c-or-cpp-file",
            &file.path,
            0,
            "a C or C++ file in the repository (docs/regles/04-stack-imposee.md, \"Langage\")"
                .to_owned(),
        );
    } else if extension_in(extension, &ENGINE_FILE_EXTENSIONS)
        || ENGINE_BUILD_FILE_ENDINGS.iter().any(|ending| {
            file.path
                .len()
                .checked_sub(ending.len())
                .and_then(|start| file.path.get(start..))
                .is_some_and(|end| end.eq_ignore_ascii_case(ending))
        })
    {
        found.error("engine-file", &file.path, 0, ENGINE_FILE.to_owned());
    }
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

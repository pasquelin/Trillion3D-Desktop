//! The table of the error codes of a host (`docs/design/core.md` amendment 29 point 4 (d), point
//! 173): every list of the foundation the facade links, named once here with its crate, merged at
//! the start with the codes of the modules present, the module for owner, in one table sorted by
//! text. A code of a module the foundation already holds is refused there, before the registry of
//! commands freezes; `error.list` reads the table.

use t3dd_base::{CodeList, EngineError, ErrorCode, ModuleName};
use t3dd_collections::{CONTENT_HASH_TEXT_BYTES, ContentHasher};

/// Every list of codes of the foundation the facade links, with who owns it: the crate, or the
/// module whose code the foundation writes (`link.interrupted`). The one place they are named.
pub(crate) const FOUNDATION_LISTS: &[(CodeOwner, &CodeList)] = &[
    (CodeOwner::Foundation("t3dd_base"), &t3dd_base::codes::LIST),
    (
        CodeOwner::Foundation("t3dd_alloc"),
        &t3dd_alloc::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_collections"),
        &t3dd_collections::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_journal"),
        &t3dd_journal::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_reflect"),
        &t3dd_reflect::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_settings"),
        &t3dd_settings::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_settings"),
        &t3dd_settings::codes::warnings::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_tasks"),
        &t3dd_tasks::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_tasks"),
        &t3dd_tasks::graph_codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_topology"),
        &t3dd_topology::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_command"),
        &t3dd_command::codes::LIST,
    ),
    // Written by the commands with the envelope of a link broken, which any host may give, the
    // module `link` present or not: its one owner in the table.
    (
        CodeOwner::Module(ModuleName("link")),
        &t3dd_command::codes::LINK_CODES,
    ),
    // Written by the commands, whose gate refuses a command of a module blocked with it.
    (
        CodeOwner::Foundation("t3dd_command"),
        &t3dd_command::codes::MODULE_CODES,
    ),
    (CodeOwner::Foundation("t3dd_ecs"), &t3dd_ecs::codes::LIST),
    (
        CodeOwner::Foundation("t3dd_module"),
        &t3dd_module::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_frame"),
        &t3dd_frame::conductor::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_frame"),
        &t3dd_frame::family::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_frame"),
        &t3dd_frame::interp::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_frame"),
        &t3dd_frame::publish::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_frame"),
        &t3dd_frame::service::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_frame"),
        &t3dd_frame::step::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_frame"),
        &t3dd_frame::track::codes::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_engine"),
        &crate::boot::error::LIST,
    ),
    (
        CodeOwner::Foundation("t3dd_engine"),
        &crate::run::role::LIST,
    ),
];

/// Who declares a code: a crate of the foundation, or a module — present, or one whose code the
/// foundation writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodeOwner {
    /// A crate of the foundation, by its name.
    Foundation(&'static str),
    /// A module, by its name: present, or the module `link`, whose code the foundation writes.
    Module(ModuleName),
}

impl CodeOwner {
    /// The name of the owner, as `error.list` says it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Foundation(name) => name,
            Self::Module(module) => module.0,
        }
    }
}

/// One code of the table.
pub(crate) struct CodeEntry {
    pub(crate) code: ErrorCode,
    /// Its description: the lines of its documentation, each without its leading blank.
    pub(crate) about: String,
    pub(crate) owner: CodeOwner,
}

/// The codes of a host, sorted by text, made once at the start and published with the registry
/// of commands.
pub(crate) struct CodeTable {
    entries: Vec<CodeEntry>,
    /// The version of the list: the hash of the texts in the order of the table.
    version: String,
}

/// The lines of `doc`, each without its leading blank, joined by a line break.
fn description(doc: &str) -> String {
    let mut about = String::with_capacity(doc.len());
    for (rank, line) in doc.lines().enumerate() {
        if rank > 0 {
            about.push('\n');
        }
        about.push_str(line.trim_start());
    }
    about
}

/// The description of the code at `rank` in `list`: its doc, line by line; empty for none.
fn about_of(list: &CodeList, rank: usize) -> String {
    list.about
        .get(rank)
        .map_or_else(String::new, |doc| description(doc))
}

impl CodeTable {
    /// The table of `foundation` and of the codes of `modules`, each module with its own lists,
    /// each code with its description.
    ///
    /// # Errors
    ///
    /// A code of a module the foundation already holds (`module.declared_twice`), the code, the
    /// module and the crate named: two modules that declare one code are refused before, by the
    /// merge of their declarations.
    pub(crate) fn build<'a>(
        foundation: &[(CodeOwner, &'static CodeList)],
        modules: impl Iterator<Item = (ModuleName, &'a [&'static CodeList])>,
    ) -> Result<Self, EngineError> {
        let mut entries: Vec<CodeEntry> = Vec::new();
        for &(owner, list) in foundation {
            for (rank, code) in list.codes.iter().enumerate() {
                entries.push(CodeEntry {
                    code: **code,
                    about: about_of(list, rank),
                    owner,
                });
            }
        }
        entries.sort_unstable_by(|left, right| left.code.as_str().cmp(right.code.as_str()));
        let foundation_count = entries.len();
        for (module, lists) in modules {
            for list in lists {
                for (rank, code) in list.codes.iter().enumerate() {
                    let found = entries[..foundation_count]
                        .binary_search_by(|entry| entry.code.as_str().cmp(code.as_str()));
                    if let Ok(at) = found {
                        return Err(taken_by_the_foundation(**code, module, entries[at].owner));
                    }
                    entries.push(CodeEntry {
                        code: **code,
                        about: about_of(list, rank),
                        owner: CodeOwner::Module(module),
                    });
                }
            }
        }
        entries.sort_by(|left, right| left.code.as_str().cmp(right.code.as_str()));
        let mut hasher = ContentHasher::new();
        for entry in &entries {
            hasher.update(entry.code.as_str().as_bytes());
            hasher.update(b"\n");
        }
        let mut text = [0_u8; CONTENT_HASH_TEXT_BYTES];
        hasher.finish().write_text(&mut text);
        Ok(Self {
            entries,
            version: String::from_utf8_lossy(&text).into_owned(),
        })
    }

    /// The codes of the table, sorted by text.
    pub(crate) fn entries(&self) -> &[CodeEntry] {
        &self.entries
    }

    /// The version of the list.
    pub(crate) fn version(&self) -> &str {
        &self.version
    }
}

/// The refusal of a code of `module` that the foundation holds: the message of two modules that
/// declare one name, the crate in place of the first module.
fn taken_by_the_foundation(code: ErrorCode, module: ModuleName, owner: CodeOwner) -> EngineError {
    let message = match owner {
        CodeOwner::Foundation(crate_name) => t3dd_base::message!(
            "the error code {code} is declared by the crate {first} and by the module {second}",
            code = code.as_str(),
            first = crate_name,
            second = module.0;
            hint = "give the error code of the module a name of its own"
        ),
        CodeOwner::Module(first) => t3dd_base::message!(
            "the error code {code} is written by the foundation for the module {first} and declared by the module {second}",
            code = code.as_str(),
            first = first.0,
            second = module.0;
            hint = "give the error code of the module a name of its own"
        ),
    };
    EngineError::new(t3dd_module::codes::DECLARED_TWICE, message)
}

#[cfg(test)]
mod tests {
    use t3dd_base::{CodeList, ErrorCode};

    use super::{CodeOwner, CodeTable};

    /// The description of a code is its documentation, each line without its leading blank.
    #[test]
    fn a_description_keeps_its_lines_without_their_blank() {
        static TWO_LINES: ErrorCode = ErrorCode::declare("demo.two_lines");
        static LIST: CodeList = CodeList {
            codes: &[&TWO_LINES],
            about: &[" First line.\n second line."],
        };
        let table = CodeTable::build(
            &[(CodeOwner::Foundation("demo"), &LIST)],
            core::iter::empty(),
        )
        .unwrap_or_else(|refused| panic!("{}", refused.code));
        assert_eq!(
            table.entries().first().map(|entry| entry.about.as_str()),
            Some("First line.\nsecond line.")
        );
    }
}

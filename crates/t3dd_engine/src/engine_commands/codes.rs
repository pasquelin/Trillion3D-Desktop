//! The table of the error codes of a host (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
//! every list of the foundation the facade links, named once here with its crate, merged at
//! the start with the codes of the program of the host, the kind of its host
//! for owner, and with those of the modules present, the module for owner, in one table sorted by
//! text. A code of the program the foundation already holds, or a code of a module the foundation
//! or the program already holds, is refused there, before the registry of commands freezes;
//! `error.list` reads the table.

use t3dd_base::{CodeList, EngineError, ErrorCode, HostKind, ModuleName};
use t3dd_collections::{CONTENT_HASH_TEXT_BYTES, ContentHasher};

/// Every list of codes of the foundation the facade links, with who owns it: the crate, or the
/// module whose code the foundation writes (`link.interrupted`). The one place they are named.
pub(crate) const FOUNDATION_LISTS: &[(CodeOwner, &CodeList)] = &[
    of_crate("t3dd_base", &t3dd_base::codes::LIST),
    of_crate("t3dd_alloc", &t3dd_alloc::codes::LIST),
    of_crate("t3dd_collections", &t3dd_collections::codes::LIST),
    of_crate("t3dd_journal", &t3dd_journal::codes::LIST),
    of_crate("t3dd_reflect", &t3dd_reflect::codes::LIST),
    of_crate("t3dd_settings", &t3dd_settings::codes::LIST),
    of_crate("t3dd_settings", &t3dd_settings::codes::warnings::LIST),
    of_crate("t3dd_tasks", &t3dd_tasks::codes::LIST),
    of_crate("t3dd_tasks", &t3dd_tasks::graph_codes::LIST),
    of_crate("t3dd_topology", &t3dd_topology::codes::LIST),
    of_crate("t3dd_command", &t3dd_command::codes::LIST),
    // Written by the commands with the envelope of a link broken, which any host may give, the
    // module `link` present or not: its one owner in the table.
    (
        CodeOwner::Module(t3dd_command::codes::LINK_CODES_OWNER),
        &t3dd_command::codes::LINK_CODES,
    ),
    // Written by the commands, whose gate refuses a command of a module blocked with it.
    of_crate("t3dd_command", &t3dd_command::codes::MODULE_CODES),
    of_crate("t3dd_ecs", &t3dd_ecs::codes::LIST),
    of_crate("t3dd_module", &t3dd_module::codes::LIST),
    // Written by the board of the modules, which opens the window of loading.
    of_crate("t3dd_module", &t3dd_module::codes::loading::LIST),
    of_crate("t3dd_frame", &t3dd_frame::conductor::codes::LIST),
    // Written by the commands of control: `frame.pause`, `frame.step`, `frame.resume`,
    // `frame.idle.check`.
    of_crate("t3dd_frame", &t3dd_frame::commands::control_codes::LIST),
    of_crate("t3dd_frame", &t3dd_frame::family::codes::LIST),
    of_crate("t3dd_frame", &t3dd_frame::interp::codes::LIST),
    // Given by the pairs of tracks, in a build that has them.
    of_crate("t3dd_frame", &t3dd_frame::pairing::codes::LIST),
    of_crate("t3dd_frame", &t3dd_frame::publish::codes::LIST),
    // Given by the tracks that go back, in a build that has them.
    of_crate("t3dd_frame", &t3dd_frame::resim::codes::LIST),
    of_crate("t3dd_frame", &t3dd_frame::service::codes::LIST),
    of_crate("t3dd_frame", &t3dd_frame::step::codes::LIST),
    of_crate("t3dd_frame", &t3dd_frame::track::codes::LIST),
    of_crate("t3dd_engine", &crate::boot::error::LIST),
    of_crate("t3dd_engine", &crate::run::role::LIST),
    of_crate("t3dd_engine", &crate::engine_commands::tracks::codes::LIST),
];

/// A list of codes owned by the crate of the foundation `name`.
const fn of_crate(name: &'static str, list: &'static CodeList) -> (CodeOwner, &'static CodeList) {
    (CodeOwner::Foundation(name), list)
}

/// Who declares a code: a crate of the foundation, the program of the host, or a module — present,
/// or one whose code the foundation writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodeOwner {
    /// A crate of the foundation, by its name.
    Foundation(&'static str),
    /// The program of the host, by the kind of its host (`editor` for the editor).
    Program(HostKind),
    /// A module, by its name: present, or the module `link`, whose code the foundation writes.
    Module(ModuleName),
}

impl CodeOwner {
    /// The name of the owner, as `error.list` says it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Foundation(name) => name,
            Self::Program(kind) => kind.as_str(),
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

/// Adds the codes of `lists`, each with its description, `owner` for owner, to `entries`, each
/// checked against the first `held` of them, sorted by text: a code they hold already is refused.
fn add_owned(
    entries: &mut Vec<CodeEntry>,
    held: usize,
    owner: CodeOwner,
    lists: &[&'static CodeList],
) -> Result<(), EngineError> {
    for list in lists {
        for (rank, code) in list.codes.iter().enumerate() {
            let found =
                entries[..held].binary_search_by(|entry| entry.code.as_str().cmp(code.as_str()));
            if let Ok(at) = found {
                return Err(declared_twice(**code, entries[at].owner, owner));
            }
            entries.push(CodeEntry {
                code: **code,
                about: about_of(list, rank),
                owner,
            });
        }
    }
    Ok(())
}

/// Fixed (structure): two codes side by side, what a code declared twice is once sorted.
const PAIR: usize = 2;

/// Sorts `entries` by text: the order of the table, and of the searches of `add_owned`.
fn sort_by_text(entries: &mut [CodeEntry]) {
    entries.sort_unstable_by(|left, right| left.code.as_str().cmp(right.code.as_str()));
}

impl CodeTable {
    /// The table of `foundation`, of the codes of the program of the host (`program`: the kind of
    /// its host and its lists) and of the codes of `modules`, each module with its own lists, each
    /// code with its description.
    ///
    /// # Errors
    ///
    /// A code of the program the foundation already holds, or a code of a module the foundation or
    /// the program already holds (`module.declared_twice`), the code and both owners named: two
    /// modules that declare one code, or one module that declares it twice, are refused before,
    /// by the merge of their declarations.
    pub(crate) fn build<'a>(
        foundation: &[(CodeOwner, &'static CodeList)],
        program: (HostKind, &[&'static CodeList]),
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
        sort_by_text(&mut entries);
        let (kind, program_lists) = program;
        let foundation_count = entries.len();
        add_owned(
            &mut entries,
            foundation_count,
            CodeOwner::Program(kind),
            program_lists,
        )?;
        // The codes of the program among those each module is checked against: one sort more when
        // it brings some, none otherwise.
        if !program_lists.is_empty() {
            sort_by_text(&mut entries);
            // A code two lists of the program declare, side by side once sorted.
            let twice = entries.windows(PAIR).find(|pair| {
                matches!(
                    (pair[0].owner, pair[1].owner),
                    (CodeOwner::Program(_), CodeOwner::Program(_))
                ) && pair[0].code.as_str() == pair[1].code.as_str()
            });
            if let Some(pair) = twice {
                return Err(declared_twice(pair[1].code, pair[0].owner, pair[1].owner));
            }
        }
        let held = entries.len();
        for (module, lists) in modules {
            add_owned(&mut entries, held, CodeOwner::Module(module), lists)?;
        }
        sort_by_text(&mut entries);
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

/// The refusal of a code of `second` — the program or a module — that `first` holds already: the
/// message of two modules that declare one name, each owner said as what it is, in the words of
/// the template (an argument of a message is kept short).
fn declared_twice(code: ErrorCode, first: CodeOwner, second: CodeOwner) -> EngineError {
    let by_the_program = matches!(second, CodeOwner::Program(_));
    let (code, second) = (code.as_str(), second.name());
    let message = match (first, by_the_program) {
        (CodeOwner::Foundation(first), false) => t3dd_base::message!(
            "the error code {code} is declared by the crate {first} and by the module {second}",
            code = code,
            first = first,
            second = second;
            hint = "give the error code of the module a name of its own"
        ),
        (CodeOwner::Foundation(first), true) => t3dd_base::message!(
            "the error code {code} is declared by the crate {first} and by the program {second}",
            code = code,
            first = first,
            second = second;
            hint = "give the error code of the program a name of its own"
        ),
        // Two lists of the program.
        (CodeOwner::Program(first), true) => t3dd_base::message!(
            "the error code {code} is declared twice by the program {first}",
            code = code,
            first = first.as_str();
            hint = "give each error code of the program one declaration"
        ),
        // A module only comes after the program.
        (CodeOwner::Program(first), false) => t3dd_base::message!(
            "the error code {code} is declared by the program {first} and by the module {second}",
            code = code,
            first = first.as_str(),
            second = second;
            hint = "give the error code of the module a name of its own"
        ),
        // A code the foundation writes for a module (`link.interrupted`).
        (CodeOwner::Module(first), false) => t3dd_base::message!(
            "the error code {code} is written by the foundation for the module {first} and declared by the module {second}",
            code = code,
            first = first.0,
            second = second;
            hint = "give the error code of the module a name of its own"
        ),
        (CodeOwner::Module(first), true) => t3dd_base::message!(
            "the error code {code} is written by the foundation for the module {first} and declared by the program {second}",
            code = code,
            first = first.0,
            second = second;
            hint = "give the error code of the program a name of its own"
        ),
    };
    EngineError::new(t3dd_module::codes::DECLARED_TWICE, message)
}

#[cfg(test)]
mod tests {
    use t3dd_base::{CodeList, ErrorCode, HostKind};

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
            (HostKind::Tool, &[]),
            core::iter::empty(),
        )
        .unwrap_or_else(|refused| panic!("{}", refused.code));
        assert_eq!(
            table.entries().first().map(|entry| entry.about.as_str()),
            Some("First line.\nsecond line.")
        );
    }

    /// A code two lists of the program declare refuses the table (`module.declared_twice`), the
    /// program named. Fault posed: the lists of the program checked against the foundation only →
    /// the code twice in the table.
    #[test]
    fn a_code_two_lists_of_the_program_declare_is_refused() {
        static ONCE: ErrorCode = ErrorCode::declare("demo.once");
        static FOUNDATION: CodeList = CodeList {
            codes: &[&ONCE],
            about: &[" A code of the foundation."],
        };
        static TWICE: ErrorCode = ErrorCode::declare("demo.twice");
        static FIRST: CodeList = CodeList {
            codes: &[&TWICE],
            about: &[" A code of the program."],
        };
        static SECOND: CodeList = CodeList {
            codes: &[&TWICE],
            about: &[" The same code, again."],
        };
        let refused = CodeTable::build(
            &[(CodeOwner::Foundation("demo"), &FOUNDATION)],
            (HostKind::Editor, &[&FIRST, &SECOND]),
            core::iter::empty(),
        )
        .err()
        .unwrap_or_else(|| panic!("a code declared twice by the program is refused"));
        assert_eq!(refused.code, t3dd_module::codes::DECLARED_TWICE);
        let text = crate::error_text(&refused);
        assert!(text.contains("twice by the program editor"), "{text}");
    }
}

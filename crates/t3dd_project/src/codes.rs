//! The error codes of the domain `project`, owned by the `t3dd` tool, whose `project.*`
//! commands this crate answers.

use t3dd_base::ErrorCode;

t3dd_base::error_code!(
    /// A file of the project could not be read or written.
    pub IO_FAILED = "project.io_failed"
);
t3dd_base::error_code!(
    /// The manifest of the game cannot be read as a manifest, or a key has the wrong type.
    pub MANIFEST_INVALID = "project.manifest_invalid"
);
t3dd_base::error_code!(
    /// The catalogue of the engine's modules, or the manifest of a module crate, is not in
    /// the form the catalogue takes.
    pub CATALOG_INVALID = "project.catalog_invalid"
);
t3dd_base::error_code!(
    /// A module the catalogue of the engine does not hold.
    pub MODULE_UNKNOWN = "project.module_unknown"
);
t3dd_base::error_code!(
    /// A module the project does not take.
    pub MODULE_NOT_TAKEN = "project.module_not_taken"
);
t3dd_base::error_code!(
    /// A module the project already takes, with another mark: `project.module.set` changes
    /// a mark.
    pub MODULE_TAKEN_WITH_OTHER_MARK = "project.module_taken_with_other_mark"
);
t3dd_base::error_code!(
    /// A module that taken modules require: removed only with `cascade`.
    pub MODULE_REQUIRED = "project.module_required"
);
t3dd_base::error_code!(
    /// A module kept in more outputs than a module it requires.
    pub ONLY_IN_WIDENS = "project.only_in_widens"
);
t3dd_base::error_code!(
    /// A mark other than `all`, `test` or `development`.
    pub ONLY_IN_INVALID = "project.only_in_invalid"
);
t3dd_base::error_code!(
    /// A filter of the module list other than `taken`, `not_taken`, `default` or
    /// `suggested`.
    pub FILTER_INVALID = "project.filter_invalid"
);
t3dd_base::error_code!(
    /// A domain of commands owned by two modules of the catalogue.
    pub DOMAIN_OWNED_TWICE = "project.domain_owned_twice"
);
t3dd_base::error_code!(
    /// A program the tool runs (`cargo`, `rustc`, `git`) could not start or failed.
    pub PROGRAM_FAILED = "project.program_failed"
);
t3dd_base::error_code!(
    /// A program the tool runs printed what the tool cannot read.
    pub PROGRAM_OUTPUT_INVALID = "project.program_output_invalid"
);
t3dd_base::error_code!(
    /// The generated module list no longer matches the graph of the game.
    pub LIST_STALE = "project.list_stale"
);
t3dd_base::error_code!(
    /// No build mark in a binary.
    pub MARK_ABSENT = "project.mark_absent"
);
t3dd_base::error_code!(
    /// Several different build marks in one binary.
    pub MARK_AMBIGUOUS = "project.mark_ambiguous"
);
t3dd_base::error_code!(
    /// A build mark that does not follow its format.
    pub MARK_INVALID = "project.mark_invalid"
);
t3dd_base::error_code!(
    /// A binary built with options the generated list had no variant for.
    pub MARK_UNGENERATED = "project.mark_ungenerated"
);
t3dd_base::error_code!(
    /// A binary whose build mark does not match the graph Cargo resolves for its options.
    pub PRESENCE_MISMATCH = "project.presence_mismatch"
);
t3dd_base::error_code!(
    /// A project already exists where one is to be created.
    pub ALREADY_EXISTS = "project.already_exists"
);
t3dd_base::error_code!(
    /// A name that cannot name a package of Cargo.
    pub NAME_INVALID = "project.name_invalid"
);
t3dd_base::error_code!(
    /// Git LFS is not installed: the rest of the preparation is done, the heavy files are
    /// not yet stored apart.
    pub VCS_LFS_MISSING = "project.vcs_lfs_missing"
);

t3dd_base::error_code!(
    /// The options of a game make more sets of features that change its graph than
    /// `project.build_mark.max_variants` allows.
    pub TOO_MANY_BUILD_VARIANTS = "project.too_many_build_variants"
);
t3dd_base::error_code!(
    /// A module the game links only through another crate: its code cannot name it.
    pub MODULE_INDIRECT = "project.module_indirect"
);

t3dd_base::error_code!(
    /// Any other error of the step of git of a creation than git not found: the project is
    /// made, not prepared for it.
    pub VCS_UNAVAILABLE = "project.vcs_unavailable"
);
t3dd_base::error_code!(
    /// Git LFS could not install itself in the repository (a hook of another tool is
    /// there): the rest is done.
    pub VCS_LFS_INSTALL_FAILED = "project.vcs_lfs_install_failed"
);
t3dd_base::error_code!(
    /// A file a new project would write is already there.
    pub PROJECT_FILE_EXISTS = "project.file_exists"
);
t3dd_base::error_code!(
    /// The program of the version control system cannot be started: not installed, or
    /// `project.vcs.program` names nothing.
    pub VCS_PROGRAM_MISSING = "project.vcs_program_missing"
);
t3dd_base::error_code!(
    /// A value the build mark would hold (a feature, a target, a module) has a character
    /// the mark cannot write.
    pub MARK_VALUE_UNWRITABLE = "project.mark_value_unwritable"
);
t3dd_base::error_code!(
    /// The build mark of a binary names another target than the project's.
    pub MARK_OTHER_TARGET = "project.mark_other_target"
);
t3dd_base::error_code!(
    /// The allocator the project chooses has no build on its target, or needs an option of
    /// the crate of the allocator the game does not turn on.
    pub ALLOCATOR_UNAVAILABLE = "project.allocator_unavailable"
);

t3dd_base::error_code!(
    /// The list made from a copy of a new game apart could not be made again on the game
    /// itself: the project is made, its list may not fit it.
    pub LIST_NOT_REGENERATED = "project.list_not_regenerated"
);
t3dd_base::error_code!(
    /// Another creation of the same game is running.
    pub CREATION_RUNNING = "project.creation_running"
);
t3dd_base::error_code!(
    /// A manifest edit would make a key name two packages, or a feature of the game that
    /// only turned on a dependency would be left naming nothing.
    pub MANIFEST_CONFLICT = "project.manifest_conflict"
);
t3dd_base::error_code!(
    /// The module a game declares in its own manifest takes the name of a module of the
    /// engine.
    pub MODULE_NAME_TAKEN = "project.module_name_taken"
);
t3dd_base::error_code!(
    /// The module a game declares in its own manifest takes a domain of commands that another
    /// owns: the foundation, the tool, the tooling, a module of the engine it is reserved for,
    /// or a module of the catalogue.
    pub MODULE_DOMAIN_TAKEN = "project.module_domain_taken"
);
t3dd_base::error_code!(
    /// A command that takes, leaves or marks a module of the engine was given the module the
    /// game declares in its own manifest, which is in every output and changes there.
    pub GAME_MODULE_FIXED = "project.game_module_fixed"
);

/// Every code that this crate declares.
pub static ALL: &[&ErrorCode] = &[
    &IO_FAILED,
    &MANIFEST_INVALID,
    &CATALOG_INVALID,
    &MODULE_UNKNOWN,
    &MODULE_NOT_TAKEN,
    &MODULE_TAKEN_WITH_OTHER_MARK,
    &MODULE_REQUIRED,
    &ONLY_IN_WIDENS,
    &ONLY_IN_INVALID,
    &FILTER_INVALID,
    &DOMAIN_OWNED_TWICE,
    &PROGRAM_FAILED,
    &PROGRAM_OUTPUT_INVALID,
    &LIST_STALE,
    &MARK_ABSENT,
    &MARK_AMBIGUOUS,
    &MARK_INVALID,
    &MARK_UNGENERATED,
    &PRESENCE_MISMATCH,
    &ALREADY_EXISTS,
    &NAME_INVALID,
    &VCS_LFS_MISSING,
    &TOO_MANY_BUILD_VARIANTS,
    &MODULE_INDIRECT,
    &VCS_UNAVAILABLE,
    &VCS_LFS_INSTALL_FAILED,
    &PROJECT_FILE_EXISTS,
    &VCS_PROGRAM_MISSING,
    &MARK_VALUE_UNWRITABLE,
    &MARK_OTHER_TARGET,
    &ALLOCATOR_UNAVAILABLE,
    &LIST_NOT_REGENERATED,
    &CREATION_RUNNING,
    &MANIFEST_CONFLICT,
    &MODULE_NAME_TAKEN,
    &MODULE_DOMAIN_TAKEN,
    &GAME_MODULE_FIXED,
];

#[cfg(test)]
mod tests {
    use super::ALL;

    #[test]
    fn project_codes_are_distinct_and_in_their_domain() {
        t3dd_base::test_support::codes_are_distinct_in(ALL, "project");
    }
}

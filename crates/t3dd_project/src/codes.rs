//! The error codes of the domain `project`, owned by the `t3dd` tool, whose `project.*`
//! commands this crate answers. No host registers them (no host links this crate): the
//! codes alone are listed, in `ALL`, without the descriptions a registry would show.

t3dd_base::error_codes! {
    codes ALL;
    /// A file of the project could not be read or written.
    pub IO_FAILED = "project.io_failed";
    /// The manifest of the game cannot be read as a manifest, or a key has the wrong type.
    pub MANIFEST_INVALID = "project.manifest_invalid";
    /// The catalogue of the engine's modules, or the manifest of a module crate, is not in
    /// the form the catalogue takes.
    pub CATALOG_INVALID = "project.catalog_invalid";
    /// A module the catalogue of the engine does not hold.
    pub MODULE_UNKNOWN = "project.module_unknown";
    /// A module the project does not take.
    pub MODULE_NOT_TAKEN = "project.module_not_taken";
    /// A module the project already takes, with another mark: `project.module.set` changes
    /// a mark.
    pub MODULE_TAKEN_WITH_OTHER_MARK = "project.module_taken_with_other_mark";
    /// A module that taken modules require: removed only with `cascade`.
    pub MODULE_REQUIRED = "project.module_required";
    /// A module kept in more outputs than a module it requires.
    pub ONLY_IN_WIDENS = "project.only_in_widens";
    /// A mark other than `all`, `test` or `development`.
    pub ONLY_IN_INVALID = "project.only_in_invalid";
    /// A filter of the module list other than `taken`, `not_taken`, `default` or
    /// `suggested`.
    pub FILTER_INVALID = "project.filter_invalid";
    /// A domain of commands owned by two modules of the catalogue.
    pub DOMAIN_OWNED_TWICE = "project.domain_owned_twice";
    /// A program the tool runs (`cargo`, `rustc`, `git`) could not start or failed.
    pub PROGRAM_FAILED = "project.program_failed";
    /// A program the tool runs printed what the tool cannot read.
    pub PROGRAM_OUTPUT_INVALID = "project.program_output_invalid";
    /// The generated module list no longer matches the graph of the game.
    pub LIST_STALE = "project.list_stale";
    /// No build mark in a binary.
    pub MARK_ABSENT = "project.mark_absent";
    /// Several different build marks in one binary.
    pub MARK_AMBIGUOUS = "project.mark_ambiguous";
    /// A build mark that does not follow its format.
    pub MARK_INVALID = "project.mark_invalid";
    /// A binary built with options the generated list had no variant for.
    pub MARK_UNGENERATED = "project.mark_ungenerated";
    /// A binary whose build mark does not match the graph Cargo resolves for its options.
    pub PRESENCE_MISMATCH = "project.presence_mismatch";
    /// A project already exists where one is to be created.
    pub ALREADY_EXISTS = "project.already_exists";
    /// A name that cannot name a package of Cargo.
    pub NAME_INVALID = "project.name_invalid";
    /// Git LFS is not installed: the rest of the preparation is done, the heavy files are
    /// not yet stored apart.
    pub VCS_LFS_MISSING = "project.vcs_lfs_missing";
    /// The options of a game make more sets of features that change its graph than
    /// `project.build_mark.max_variants` allows.
    pub TOO_MANY_BUILD_VARIANTS = "project.too_many_build_variants";
    /// A module the game links only through another crate: its code cannot name it.
    pub MODULE_INDIRECT = "project.module_indirect";
    /// Any other error of the step of git of a creation than git not found: the project is
    /// made, not prepared for it.
    pub VCS_UNAVAILABLE = "project.vcs_unavailable";
    /// Git LFS could not install itself in the repository (a hook of another tool is
    /// there): the rest is done.
    pub VCS_LFS_INSTALL_FAILED = "project.vcs_lfs_install_failed";
    /// A file a new project would write is already there.
    pub PROJECT_FILE_EXISTS = "project.file_exists";
    /// The program of the version control system cannot be started: not installed, or
    /// `project.vcs.program` names nothing.
    pub VCS_PROGRAM_MISSING = "project.vcs_program_missing";
    /// A value the build mark would hold (a feature, a target, a module) has a character
    /// the mark cannot write.
    pub MARK_VALUE_UNWRITABLE = "project.mark_value_unwritable";
    /// The build mark of a binary names another target than the project's.
    pub MARK_OTHER_TARGET = "project.mark_other_target";
    /// The allocator the project chooses has no build on its target, or needs an option of
    /// the crate of the allocator the game does not turn on.
    pub ALLOCATOR_UNAVAILABLE = "project.allocator_unavailable";
    /// The list made from a copy of a new game apart could not be made again on the game
    /// itself: the project is made, its list may not fit it.
    pub LIST_NOT_REGENERATED = "project.list_not_regenerated";
    /// Another creation of the same game is running.
    pub CREATION_RUNNING = "project.creation_running";
    /// The lock file of a creation stayed held by another program at every try: a backup, a
    /// synchronization, an antivirus.
    pub LOCK_FILE_HELD = "project.lock_file_held";
    /// A manifest edit would make a key name two packages, or a feature of the game that
    /// only turned on a dependency would be left naming nothing.
    pub MANIFEST_CONFLICT = "project.manifest_conflict";
    /// The module a game declares in its own manifest takes the name of a module of the
    /// engine.
    pub MODULE_NAME_TAKEN = "project.module_name_taken";
    /// The module a game declares in its own manifest takes a domain of commands that another
    /// owns: the foundation, the tool, the tooling, a module of the engine it is reserved for,
    /// or a module of the catalogue.
    pub MODULE_DOMAIN_TAKEN = "project.module_domain_taken";
    /// A command that takes, leaves or marks a module of the engine was given the module the
    /// game declares in its own manifest, which is in every output and changes there.
    pub GAME_MODULE_FIXED = "project.game_module_fixed";
}

#[cfg(test)]
mod tests {
    use super::ALL;

    #[test]
    fn project_codes_are_distinct_and_in_their_domain() {
        t3dd_base::test_support::codes_are_distinct_in(ALL, "project");
    }
}

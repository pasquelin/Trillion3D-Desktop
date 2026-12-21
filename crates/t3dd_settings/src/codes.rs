//! The codes of the domain `setting`, owned by this crate: the refusals and the typed
//! warnings of `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9. A closed list: a code never changes meaning.

t3dd_base::error_codes! {
    /// No setting of this name, nor a former name of one.
    pub UNKNOWN = "setting.unknown";
    /// The setting does not admit a value from this source.
    pub SOURCE_NOT_ALLOWED = "setting.source_not_allowed";
    /// A shipped game writes only the settings declared for the player.
    pub NOT_WRITABLE_BY_PLAYER = "setting.not_writable_by_player";
    /// A value of another kind than the setting holds; never converted.
    pub WRONG_TYPE = "setting.wrong_type";
    /// A number outside the declared bounds.
    pub OUT_OF_RANGE = "setting.out_of_range";
    /// A choice outside the variants of the setting.
    pub NOT_IN_CHOICES = "setting.not_in_choices";
    /// A value beyond a limit of the device.
    pub BEYOND_DEVICE_LIMIT = "setting.beyond_device_limit";
    /// A setting fixed by the build: it changes through the configuration of the build.
    pub BUILD_TIME = "setting.build_time";
    /// The check of the set refuses the combination the write would make.
    pub INVALID_COMBINATION = "setting.invalid_combination";
    /// A text longer than its bounds or than `setting.max_text_bytes`.
    pub TEXT_TOO_LONG = "setting.text_too_long";
    /// A list longer than its bounds or than `setting.max_list_items`.
    pub LIST_TOO_LONG = "setting.list_too_long";
    /// A track address on a setting that has no value per track.
    pub NOT_PER_TRACK = "setting.not_per_track";
    /// A track address that names no live track.
    pub UNKNOWN_TRACK = "setting.unknown_track";
    /// An address badly written after the `@` of a name of setting that exists
    /// (`name@world`, `name@output:stage`, `name@user:profile`).
    pub ADDRESS_INVALID = "setting.address_invalid";
    /// An output address on a setting that has no value per output.
    pub NOT_PER_OUTPUT = "setting.not_per_output";
    /// An output address that names no live output.
    pub UNKNOWN_OUTPUT = "setting.unknown_output";
    /// A user address on a setting that has no value per user profile.
    pub NOT_PER_USER = "setting.not_per_user";
    /// A user address that names no live user profile.
    pub UNKNOWN_USER = "setting.unknown_user";
    /// A cycle between a derived default and a derived fact.
    pub FACT_CYCLE = "setting.fact_cycle";
    /// A cycle between derived defaults of settings, or through the selector of a group,
    /// without a derived fact.
    pub DEFAULT_CYCLE = "setting.default_cycle";
    /// A user profile created when it is live already: its file is not written again.
    pub USER_PROFILE_EXISTS = "setting.user_exists";
    /// A file that changed its shape (profiles, platforms) came without its shape compiled
    /// off the frame: its values apply, its profiles and its order of platforms do not.
    pub SHAPE_NOT_COMPILED = "setting.shape_not_compiled";
    /// A profile, or the parent of a profile, that no file declares.
    pub PROFILE_UNKNOWN = "setting.profile_unknown";
    /// A chain of parents that comes back to a profile of the chain.
    pub PROFILE_CYCLE = "setting.profile_cycle";
    /// A chain of parents longer than `setting.max_profile_depth`.
    pub PROFILE_TOO_DEEP = "setting.profile_too_deep";
    /// Two free profiles set the same setting, and neither says it comes after the other.
    pub PROFILE_OVERLAP = "setting.profile_overlap";
    /// A profile sets a setting outside the group of its selector.
    pub PROFILE_OUTSIDE_GROUP = "setting.profile_outside_group";
    /// A profile sets a setting marked `admin`, which takes no value from a profile: it is
    /// written in the player's file, the session, `--set`, or by a command.
    pub PROFILE_ADMIN_SETTING = "setting.profile_admin_setting";
    /// Two profiles of the same name for the same selector, in the same layer of files.
    pub PROFILE_EXISTS = "setting.profile_exists";
    /// A profile still chosen by a source or extended by another profile.
    pub PROFILE_IN_USE = "setting.profile_in_use";
    /// A platform file that the order of the project does not list.
    pub PLATFORM_NOT_LISTED = "setting.platform_not_listed";
    /// A platform listed by the project without a file.
    pub PLATFORM_UNKNOWN = "setting.platform_unknown";
    /// Two platform files of the same name.
    pub PLATFORM_EXISTS = "setting.platform_exists";
    /// A fact that the engine does not know.
    pub FACT_UNKNOWN = "setting.fact_unknown";
    /// A file that cannot be read as a file of settings.
    pub FILE_INVALID = "setting.file_invalid";
    /// A file written by a newer engine: neither read nor written.
    pub FILE_VERSION_TOO_NEW = "setting.file_version_too_new";
    /// A file whose extension is neither `.toml` nor `.json`.
    pub FILE_FORMAT_UNKNOWN = "setting.file_format_unknown";
    /// An argument of the command line written wrong: a flag without its value, a value
    /// without `name=`, a value that begins with a byte-order mark.
    pub ARGUMENT_INVALID = "setting.argument_invalid";
    /// A build that reads no author file (`setting.author_files` is off).
    pub AUTHOR_FILES_ABSENT = "setting.author_files_absent";
    /// A command aimed at the source for all the projects (shown « Global ») where it does not
    /// exist: a host of another profile than development, or `setting.all_projects_file` empty.
    /// Nothing is written, read or swapped.
    pub ALL_PROJECTS_ABSENT = "setting.all_projects_absent";
    /// The value of a `simulation` setting of a track that does not decide is imposed by the
    /// track that does (DEC-136).
    pub IMPOSED_BY_AUTHORITY = "setting.imposed_by_authority";
    /// A file of the author was written, then its pose refused: the state changed in between.
    /// The line stays in the file, read as a refused line; `backup.restore` gives the former
    /// file back.
    pub WRITTEN_NOT_APPLIED = "setting.written_not_applied";
}

/// The typed warnings of the domain: a write that is done, with something to know.
pub mod warnings {

    t3dd_base::error_codes! {
        /// The value is posed, but a stronger position wins, or another setting of its set
        /// whose value acts in its place (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
        pub MASKED = "setting.masked";
        /// The value written acts in place of the value of another setting of its set, which
        /// keeps its value but no longer acts (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
        pub OUTWEIGHS = "setting.outweighs";
        /// The value was brought within a limit of the device.
        pub CLAMPED = "setting.clamped";
        /// The module of the setting is off: the value takes effect when it starts.
        pub MODULE_OFF = "setting.module_off";
        /// The value waits for its target to reload.
        pub PENDING_RELOAD = "setting.pending_reload";
        /// A value of the session for a setting that takes effect at the restart of the host:
        /// it is lost at the close, before it acts.
        pub LOST_AT_CLOSE = "setting.lost_at_close";
        /// An entry of a module absent from the project, kept and not applied.
        pub MODULE_ABSENT_KEPT = "setting.module_absent_kept";
        /// A profile of the project replaces a profile of the engine of the same name.
        pub PROFILE_REPLACED = "setting.profile_replaced";
        /// A derived default gave a value out of its bounds: it was brought within them.
        pub DERIVED_OUT_OF_BOUNDS = "setting.derived_out_of_bounds";
        /// A platform file whose conditions name the device only by its name.
        pub PLATFORM_MATCHES_BY_NAME_ONLY = "setting.platform_matches_by_name_only";
        /// The file changed on the disk without being read again: the change was computed
        /// against the text read, every name of both texts taken as changed.
        pub FILE_CHANGED_ON_DISK = "setting.file_changed_on_disk";
        /// A file of the player changed in the registry while it was read again or migrated:
        /// it was not taken in, the most recent change wins and its write stays due.
        pub CHANGED_DURING_READ = "setting.changed_during_read";
    }
}

/// Fixed (format): what a build without the files of the author says of them, with
/// [`AUTHOR_FILES_ABSENT`], wherever it refuses one: an argument, a command, a file.
pub(crate) const AUTHOR_FILES_ABSENT_TEXT: &str = t3dd_base::joined_text!(
    "this build reads no author file (",
    crate::RegistrySettings::AUTHOR_FILES_NAME,
    " = false); the player file is the only settings file"
);

/// What a refusal [`WRONG_TYPE`] says of `target`, the name of its setting, wherever a value of
/// another kind is refused: a command, an argument of the command line.
pub(crate) fn wrong_type_text(target: &str) -> String {
    format!("{target}: a value it does not hold")
}

/// The hint of [`OUT_OF_RANGE`] when a module refuses settings whose values give it no size:
/// only a host that gives values the registry did not check reaches it, and each of the
/// settings the message names is to be brought within its bounds.
pub const OUT_OF_BOUNDS_HINT: &str = "give each setting a value within its bounds";

/// What a host without the source for all the projects says of it, with
/// [`ALL_PROJECTS_ABSENT`], wherever a command, a swap or the freeze refuses it: the one reason
/// that holds, its profile named when it is that (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`,
/// point 8). A host of a profile that reads the file has no such source only when
/// `setting.all_projects_file` is empty, its one other value refused by its check.
pub(crate) fn all_projects_absent_text(profile: t3dd_base::HostProfile) -> String {
    if crate::decl::Source::AllProjects.read_by(profile) {
        String::from(t3dd_base::joined_text!(
            "this host reads no all-projects file: ",
            crate::commands::FileSettings::ALL_PROJECTS_FILE_NAME,
            " is empty"
        ))
    } else {
        format!(
            "this host reads no all-projects file: its profile is {}, not development",
            profile.as_str()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{ALL, warnings};

    #[test]
    fn codes_are_distinct_and_in_their_domain() {
        let every: Vec<_> = ALL.iter().chain(warnings::ALL).copied().collect();
        t3dd_base::test_support::codes_are_distinct_in(&every, "setting");
    }
}

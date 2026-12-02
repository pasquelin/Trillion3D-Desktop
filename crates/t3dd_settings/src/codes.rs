//! The codes of the domain `setting`, owned by this crate: the refusals and the typed
//! warnings of `docs/design/reglages.md` §9. A closed list: a code never changes meaning.

use t3dd_base::ErrorCode;

t3dd_base::error_code!(
    /// No setting of this name, nor a former name of one.
    pub UNKNOWN = "setting.unknown"
);
t3dd_base::error_code!(
    /// The setting does not admit a value from this source.
    pub SOURCE_NOT_ALLOWED = "setting.source_not_allowed"
);
t3dd_base::error_code!(
    /// A shipped game writes only the settings declared for the player.
    pub NOT_WRITABLE_BY_PLAYER = "setting.not_writable_by_player"
);
t3dd_base::error_code!(
    /// A value of another kind than the setting holds; never converted.
    pub WRONG_TYPE = "setting.wrong_type"
);
t3dd_base::error_code!(
    /// A number outside the declared bounds.
    pub OUT_OF_RANGE = "setting.out_of_range"
);
t3dd_base::error_code!(
    /// A choice outside the variants of the setting.
    pub NOT_IN_CHOICES = "setting.not_in_choices"
);
t3dd_base::error_code!(
    /// A value beyond a limit of the device.
    pub BEYOND_DEVICE_LIMIT = "setting.beyond_device_limit"
);
t3dd_base::error_code!(
    /// A setting fixed by the build: it changes through the configuration of the build.
    pub BUILD_TIME = "setting.build_time"
);
t3dd_base::error_code!(
    /// The check of the set refuses the combination the write would make.
    pub INVALID_COMBINATION = "setting.invalid_combination"
);
t3dd_base::error_code!(
    /// A text longer than its bounds or than `setting.max_text_bytes`.
    pub TEXT_TOO_LONG = "setting.text_too_long"
);
t3dd_base::error_code!(
    /// A list longer than its bounds or than `setting.max_list_items`.
    pub LIST_TOO_LONG = "setting.list_too_long"
);
t3dd_base::error_code!(
    /// A track address on a setting that has no value per track.
    pub NOT_PER_TRACK = "setting.not_per_track"
);
t3dd_base::error_code!(
    /// An address badly written after the `@` of a name of setting that exists
    /// (`name@world`, `name@output:stage`, `name@user:profile`).
    pub ADDRESS_INVALID = "setting.address_invalid"
);
t3dd_base::error_code!(
    /// A track address that names no live track.
    pub UNKNOWN_TRACK = "setting.unknown_track"
);
t3dd_base::error_code!(
    /// An output address on a setting that has no value per output.
    pub NOT_PER_OUTPUT = "setting.not_per_output"
);
t3dd_base::error_code!(
    /// An output address that names no live output.
    pub UNKNOWN_OUTPUT = "setting.unknown_output"
);
t3dd_base::error_code!(
    /// A user address on a setting that has no value per user profile.
    pub NOT_PER_USER = "setting.not_per_user"
);
t3dd_base::error_code!(
    /// A user address that names no live user profile.
    pub UNKNOWN_USER = "setting.unknown_user"
);
t3dd_base::error_code!(
    /// A cycle between a derived default and a derived fact.
    pub FACT_CYCLE = "setting.fact_cycle"
);
t3dd_base::error_code!(
    /// A file that changed its shape (profiles, platforms) came without its shape compiled
    /// off the frame: its values apply, its profiles and its order of platforms do not.
    pub SHAPE_NOT_COMPILED = "setting.shape_not_compiled"
);
t3dd_base::error_code!(
    /// A user profile created when it is live already: its file is not written again.
    pub USER_PROFILE_EXISTS = "setting.user_exists"
);
t3dd_base::error_code!(
    /// A cycle between derived defaults of settings, or through the selector of a group,
    /// without a derived fact.
    pub DEFAULT_CYCLE = "setting.default_cycle"
);
t3dd_base::error_code!(
    /// A profile, or the parent of a profile, that no file declares.
    pub PROFILE_UNKNOWN = "setting.profile_unknown"
);
t3dd_base::error_code!(
    /// A chain of parents that comes back to a profile of the chain.
    pub PROFILE_CYCLE = "setting.profile_cycle"
);
t3dd_base::error_code!(
    /// A chain of parents longer than `setting.max_profile_depth`.
    pub PROFILE_TOO_DEEP = "setting.profile_too_deep"
);
t3dd_base::error_code!(
    /// Two free profiles set the same setting, and neither says it comes after the other.
    pub PROFILE_OVERLAP = "setting.profile_overlap"
);
t3dd_base::error_code!(
    /// A profile sets a setting outside the group of its selector.
    pub PROFILE_OUTSIDE_GROUP = "setting.profile_outside_group"
);
t3dd_base::error_code!(
    /// A profile sets a setting marked `admin`, which takes no value from a profile: it is
    /// written in the player's file, the session, `--set`, or by a command.
    pub PROFILE_ADMIN_SETTING = "setting.profile_admin_setting"
);
t3dd_base::error_code!(
    /// Two profiles of the same name for the same selector, in the same layer of files.
    pub PROFILE_EXISTS = "setting.profile_exists"
);
t3dd_base::error_code!(
    /// A profile still chosen by a source or extended by another profile.
    pub PROFILE_IN_USE = "setting.profile_in_use"
);
t3dd_base::error_code!(
    /// A platform file that the order of the project does not list.
    pub PLATFORM_NOT_LISTED = "setting.platform_not_listed"
);
t3dd_base::error_code!(
    /// A platform listed by the project without a file.
    pub PLATFORM_UNKNOWN = "setting.platform_unknown"
);
t3dd_base::error_code!(
    /// Two platform files of the same name.
    pub PLATFORM_EXISTS = "setting.platform_exists"
);
t3dd_base::error_code!(
    /// A fact that the engine does not know.
    pub FACT_UNKNOWN = "setting.fact_unknown"
);
t3dd_base::error_code!(
    /// A file that cannot be read as a file of settings.
    pub FILE_INVALID = "setting.file_invalid"
);
t3dd_base::error_code!(
    /// A file written by a newer engine: neither read nor written.
    pub FILE_VERSION_TOO_NEW = "setting.file_version_too_new"
);
t3dd_base::error_code!(
    /// A file whose extension is neither `.toml` nor `.json`.
    pub FILE_FORMAT_UNKNOWN = "setting.file_format_unknown"
);
t3dd_base::error_code!(
    /// An argument of the command line written wrong: a flag without its value, a value
    /// without `name=`, a value that begins with a byte-order mark.
    pub ARGUMENT_INVALID = "setting.argument_invalid"
);
t3dd_base::error_code!(
    /// A build that reads no author file (`setting.author_files` is off).
    pub AUTHOR_FILES_ABSENT = "setting.author_files_absent"
);
t3dd_base::error_code!(
    /// The value of a `simulation` setting of a track that does not decide is imposed by the
    /// track that does (DEC-136).
    pub IMPOSED_BY_AUTHORITY = "setting.imposed_by_authority"
);
t3dd_base::error_code!(
    /// A file of the author was written, then its pose refused: the state changed in between.
    /// The line stays in the file, read as a refused line; `backup.restore` gives the former
    /// file back.
    pub WRITTEN_NOT_APPLIED = "setting.written_not_applied"
);

/// Every code of refusal of the domain.
pub static ALL: &[&ErrorCode] = &[
    &UNKNOWN,
    &SOURCE_NOT_ALLOWED,
    &NOT_WRITABLE_BY_PLAYER,
    &WRONG_TYPE,
    &OUT_OF_RANGE,
    &NOT_IN_CHOICES,
    &BEYOND_DEVICE_LIMIT,
    &BUILD_TIME,
    &INVALID_COMBINATION,
    &TEXT_TOO_LONG,
    &LIST_TOO_LONG,
    &NOT_PER_TRACK,
    &UNKNOWN_TRACK,
    &ADDRESS_INVALID,
    &NOT_PER_OUTPUT,
    &UNKNOWN_OUTPUT,
    &NOT_PER_USER,
    &UNKNOWN_USER,
    &FACT_CYCLE,
    &DEFAULT_CYCLE,
    &USER_PROFILE_EXISTS,
    &SHAPE_NOT_COMPILED,
    &PROFILE_UNKNOWN,
    &PROFILE_CYCLE,
    &PROFILE_TOO_DEEP,
    &PROFILE_OVERLAP,
    &PROFILE_OUTSIDE_GROUP,
    &PROFILE_ADMIN_SETTING,
    &PROFILE_EXISTS,
    &PROFILE_IN_USE,
    &PLATFORM_NOT_LISTED,
    &PLATFORM_UNKNOWN,
    &PLATFORM_EXISTS,
    &FACT_UNKNOWN,
    &FILE_INVALID,
    &FILE_VERSION_TOO_NEW,
    &FILE_FORMAT_UNKNOWN,
    &ARGUMENT_INVALID,
    &AUTHOR_FILES_ABSENT,
    &IMPOSED_BY_AUTHORITY,
    &WRITTEN_NOT_APPLIED,
];

/// The typed warnings of the domain: a write that is done, with something to know.
pub mod warnings {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// The value is posed, but a stronger position wins.
        pub MASKED = "setting.masked"
    );
    t3dd_base::error_code!(
        /// The value was brought within a limit of the device.
        pub CLAMPED = "setting.clamped"
    );
    t3dd_base::error_code!(
        /// The module of the setting is off: the value takes effect when it starts.
        pub MODULE_OFF = "setting.module_off"
    );
    t3dd_base::error_code!(
        /// The value waits for its target to reload.
        pub PENDING_RELOAD = "setting.pending_reload"
    );
    t3dd_base::error_code!(
        /// A value of the session for a setting that takes effect at the restart of the host:
        /// it is lost at the close, before it acts.
        pub LOST_AT_CLOSE = "setting.lost_at_close"
    );
    t3dd_base::error_code!(
        /// An entry of a module absent from the project, kept and not applied.
        pub MODULE_ABSENT_KEPT = "setting.module_absent_kept"
    );
    t3dd_base::error_code!(
        /// A profile of the project replaces a profile of the engine of the same name.
        pub PROFILE_REPLACED = "setting.profile_replaced"
    );
    t3dd_base::error_code!(
        /// A derived default gave a value out of its bounds: it was brought within them.
        pub DERIVED_OUT_OF_BOUNDS = "setting.derived_out_of_bounds"
    );
    t3dd_base::error_code!(
        /// A platform file whose conditions name the device only by its name.
        pub PLATFORM_MATCHES_BY_NAME_ONLY = "setting.platform_matches_by_name_only"
    );
    t3dd_base::error_code!(
        /// The file changed on the disk without being read again: the change was computed
        /// against the text read, every name of both texts taken as changed.
        pub FILE_CHANGED_ON_DISK = "setting.file_changed_on_disk"
    );
    t3dd_base::error_code!(
        /// A file of the player changed in the registry while it was read again or migrated:
        /// it was not taken in, the most recent change wins and its write stays due.
        pub CHANGED_DURING_READ = "setting.changed_during_read"
    );

    /// Every warning of the domain.
    pub static ALL: &[&ErrorCode] = &[
        &MASKED,
        &CLAMPED,
        &MODULE_OFF,
        &PENDING_RELOAD,
        &LOST_AT_CLOSE,
        &MODULE_ABSENT_KEPT,
        &PROFILE_REPLACED,
        &DERIVED_OUT_OF_BOUNDS,
        &PLATFORM_MATCHES_BY_NAME_ONLY,
        &FILE_CHANGED_ON_DISK,
        &CHANGED_DURING_READ,
    ];
}

#[cfg(test)]
mod tests {
    use super::{ALL, warnings};

    #[test]
    fn codes_are_distinct_and_in_their_domain() {
        let every: Vec<_> = ALL.iter().chain(warnings::ALL).collect();
        for (at, code) in every.iter().enumerate() {
            assert_eq!(code.domain(), "setting", "{code}");
            assert!(
                every[..at].iter().all(|earlier| earlier != code),
                "{code} declared twice"
            );
        }
    }
}

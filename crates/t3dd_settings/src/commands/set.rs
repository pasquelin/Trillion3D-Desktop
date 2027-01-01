//! The commands `setting.*` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`): generic, never one per
//! setting, declared once by the macro of `t3dd_command`, in the domain `setting` of the
//! foundation. Each runs where `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md` and `001-socle-du-moteur-et-reglages/192-reglages-decision-017-validation.md` place it:
//!
//! | Where | Commands |
//! |-------|----------|
//! | at once, on the caller's thread | `search`, `get_schema` |
//! | a job the gate starts | `schema.generate` |
//! | S2, reading | `list`, `describe`, `get` without facts, `coverage.check`, `source.list`, `pending.list`, `selector.list`, `profile.list`, `profile.describe`, `profile.diff`, `platform.list`, `fact.list`, `file.list`, `get_fingerprint`, `user.list` |
//! | S2, in the pass | `set`, `clear`, `fact.simulate`, `fact.clear` |
//! | S2, in the pass, class `persist`, answered by the preparation | `user.set`, `user.clear`, `user.create` |
//! | S2, a job, S2 | the writes of `project.*`, `all_projects.*`, `platform.*`, `profile.*`, `file.migrate`, `file.reload`, `import {path}` |
//! | S2, then a job that answers | `user.save`, `export {path}`, `file.merge`, `file.check {path}`, `diff` with a file, `machine.check`, `get {facts}`, `profile.check` |
//! | S2, a job, then S2 for the profile | `user.remove` |
//!
//! `setting.save`, `setting.export`, `setting.import`, `setting.diff` and `setting.file.check`
//! answer from their preparation when they read no file, `setting.get` when it is given no facts. Every handler here is a thin call to
//! the module that does the work; a system never sends one of them (their scope is `global`,
//! `SystemSendable` is not theirs).

use t3dd_command::CommandSet;

use crate::commands::topics::TOPICS;

/// The commands and the topics of the domain `setting` (emitted by the service at the end of a
/// pass): what the facade adds to the registry of commands at its step `declare`.
pub static SETTING_COMMANDS: CommandSet = CommandSet {
    module: None,
    commands: commands::SET.commands,
    topics: TOPICS,
};

/// What a call does with the tables of a profile, for the lines of its dry run
/// (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`). A build without the files of the author names
/// none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProfileTableUse {
    /// `setting.profile.create`: a new table, in the file given, or the default file of
    /// profiles; none for a profile that exists.
    Create,
    /// `setting.profile.set`: the table the reader keeps, or, for a profile of the engine, a
    /// new table in the project, in the file given or the default one; none for a profile
    /// unknown.
    Set,
    /// `setting.profile.clear`: the table the reader keeps.
    Clear,
    /// `setting.profile.remove`: every table of every file of the project that writes it.
    Remove,
}

/// Answers a work on the files of the author prepared by `make`; a build without them refuses
/// it before anything is made.
macro_rules! author_work {
    ($ctx:expr, $args:expr, $make:path) => {{
        #[cfg(feature = "author-files")]
        {
            crate::commands::edit::prepare($ctx, |service| $make(service, $args))
        }
        #[cfg(not(feature = "author-files"))]
        {
            let _ = $args;
            let _ = &$ctx;
            Err(crate::commands::answer::author_files_absent())
        }
    }};
}

/// The commands of the domain `setting`, each a thin call to the module that does its work.
/// Private: only their markers leave the crate, through `commands`.
#[t3dd_command::command_set(markers)]
mod handlers {
    use super::ProfileTableUse;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, EditCtx, HandlerResult, JobCtx, JobStep, ObserveCtx,
        PersistCtx, Plan, Prepared,
    };

    use crate::codes;
    use crate::commands::admin_writes::{
        MarkedTargets, fact_clear_check, fact_simulate_check, file_clear_check, import_check,
        names, platform_clear_check, platform_set_check, project_set_check, save_check, saved,
        session_clear_check, session_set_check, user_set_check, values_admitted_in_a_profile,
    };
    use crate::commands::answer::{
        catalog, failure, no_service, read_service, search as published_search,
    };
    use crate::commands::catalog::schema_answer;
    use crate::commands::edit::{AuthorTarget, AuthorWrite, author_plan};
    use crate::commands::former::{Former, facts_before, facts_way_back, say_way_back};
    use crate::commands::forms::{
        CheckResult, Cleared, CoverageResult, Description, DiffArgs, DiffResult, ExportArgs,
        ExportResult, FactClearArgs, FactList, FactSimulateArgs, FactsResult, FileList,
        FileWritten, FingerprintArgs, FingerprintResult, GetArgs, GetResult, ImportArgs,
        ImportResult, ImportTarget, ListArgs, ListResult, MachineCheck, MachineCheckArgs,
        MatchClearArgs, MatchSetArgs, MergeArgs, MergeResult, MigrateResult, NameArgs, NamesArgs,
        OrderArgs, PathArgs, PendingResult, PlatformArgs, PlatformClearArgs, PlatformCreateArgs,
        PlatformList, PlatformSetArgs, ProfileArgs, ProfileClearArgs, ProfileDiffArgs, ProfileList,
        ProfileListArgs, ProfileRow, ProfileWriteArgs, ProjectSetArgs, ProvenanceResult, SaveArgs,
        SaveTarget, SchemaArgs, SchemaGenerateArgs, SchemaResult, SchemaWritten, SearchArgs,
        SearchResult, SelectorList, SetArgs, UserArgs, UserCreateArgs, UserCreated, UserList,
        UserSaved, Written,
    };
    use crate::commands::service::SettingsService;
    use crate::commands::session::{MarkedChange, many_writes, names_text, one_write};
    use crate::commands::{files, observe, player, session};
    use crate::decl::Source;

    use t3dd_base::ErrorCode;

    /// A list of codes, each the static `error_code!` declared.
    macro_rules! codes_of {
        ($($code:path),* $(,)?) => { &[$(&$code),*] };
    }

    /// The refusals of a name and its address: what every command that names a setting
    /// answers.
    macro_rules! read_codes {
        ($($more:path),* $(,)?) => {
            codes_of![
                codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                codes::UNKNOWN_USER, codes::ADDRESS_INVALID, $($more),*
            ]
        };
    }

    /// The refusals of a write: a name, a value (its kind, its bounds, its length), a source,
    /// the build, the limits of the device, the rule of its set, an authority.
    macro_rules! write_codes {
        ($($more:path),* $(,)?) => {
            read_codes![
                codes::WRONG_TYPE, codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES,
                codes::PROFILE_UNKNOWN, codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG,
                codes::ARGUMENT_INVALID, codes::SOURCE_NOT_ALLOWED,
                codes::NOT_WRITABLE_BY_PLAYER, codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME,
                codes::INVALID_COMBINATION, codes::IMPOSED_BY_AUTHORITY, $($more),*
            ]
        };
    }

    /// The faults of a file read (not readable, of a newer engine, of an unknown format, of
    /// the author in a build without them), written once: added to the list the macro `$list`
    /// makes, then `$more`.
    macro_rules! with_file_codes {
        ($list:ident; $($more:path),* $(,)?) => {
            $list![
                codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                codes::AUTHOR_FILES_ABSENT, $($more),*
            ]
        };
    }

    /// The refusals of a write of a file of the author: those of a write, those of a file, a
    /// write cut and not resumable, a value refused once written.
    macro_rules! author_codes {
        ($($more:path),* $(,)?) => {
            with_file_codes![
                write_codes; t3dd_command::codes::WRITE_TORN, codes::WRITTEN_NOT_APPLIED,
                $($more),*
            ]
        };
    }

    /// A name and its address.
    pub const READ_ERRORS: &[&ErrorCode] = read_codes![];
    /// A list of the settings, which may keep those of the file for all the projects alone.
    pub const LIST_ERRORS: &[&ErrorCode] =
        codes_of![codes::ALL_PROJECTS_ABSENT, codes::AUTHOR_FILES_ABSENT];
    /// A name of a profile and of its selector.
    const READ_PROFILE: &[&ErrorCode] = read_codes![codes::PROFILE_UNKNOWN];
    /// A write of a value.
    const WRITE: &[&ErrorCode] = write_codes![];
    /// A file read.
    const READS_FILE: &[&ErrorCode] = with_file_codes![codes_of; codes::WRONG_TYPE];
    /// A file written.
    pub const FILE_WRITE_ERRORS: &[&ErrorCode] = with_file_codes![
        codes_of;
        codes::WRONG_TYPE,
        t3dd_command::codes::WRITE_TORN
    ];
    /// Facts given as on the command line.
    const FACTS: &[&ErrorCode] = codes_of![
        codes::FACT_UNKNOWN,
        codes::ARGUMENT_INVALID,
        codes::OUT_OF_RANGE
    ];
    /// A read of settings, or a preview: a name, the files of the form, facts given, a
    /// registry frozen from them.
    const GET: &[&ErrorCode] = with_file_codes![
        read_codes;
        codes::WRONG_TYPE,
        codes::FACT_UNKNOWN,
        codes::ARGUMENT_INVALID,
        codes::OUT_OF_RANGE,
        codes::FACT_CYCLE,
        codes::DEFAULT_CYCLE,
        codes::USER_PROFILE_EXISTS,
        codes::SOURCE_NOT_ALLOWED
    ];
    /// A user profile made.
    const USER_CREATE: &[&ErrorCode] = codes_of![codes::USER_PROFILE_EXISTS];
    /// The file of the player written.
    const USER_SAVE: &[&ErrorCode] = with_file_codes![
        read_codes;
        codes::WRONG_TYPE,
        t3dd_command::codes::WRITE_TORN
    ];
    /// A user profile and its file removed.
    const USER_REMOVE: &[&ErrorCode] =
        codes_of![codes::UNKNOWN_USER, t3dd_command::codes::WRITE_TORN];
    /// A write of a file of the author.
    pub const AUTHOR_ERRORS: &[&ErrorCode] = author_codes![];
    /// A write of a platform file and of the order of the platforms.
    const AUTHOR_PLATFORM: &[&ErrorCode] = author_codes![
        codes::PLATFORM_UNKNOWN,
        codes::PLATFORM_EXISTS,
        codes::PLATFORM_NOT_LISTED,
        codes::FACT_UNKNOWN
    ];
    /// The refusals of a write of a profile, those of a file of the author, then `$more`.
    macro_rules! profile_codes {
        ($($more:path),* $(,)?) => {
            author_codes![
                codes::PROFILE_EXISTS, codes::PROFILE_OUTSIDE_GROUP, codes::PROFILE_IN_USE,
                $($more),*
            ]
        };
    }

    /// A write of a profile.
    const AUTHOR_PROFILE: &[&ErrorCode] = profile_codes![];
    /// A write of a value or of the choice of a profile in the file for all the projects, which
    /// a host may not have.
    const ALL_PROJECTS_SET: &[&ErrorCode] = profile_codes![codes::ALL_PROJECTS_ABSENT];
    /// A clear of values of the file for all the projects, likewise.
    const ALL_PROJECTS_CLEAR: &[&ErrorCode] = author_codes![codes::ALL_PROJECTS_ABSENT];
    /// A save of values of the session to a file of the author, to a platform file or to the
    /// file for all the projects.
    const SAVE: &[&ErrorCode] = author_codes![
        codes::PLATFORM_UNKNOWN,
        codes::PLATFORM_EXISTS,
        codes::PLATFORM_NOT_LISTED,
        codes::FACT_UNKNOWN,
        codes::ALL_PROJECTS_ABSENT
    ];
    /// A work on the files that may name the file for all the projects by its path.
    const AUTHOR_BY_PATH: &[&ErrorCode] = author_codes![codes::ALL_PROJECTS_ABSENT];
    /// A file written, which may be the file for all the projects named by its path.
    const WRITES_FILE_BY_PATH: &[&ErrorCode] = with_file_codes![
        codes_of;
        codes::WRONG_TYPE,
        t3dd_command::codes::WRITE_TORN,
        codes::ALL_PROJECTS_ABSENT
    ];
    /// A file read, which may be the file for all the projects named by its path.
    const READS_FILE_BY_PATH: &[&ErrorCode] =
        with_file_codes![codes_of; codes::WRONG_TYPE, codes::ALL_PROJECTS_ABSENT];
    /// A write of values a file or a source gives, which may be the file or the source for all
    /// the projects (`setting.diff`, `setting.import`).
    const WRITE_FROM_FILE_OR_ALL_PROJECTS: &[&ErrorCode] =
        with_file_codes![write_codes; codes::ALL_PROJECTS_ABSENT];
    /// A write of the values of a profile, which refuses a setting kept out of the profiles.
    const AUTHOR_PROFILE_VALUES: &[&ErrorCode] = profile_codes![codes::PROFILE_ADMIN_SETTING];

    /// The answer of the `persist` handlers of `setting.user.set`, `user.clear` and
    /// `user.create`, which are never called: the macro asks a handler of a `persist` command,
    /// but these commands pose their value at S2, in their preparation, which always answers
    /// and never starts a job; the file is written later by `setting.user.save`
    /// (`001-socle-du-moteur-et-reglages/192-reglages-decision-017-validation.md`, point 11). Reached, it is a fault of ours.
    fn answered_at_preparation() -> CommandError {
        failure(
            t3dd_command::codes::INTERNAL,
            String::from("this command is answered by its preparation at node S2"),
        )
    }

    /// The plan of a command whose dry run prepares and plans at S2, its job writing nothing:
    /// what it writes, said; the files are added by the job. Whether a job starts is the
    /// gate's to say: it sets it when the preparation hands a job.
    fn file_plan(summary: String) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary,
            ..Plan::default()
        })
    }

    /// What facts given did: nothing applied and nothing waiting changes nothing.
    fn facts_applied(result: &FactsResult) -> Applied {
        if result.applied == 0 && result.waiting == 0 {
            Applied::Unchanged
        } else {
            Applied::Done
        }
    }

    // ----- at once -------------------------------------------------------------------------

    /// Find settings by what they do, in common words, best first.
    ///
    /// Ranked by the same search as `command.search`, over the name, the description, the unit,
    /// the group and the module of each setting. Read at once, from the catalogue frozen at
    /// the start: no value; `setting.get` reads the values of the settings found.
    #[command(name = "setting.search", effect = observe, phase = immediate,
              example(args = r#"{"query":"size of the shadow atlas"}"#))]
    fn search(args: &SearchArgs, ctx: &ObserveCtx<'_>) -> Result<SearchResult, CommandError> {
        Ok(published_search(ctx.registry())?.search(&args.query, args.limit))
    }

    /// Give the schema of every setting, JSON Schema 2020-12, or only its fingerprint.
    ///
    /// `index` gives the names, the types, the bounds and one line of description; `full` every
    /// description. The forms of the editor and the vocabulary of an agent are drawn from it.
    #[command(name = "setting.get_schema", effect = observe, phase = immediate,
              example(args = r#"{"format":"index"}"#),
              example(args = r#"{"format":"full","fingerprint_only":true}"#))]
    fn get_schema(args: &SchemaArgs, ctx: &ObserveCtx<'_>) -> Result<SchemaResult, CommandError> {
        Ok(schema_answer(catalog(ctx.registry())?, args))
    }

    /// Report the settings whose declaration is incomplete, and the defaults still to measure.
    ///
    /// The check C-9 of every setting declared: the origin of its default, bounds and a unit for
    /// a number, a description, a group, a source, the reason of a moment that waits.
    ///
    /// Computed at each call from the state of the service: the defaults derived on the facts
    /// of the moment, simulated ones included.
    #[command(name = "setting.coverage.check", effect = observe, phase = background,
              scope = global, priority = interactive, prepared_at_boundary = coverage_prepare,
              example(args = "{}"))]
    fn coverage_check(
        _args: &t3dd_command::NoArgs,
        _result: &mut CoverageResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        // Answered at node S2 by its preparation: no job is started.
        Ok(JobStep::Done)
    }

    fn coverage_prepare(
        _args: &t3dd_command::NoArgs,
        result: &mut CoverageResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        // At node S2, from the state of the service
        // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
        // point 48 (a)).
        *result = ctx
            .with_module_state::<SettingsService, _>(|service| {
                crate::commands::SettingsSearch::coverage_of(service.registry())
            })
            .map_err(|_| no_service())?;
        Ok(Prepared::Answered(Applied::Unchanged))
    }

    /// Write the schema of the settings in the project, for the editors of TOML.
    ///
    /// Written at the path of `setting.schema_path` unless a path is given, the former file
    /// kept. Every file of the author the engine writes names that setting's path on its first
    /// line.
    #[command(name = "setting.schema.generate", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = background,
              prepared_at_boundary = schema_generate_prepare,
              checked_by = files::schema_generate_check, example(args = "{}"),
              errors = FILE_WRITE_ERRORS)]
    fn schema_generate(
        _args: &SchemaGenerateArgs,
        result: &mut SchemaWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::schema_generate(result, ctx)
    }

    /// What `setting.schema.generate` would write.
    #[plan]
    fn schema_generate_plan(
        args: &SchemaGenerateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        // Without a path, the path of `setting.schema_path` the call will read, when the plan can
        // read it
        // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
        // point 41 (e)).
        let path = match args.path.as_deref() {
            Some(path) => Some(String::from(path)),
            None => read_service(ctx, |service| {
                Ok(service.file_settings().schema_path.clone())
            })
            .ok(),
        };
        file_plan(match path {
            Some(path) => format!("writes the schema at {path}"),
            None => String::from(t3dd_base::joined_text!(
                "writes the schema at the path of ",
                crate::commands::FileSettings::SCHEMA_PATH_NAME
            )),
        })
    }

    fn schema_generate_prepare(
        args: &SchemaGenerateArgs,
        _result: &mut SchemaWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::schema_generate_prepare(args, ctx)
    }

    // ----- S2, reading ---------------------------------------------------------------------

    /// List the settings, a page at a time, with their effective value and its source.
    ///
    /// Filtered by prefix, module, group, value changed from the default, or value waiting for
    /// a reload. `next` is the cursor of the next page.
    #[command(name = "setting.list", effect = observe, scope = global,
              example(args = "{}"), example(args = r#"{"prefix":"setting.","limit":20}"#),
              errors = LIST_ERRORS)]
    fn list(args: &ListArgs, ctx: &ObserveCtx<'_>) -> Result<ListResult, CommandError> {
        let order = published_search(ctx.registry())?.name_order();
        read_service(ctx, |service| {
            observe::settings_page(
                service.registry(),
                order,
                args,
                service.file_settings().list_page_size,
            )
        })
    }

    /// Describe a setting: its declaration, its default and why, its limits on this device.
    #[command(name = "setting.describe", effect = observe, scope = global,
              example(args = r#"{"name":"setting.list_page_size"}"#),
              errors = READ_ERRORS)]
    fn describe(args: &NameArgs, ctx: &ObserveCtx<'_>) -> Result<Description, CommandError> {
        let (search, catalog) = (published_search(ctx.registry())?, catalog(ctx.registry())?);
        read_service(ctx, |service| {
            observe::describe(service, search, catalog, args)
        })
    }

    /// Read the state of settings: effective and running value, source, limits, rule.
    ///
    /// A setting of a scope read without an address gives its common value then one row per
    /// world, output or user profile; `name@world` reads one.
    ///
    /// With `facts`, a preview on another device: the values the files of the project would
    /// give there, resolved in a job without changing anything.
    #[command(name = "setting.get", effect = observe, phase = background, scope = global,
              priority = interactive, prepared_at_boundary = get_prepare,
              example(args = r#"{"names":["setting.list_page_size"]}"#),
              example(args = r#"{"prefix":"setting.","facts":[{"name":"cpu.allowed_units","value":"2"}]}"#),
              errors = GET)]
    fn get(
        _args: &GetArgs,
        result: &mut GetResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::get_run(result, ctx)
    }

    fn get_prepare(
        args: &GetArgs,
        result: &mut GetResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::get_prepare(args, result, ctx)
    }

    /// Give the full provenance of a setting: every source that has a value, the one that wins.
    #[command(name = "setting.source.list", effect = observe, scope = global,
              example(args = r#"{"name":"setting.list_page_size"}"#),
              errors = READ_ERRORS)]
    fn source_list(
        args: &NameArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ProvenanceResult, CommandError> {
        read_service(ctx, |service| {
            observe::setting_provenance(service.registry(), args)
        })
    }

    /// List the values that wait for their target to reload, and what runs meanwhile.
    #[command(name = "setting.pending.list", effect = observe, scope = global,
              example(args = "{}"))]
    fn pending_list(
        _args: &t3dd_command::NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PendingResult, CommandError> {
        read_service(ctx, |service| Ok(observe::pending_list(service)))
    }

    /// List the selectors, their profiles, the profile chosen and the source of the choice.
    ///
    /// Says too the worlds, outputs and profiles of users that choose another profile, and
    /// the groups that depart from the profile their level chooses for them.
    #[command(name = "setting.selector.list", effect = observe, scope = global,
              example(args = "{}"))]
    fn selector_list(
        _args: &t3dd_command::NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<SelectorList, CommandError> {
        read_service(ctx, |service| Ok(observe::selector_list(service)))
    }

    /// List the profiles, their files and their parents.
    #[command(name = "setting.profile.list", effect = observe, scope = global,
              example(args = "{}"),
              errors = READ_ERRORS)]
    fn profile_list(
        args: &ProfileListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ProfileList, CommandError> {
        read_service(ctx, |service| observe::profile_list(service, args))
    }

    /// Describe a profile: the values it poses, its parents resolved, its file and its line.
    #[command(name = "setting.profile.describe", effect = observe, scope = global,
              example(args = r#"{"selector":"render.level","profile":"high"}"#),
              errors = READ_PROFILE)]
    fn profile_describe(
        args: &ProfileArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ProfileRow, CommandError> {
        read_service(ctx, |service| observe::profile_describe(service, args))
    }

    /// Compare two profiles of one selector: the settings whose value differs.
    #[command(name = "setting.profile.diff", effect = observe, scope = global,
              example(args = r#"{"selector":"render.level","a":"low","b":"high"}"#),
              errors = READ_PROFILE)]
    fn profile_diff(
        args: &ProfileDiffArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<DiffResult, CommandError> {
        read_service(ctx, |service| observe::profile_diff(service, args))
    }

    /// Check the profiles: overlaps, cycles, absent parents, depth, writes outside their group.
    ///
    /// The profiles are compiled again in a job, on copies made at S2.
    #[command(name = "setting.profile.check", effect = observe, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_check_prepare, example(args = "{}"))]
    fn profile_check(
        _args: &t3dd_command::NoArgs,
        result: &mut CheckResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::profile_check_run(result, ctx)
    }

    fn profile_check_prepare(
        _args: &t3dd_command::NoArgs,
        result: &mut CheckResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::profile_check_prepare(result, ctx)
    }

    /// List the platform files in the order of the project, and whether each applies here.
    #[command(name = "setting.platform.list", effect = observe, scope = global,
              example(args = "{}"))]
    fn platform_list(
        _args: &t3dd_command::NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PlatformList, CommandError> {
        read_service(ctx, |service| Ok(observe::platform_list(service)))
    }

    /// List the facts of the machine, their provider, and whether a call simulates them.
    #[command(name = "setting.fact.list", effect = observe, scope = global,
              example(args = "{}"))]
    fn fact_list(
        _args: &t3dd_command::NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<FactList, CommandError> {
        read_service(ctx, |service| Ok(observe::fact_list(service)))
    }

    /// List the files of settings read: their source, path and the hash of their content.
    #[command(name = "setting.file.list", effect = observe, scope = global,
              example(args = "{}"))]
    fn file_list(
        _args: &t3dd_command::NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<FileList, CommandError> {
        read_service(ctx, |service| Ok(observe::file_list(service)))
    }

    /// Give the fingerprint of the simulation settings of a world, and their names.
    ///
    /// Two worlds of one fingerprint play the same game (DEC-136).
    #[command(name = "setting.get_fingerprint", effect = observe, scope = global,
              example(args = "{}"),
              errors = READ_ERRORS)]
    fn get_fingerprint(
        args: &FingerprintArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<FingerprintResult, CommandError> {
        read_service(ctx, |service| observe::fingerprint(service, args))
    }

    /// List the user profiles alive, their files, and whether a file waits to be written.
    #[command(name = "setting.user.list", effect = observe, scope = global,
              example(args = "{}"))]
    fn user_list(
        _args: &t3dd_command::NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<UserList, CommandError> {
        read_service(ctx, |service| Ok(observe::user_list(service)))
    }

    // ----- S2, in the pass -----------------------------------------------------------------

    /// Set a setting for the session: lost at the close; `name@world` for one world.
    ///
    /// The value is written as on the command line: JSON (`4`, `true`, `"fast"`, `[1, 2]`), a
    /// plain text (`fast`, `24000/1001`), or `auto` for the rule of a derived default. Answers
    /// the state read back and the version the change goes out in.
    #[command(name = "setting.set", effect = control, undone_by = result, scope = global,
              checked_by = session_set_check,
              example(args = r#"{"name":"setting.list_page_size","value":"50"}"#),
              errors = WRITE)]
    fn set(args: &SetArgs, result: &mut Written, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        let call = ctx.site().invocation();
        let commands = ctx.site().registry();
        let (outcome, way_back) = ctx
            .with_module_state::<SettingsService, _>(|service| {
                let mut former = Former::of(ImportTarget::Session);
                former.keep_named(service.registry(), &args.name);
                let outcome = session::write(service, call, commands, args, Source::Session)?;
                *result = session::written(service.registry(), &args.name, &outcome);
                Ok::<_, CommandError>((outcome, former.way_back(service.registry())))
            })
            .map_err(|_| no_service())??;
        say_way_back(way_back, ctx.site());
        for code in session::warnings_of(&outcome, &result.state) {
            ctx.site().warn(code);
        }
        Ok(match outcome.status {
            crate::registry::types::WriteStatus::Done => Applied::Done,
            crate::registry::types::WriteStatus::Unchanged => Applied::Unchanged,
        })
    }

    /// The plan of a write of `args` by `source`, whose values live in `place`.
    fn write_plan_in(
        args: &SetArgs,
        ctx: &ObserveCtx<'_>,
        source: Source,
        place: &str,
    ) -> Result<Plan, CommandError> {
        session::plan_of_write(
            ctx,
            one_write(&args.name, &args.value, source),
            |service| session::write_plan(service.registry(), args, source),
            || format!("{}: to {} in {place}", args.name, args.value),
        )
    }

    /// The plan of a clear of `args` by `source`, whose values live in `place`.
    fn clear_plan_in(
        args: &NamesArgs,
        ctx: &ObserveCtx<'_>,
        source: Source,
        place: &str,
    ) -> Result<Plan, CommandError> {
        session::plan_of_write(
            ctx,
            (names(args), MarkedChange::Clear(source)),
            |service| session::clear_plan(service.registry(), args, source),
            || format!("{} removed from {place}", names_text(args)),
        )
    }

    /// The value before and after, the consumers told, what they redo, the reload awaited.
    #[plan]
    fn set_plan(args: &SetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        write_plan_in(args, ctx, Source::Session, "the session")
    }

    /// Remove settings from the session: by name, by prefix, or all; what was under shows.
    #[command(name = "setting.clear", effect = control, undone_by = result, scope = global,
              checked_by = session_clear_check,
              example(args = r#"{"names":["setting.list_page_size"]}"#),
              errors = READ_ERRORS)]
    fn clear(args: &NamesArgs, result: &mut Cleared, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        let call = ctx.site().invocation();
        let commands = ctx.site().registry();
        let (said, way_back);
        (*result, said, way_back) = ctx
            .with_module_state::<SettingsService, _>(|service| {
                let mut former = Former::of(ImportTarget::Session);
                let (cleared, said) = session::clear(service, call, commands, args, &mut former)?;
                Ok::<_, CommandError>((cleared, said, former.way_back(service.registry())))
            })
            .map_err(|_| no_service())??;
        say_way_back(way_back, ctx.site());
        for code in said.codes() {
            ctx.site().warn(code);
        }
        Ok(if result.removed == 0 {
            Applied::Unchanged
        } else {
            Applied::Done
        })
    }

    /// The entries each clear would remove.
    #[plan]
    fn clear_plan(args: &NamesArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        clear_plan_in(args, ctx, Source::Session, "the session")
    }

    /// Replace facts of the machine for the session, to try another machine (development).
    #[command(name = "setting.fact.simulate", effect = control, undone_by = result, scope = global,
              checked_by = fact_simulate_check,
              example(args = r#"{"facts":[{"name":"memory.total_bytes","value":"4294967296"}]}"#),
              errors = FACTS)]
    fn fact_simulate(
        args: &FactSimulateArgs,
        result: &mut FactsResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let call = ctx.site().invocation();
        let commands = ctx.site().registry();
        let way_back;
        (*result, way_back) = ctx
            .with_module_state::<SettingsService, _>(|service| {
                let given = args.facts.iter().map(|fact| fact.name.as_str());
                let before =
                    facts_before(service, given.chain(args.clear.iter().map(String::as_str)));
                let mut result = session::simulate_facts(service, call, commands, &args.facts)?;
                // No name there would give every fact back.
                if !args.clear.is_empty() {
                    let back = session::clear_facts(service, call, commands, &args.clear)?;
                    result.applied = result.applied.saturating_add(back.applied);
                    result.waiting = result.waiting.saturating_add(back.waiting);
                }
                Ok::<_, CommandError>((result, facts_way_back(service, before)))
            })
            .map_err(|_| no_service())??;
        say_way_back(way_back, ctx.site());
        Ok(facts_applied(result))
    }

    /// The facts replaced and the settings that read them.
    #[plan]
    fn fact_simulate_plan(
        args: &FactSimulateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let mut plan = session::simulate_facts_plan(ctx, &args.facts)?;
        if !args.clear.is_empty() {
            let back = session::clear_facts_plan(ctx, &args.clear)?;
            plan.summary.push_str(&format!("; {}", back.summary));
            plan.changes.extend(back.changes);
        }
        Ok(plan)
    }

    /// Give simulated facts back to the machine: those named, or all.
    #[command(name = "setting.fact.clear", effect = control, undone_by = result, scope = global,
              checked_by = fact_clear_check,
              example(args = "{}"))]
    fn fact_clear(
        args: &FactClearArgs,
        result: &mut FactsResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let call = ctx.site().invocation();
        let commands = ctx.site().registry();
        let way_back;
        (*result, way_back) = ctx
            .with_module_state::<SettingsService, _>(|service| {
                let simulated: Vec<String> = service
                    .simulated_facts()
                    .iter()
                    .map(|(name, _)| String::from(&**name))
                    .collect();
                let before = facts_before(service, simulated.iter().map(String::as_str));
                let result = session::clear_facts(service, call, commands, &args.names)?;
                Ok::<_, CommandError>((result, facts_way_back(service, before)))
            })
            .map_err(|_| no_service())??;
        say_way_back(way_back, ctx.site());
        Ok(facts_applied(result))
    }

    /// The facts given back and the settings that read them.
    #[plan]
    fn fact_clear_plan(args: &FactClearArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        session::clear_facts_plan(ctx, &args.names)
    }

    // ----- S2, in the pass, the file of the player -----------------------------------------

    /// Set a setting in the player's file: posed now, the file written shortly after.
    ///
    /// The file is written `setting.user_save_delay_ms` after the last change of the profile,
    /// its former version kept; `name@user:<profile>` writes a user profile.
    #[command(name = "setting.user.set", effect = persist, undone_by = result, scope = global,
              prepared_at_boundary = user_set_prepare, checked_by = user_set_check,
              example(args = r#"{"name":"setting.list_page_size","value":"50"}"#),
              errors = WRITE)]
    fn user_set(_args: &SetArgs, _ctx: &mut PersistCtx<'_>) -> Result<Written, CommandError> {
        Err(answered_at_preparation())
    }

    /// The value before and after in the player's file.
    #[plan]
    fn user_set_plan(args: &SetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        write_plan_in(args, ctx, Source::User, "the player's file")
    }

    fn user_set_prepare(
        args: &SetArgs,
        result: &mut Written,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        player::user_set(args, result, ctx)
    }

    /// Remove settings from the player's file: by name, by prefix, or all.
    #[command(name = "setting.user.clear", effect = persist, undone_by = result, scope = global,
              prepared_at_boundary = user_clear_prepare, checked_by = file_clear_check,
              example(args = r#"{"names":["setting.list_page_size"]}"#),
              errors = READ_ERRORS)]
    fn user_clear(_args: &NamesArgs, _ctx: &mut PersistCtx<'_>) -> Result<Cleared, CommandError> {
        Err(answered_at_preparation())
    }

    /// The entries each clear would remove from the player's file.
    #[plan]
    fn user_clear_plan(args: &NamesArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        clear_plan_in(args, ctx, Source::User, "the player's file")
    }

    fn user_clear_prepare(
        args: &NamesArgs,
        result: &mut Cleared,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        player::user_clear(args, result, ctx)
    }

    /// Create a user profile, its starting values from the accessibility of the platform.
    #[command(name = "setting.user.create", effect = persist, undone_by = "setting.user.remove", scope = global,
              prepared_at_boundary = user_create_prepare,
              example(args = r#"{"profile":"guest"}"#),
              errors = USER_CREATE)]
    fn user_create(
        _args: &UserCreateArgs,
        _ctx: &mut PersistCtx<'_>,
    ) -> Result<UserCreated, CommandError> {
        Err(answered_at_preparation())
    }

    /// The profile created and its file to write.
    #[plan]
    fn user_create_plan(
        args: &UserCreateArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!("creates the user profile {}", args.profile))
    }

    fn user_create_prepare(
        args: &UserCreateArgs,
        result: &mut UserCreated,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        player::user_create(args, result, ctx)
    }

    /// Write the player's file, or a user profile's, from its values now.
    ///
    /// Called by the service `setting.user_save_delay_ms` after the last change of a profile,
    /// and by the facade at the close; one write per profile at a time. A replayed call writes
    /// nothing.
    #[command(name = "setting.user.save", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = background,
              prepared_at_boundary = user_save_prepare, applied_at_boundary = user_save_apply,
              example(args = "{}"), example(args = r#"{"profile":"guest"}"#),
              errors = USER_SAVE)]
    fn user_save(
        _args: &UserArgs,
        result: &mut UserSaved,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        player::user_save_run(result, ctx)
    }

    /// The file that would be written.
    #[plan]
    fn user_save_plan(args: &UserArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        file_plan(match &args.profile {
            Some(profile) => format!("writes the file of the user profile {profile}"),
            None => String::from("writes the player's file"),
        })
    }

    fn user_save_prepare(
        args: &UserArgs,
        result: &mut UserSaved,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        player::user_save_prepare(args, result, ctx)
    }

    fn user_save_apply(
        _args: &UserArgs,
        result: &mut UserSaved,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        player::user_save_apply(result, ctx)
    }

    /// Remove a user profile: its file goes first, its last version kept, then the profile.
    #[command(name = "setting.user.remove", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = user_remove_prepare,
              applied_at_boundary = user_remove_apply,
              example(args = r#"{"profile":"guest"}"#),
              errors = USER_REMOVE)]
    fn user_remove(
        _args: &UserArgs,
        result: &mut UserSaved,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        player::user_remove_run(result, ctx)
    }

    /// The profile removed and its file.
    #[plan]
    fn user_remove_plan(args: &UserArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        file_plan(format!(
            "removes the user profile {}",
            args.profile.as_deref().unwrap_or_default()
        ))
    }

    fn user_remove_apply(
        _args: &UserArgs,
        result: &mut UserSaved,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        player::user_remove_apply(result, ctx)
    }

    fn user_remove_prepare(
        args: &UserArgs,
        result: &mut UserSaved,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        player::user_remove_prepare(args, result, ctx)
    }

    // ----- S2, a job, S2: the files of the author ------------------------------------------

    /// Set a value, or choose a profile, in `settings/project.toml`, keeping its form.
    #[command(name = "setting.project.set", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = project_set_prepare, applied_at_boundary = written_apply,
              checked_by = project_set_check,
              example(args = r#"{"name":"setting.list_page_size","value":"50"}"#),
              errors = AUTHOR_PROFILE)]
    fn project_set(
        _args: &ProjectSetArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The value written in the project.
    #[plan]
    fn project_set_plan(args: &ProjectSetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(author_plan(
            ctx,
            AuthorTarget::Project,
            &AuthorWrite::Set {
                name: &args.name,
                value: &args.value,
            },
        ))
    }

    fn project_set_prepare(
        args: &ProjectSetArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::project_set)
    }

    fn written_apply(
        _args: &ProjectSetArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Remove values from `settings/project.toml`: by name, by prefix, or all.
    #[command(name = "setting.project.clear", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = project_clear_prepare,
              applied_at_boundary = project_clear_apply, checked_by = file_clear_check,
              example(args = r#"{"names":["setting.list_page_size"]}"#),
              errors = AUTHOR_ERRORS)]
    fn project_clear(
        _args: &NamesArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The values removed from the project.
    #[plan]
    fn project_clear_plan(args: &NamesArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(author_plan(
            ctx,
            AuthorTarget::Project,
            &AuthorWrite::Clear(args),
        ))
    }

    fn project_clear_prepare(
        args: &NamesArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::project_clear)
    }

    fn project_clear_apply(
        _args: &NamesArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Set a value, or choose a profile, in the file for all your projects (« Global »).
    ///
    /// It holds the person's values for all the projects on this computer; the project wins over
    /// it, profiles included. The file keeps its form, and is made when absent. Read by a host
    /// of development alone: any other answers `setting.all_projects_absent`.
    #[command(name = "setting.all_projects.set", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = all_projects_set_prepare,
              applied_at_boundary = written_apply,
              checked_by = project_set_check,
              example(args = r#"{"name":"editor.growth","value":"100"}"#),
              errors = ALL_PROJECTS_SET)]
    fn all_projects_set(
        _args: &ProjectSetArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The value written in the file for all the projects, and what masks it.
    #[plan]
    fn all_projects_set_plan(
        args: &ProjectSetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(author_plan(
            ctx,
            AuthorTarget::AllProjects,
            &AuthorWrite::Set {
                name: &args.name,
                value: &args.value,
            },
        ))
    }

    fn all_projects_set_prepare(
        args: &ProjectSetArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::all_projects_set)
    }

    /// Remove values from the file for all the projects (shown « Global »): by name, by prefix,
    /// or all.
    #[command(name = "setting.all_projects.clear", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = all_projects_clear_prepare,
              applied_at_boundary = project_clear_apply, checked_by = file_clear_check,
              example(args = r#"{"names":["editor.growth"]}"#),
              errors = ALL_PROJECTS_CLEAR)]
    fn all_projects_clear(
        _args: &NamesArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The values removed from the file for all the projects.
    #[plan]
    fn all_projects_clear_plan(
        args: &NamesArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(author_plan(
            ctx,
            AuthorTarget::AllProjects,
            &AuthorWrite::Clear(args),
        ))
    }

    fn all_projects_clear_prepare(
        args: &NamesArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::all_projects_clear)
    }

    /// Set a value, or a limit of the device, in a platform file, keeping its form.
    ///
    /// For a platform that does not apply here, the value is checked alone; its combination is
    /// judged where the file applies.
    #[command(name = "setting.platform.set", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = platform_set_prepare,
              applied_at_boundary = platform_set_apply, checked_by = platform_set_check,
              example(args = r#"{"platform":"small","name":"setting.list_page_size","value":"20"}"#),
              errors = AUTHOR_PLATFORM)]
    fn platform_set(
        _args: &PlatformSetArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The value or limit written in the platform file.
    #[plan]
    fn platform_set_plan(
        args: &PlatformSetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let mut plan = file_plan(format!("platform {}: {} written", args.platform, args.name))?;
        session::mark_plan(
            &mut plan,
            ctx,
            MarkedTargets::Name(&args.name),
            MarkedChange::Named,
        );
        Ok(plan)
    }

    fn platform_set_prepare(
        args: &PlatformSetArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::platform_set)
    }

    fn platform_set_apply(
        _args: &PlatformSetArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Remove values and limits from a platform file.
    #[command(name = "setting.platform.clear", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = platform_clear_prepare,
              applied_at_boundary = platform_clear_apply, checked_by = platform_clear_check,
              example(args = r#"{"platform":"small","names":["setting.list_page_size"]}"#),
              errors = AUTHOR_PLATFORM)]
    fn platform_clear(
        _args: &PlatformClearArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The values and limits removed.
    #[plan]
    fn platform_clear_plan(
        args: &PlatformClearArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let mut plan = file_plan(format!("platform {}: entries removed", args.platform))?;
        session::mark_plan(
            &mut plan,
            ctx,
            MarkedTargets::PlatformClear(args),
            MarkedChange::Named,
        );
        Ok(plan)
    }

    fn platform_clear_prepare(
        args: &PlatformClearArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::platform_clear)
    }

    fn platform_clear_apply(
        _args: &PlatformClearArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Create a platform file with its conditions, and put it in the order of the project.
    #[command(name = "setting.platform.create", effect = persist, undone_by = "setting.platform.remove", phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = platform_create_prepare,
              applied_at_boundary = platform_create_apply,
              example(args = r#"{"platform":"small","conditions":[{"fact":"memory.total_bytes","max":8589934592.0}]}"#),
              errors = AUTHOR_PLATFORM)]
    fn platform_create(
        _args: &PlatformCreateArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The platform file made and the order written.
    #[plan]
    fn platform_create_plan(
        args: &PlatformCreateArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!("creates the platform file {}", args.platform))
    }

    fn platform_create_prepare(
        args: &PlatformCreateArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::platform_create)
    }

    fn platform_create_apply(
        args: &PlatformCreateArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let step = files::written_apply(result, ctx)?;
        // Its file and its place in the order go together, which a copy of the order alone
        // would not do.
        ctx.site().undone_by(
            crate::commands::set::commands::PlatformRemoveCommand::NAME,
            &PlatformArgs {
                platform: args.platform.clone(),
            },
        );
        Ok(step)
    }

    /// Remove a platform file, its last version kept, and take it out of the order.
    #[command(name = "setting.platform.remove", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = platform_remove_prepare,
              applied_at_boundary = platform_remove_apply,
              example(args = r#"{"platform":"small"}"#),
              errors = AUTHOR_PLATFORM)]
    fn platform_remove(
        _args: &PlatformArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The platform file removed.
    #[plan]
    fn platform_remove_plan(
        args: &PlatformArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!("removes the platform file {}", args.platform))
    }

    fn platform_remove_prepare(
        args: &PlatformArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::platform_remove)
    }

    fn platform_remove_apply(
        _args: &PlatformArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Set conditions of a platform file on the facts of the machine.
    #[command(name = "setting.platform.match.set", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = match_set_prepare, applied_at_boundary = match_set_apply,
              example(args = r#"{"platform":"small","conditions":[{"fact":"os","equals":"linux"}]}"#),
              errors = AUTHOR_PLATFORM)]
    fn match_set(
        _args: &MatchSetArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The conditions written.
    #[plan]
    fn match_set_plan(args: &MatchSetArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        file_plan(format!("platform {}: conditions written", args.platform))
    }

    fn match_set_prepare(
        args: &MatchSetArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::match_set)
    }

    fn match_set_apply(
        _args: &MatchSetArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Remove conditions of a platform file; without any, it applies everywhere.
    #[command(name = "setting.platform.match.clear", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = match_clear_prepare,
              applied_at_boundary = match_clear_apply,
              example(args = r#"{"platform":"small","all":true}"#),
              errors = AUTHOR_PLATFORM)]
    fn match_clear(
        _args: &MatchClearArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The conditions removed.
    #[plan]
    fn match_clear_plan(
        args: &MatchClearArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!("platform {}: conditions removed", args.platform))
    }

    fn match_clear_prepare(
        args: &MatchClearArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::match_clear)
    }

    fn match_clear_apply(
        _args: &MatchClearArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Write the whole order of the platforms of the project: the later wins.
    #[command(name = "setting.platform.order.set", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = order_set_prepare, applied_at_boundary = order_set_apply,
              example(args = r#"{"order":["small","large"]}"#),
              errors = AUTHOR_PLATFORM)]
    fn order_set(
        _args: &OrderArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The order written.
    #[plan]
    fn order_set_plan(args: &OrderArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        file_plan(format!("order of the platforms: {}", args.order.join(", ")))
    }

    fn order_set_prepare(
        args: &OrderArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::order_set)
    }

    fn order_set_apply(
        _args: &OrderArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Create a profile in its file, keeping the form of the file.
    #[command(name = "setting.profile.create", effect = persist, undone_by = "setting.profile.remove", phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_create_prepare,
              applied_at_boundary = profile_create_apply,
              example(args = r#"{"selector":"render.level","profile":"ultra","extends":"high"}"#),
              errors = AUTHOR_PROFILE_VALUES)]
    fn profile_create(
        _args: &ProfileWriteArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The profile written.
    #[plan]
    fn profile_create_plan(
        args: &ProfileWriteArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        profile_plan(
            args,
            ctx,
            format!("creates the profile {} of {}", args.profile, args.selector),
            ProfileTableUse::Create,
        )
    }

    /// The plan of a write of the values of a profile: refused as the call refuses a value
    /// whose setting is kept out of the profiles, read on the service the lot lends at S2 (a
    /// dry run); `summary` otherwise, and at the gate, where no service is lent (the call is
    /// checked again when it runs); with the tables `used` names.
    fn profile_plan(
        args: &ProfileWriteArgs,
        ctx: &ObserveCtx<'_>,
        summary: String,
        used: ProfileTableUse,
    ) -> Result<Plan, CommandError> {
        if let Ok(admitted) = ctx.with_module_state::<SettingsService, _>(|service| {
            values_admitted_in_a_profile(service.registry(), &args.values)
        }) {
            admitted?;
        }
        Ok(with_table_lines(
            file_plan(summary)?,
            ctx,
            (&args.selector, &args.profile),
            (used, args.file.as_deref()),
        ))
    }

    /// `plan`, with the tables of the profile a call goes to, read on the service the batch
    /// lends at S2 (a dry run); nothing more at the gate, where no service is lent
    /// (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).
    #[cfg(feature = "author-files")]
    fn with_table_lines(
        mut plan: Plan,
        ctx: &ObserveCtx<'_>,
        names: (&str, &str),
        used: (ProfileTableUse, Option<&str>),
    ) -> Plan {
        if let Ok(lines) = ctx.with_module_state::<SettingsService, _>(|service| {
            crate::commands::project::profile_table_lines(service.registry(), names, used)
        }) {
            plan.changes.extend(lines);
        }
        plan
    }

    /// `plan` as it is: a build without the files of the author has no table to name.
    #[cfg(not(feature = "author-files"))]
    fn with_table_lines(
        plan: Plan,
        _: &ObserveCtx<'_>,
        _: (&str, &str),
        _: (ProfileTableUse, Option<&str>),
    ) -> Plan {
        plan
    }

    fn profile_create_prepare(
        args: &ProfileWriteArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::profile_create)
    }

    fn profile_create_apply(
        args: &ProfileWriteArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let step = files::written_apply(result, ctx)?;
        ctx.site().undone_by(
            crate::commands::set::commands::ProfileRemoveCommand::NAME,
            &ProfileArgs {
                selector: args.selector.clone(),
                profile: args.profile.clone(),
            },
        );
        Ok(step)
    }

    /// Change a profile; one shipped by the engine is replaced by one of the project.
    #[command(name = "setting.profile.set", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_set_prepare,
              applied_at_boundary = profile_set_apply,
              example(args = r#"{"selector":"render.level","profile":"high","values":[{"name":"setting.list_page_size","value":"20"}]}"#),
              errors = AUTHOR_PROFILE_VALUES)]
    fn profile_set(
        _args: &ProfileWriteArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The profile changed.
    #[plan]
    fn profile_set_plan(
        args: &ProfileWriteArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        profile_plan(
            args,
            ctx,
            format!("changes the profile {} of {}", args.profile, args.selector),
            ProfileTableUse::Set,
        )
    }

    fn profile_set_prepare(
        args: &ProfileWriteArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::profile_set)
    }

    fn profile_set_apply(
        _args: &ProfileWriteArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Remove values from a profile of the project.
    #[command(name = "setting.profile.clear", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_clear_prepare,
              applied_at_boundary = profile_clear_apply,
              example(args = r#"{"selector":"render.level","profile":"high","all":true}"#),
              errors = AUTHOR_PROFILE)]
    fn profile_clear(
        _args: &ProfileClearArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The values removed from the profile.
    #[plan]
    fn profile_clear_plan(
        args: &ProfileClearArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let plan = file_plan(format!(
            "clears the profile {} of {}",
            args.profile, args.selector
        ))?;
        Ok(with_table_lines(
            plan,
            ctx,
            (&args.selector, &args.profile),
            (ProfileTableUse::Clear, None),
        ))
    }

    fn profile_clear_prepare(
        args: &ProfileClearArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::profile_clear)
    }

    fn profile_clear_apply(
        _args: &ProfileClearArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Remove a profile from its file; refused while a source chooses it or one extends it.
    #[command(name = "setting.profile.remove", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_remove_prepare,
              applied_at_boundary = profile_remove_apply,
              example(args = r#"{"selector":"render.level","profile":"ultra"}"#),
              errors = AUTHOR_PROFILE)]
    fn profile_remove(
        _args: &ProfileArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The profile removed.
    #[plan]
    fn profile_remove_plan(args: &ProfileArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let plan = file_plan(format!(
            "removes the profile {} of {}",
            args.profile, args.selector
        ))?;
        Ok(with_table_lines(
            plan,
            ctx,
            (&args.selector, &args.profile),
            (ProfileTableUse::Remove, None),
        ))
    }

    fn profile_remove_prepare(
        args: &ProfileArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::profile_remove)
    }

    fn profile_remove_apply(
        _args: &ProfileArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Move values of the session to the player's file, the project or a platform file.
    ///
    /// `to: all_projects` moves them to the file for all your projects (« Global ») instead, on
    /// a host of development.
    ///
    /// To the player's file, they are posed at once and the file written shortly after; to a
    /// file of the author, the file is edited keeping its form. They leave the session unless
    /// `keep_in_session`.
    ///
    /// Two calls undo it: the one `way_back` names puts the file back, then `setting.import` with
    /// the values of `left_session` puts them back in the session.
    #[command(name = "setting.save", effect = persist, undone_by = result, phase = background, scope = global,
              priority = interactive,
              prepared_at_boundary = save_prepare, applied_at_boundary = save_apply,
              checked_by = save_check,
              example(args = r#"{"all":true,"to":"user"}"#),
              errors = SAVE)]
    fn save(
        _args: &SaveArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The values moved and the file written.
    #[plan]
    fn save_plan(args: &SaveArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let to = match args.to {
            SaveTarget::User => "user",
            SaveTarget::Project => "project",
            SaveTarget::Platform => "platform",
            SaveTarget::AllProjects => "all-projects",
        };
        let mut plan = file_plan(format!("moves values of the session to the {to} file"))?;
        session::mark_plan(&mut plan, ctx, saved(args), MarkedChange::Save(args));
        Ok(plan)
    }

    fn save_prepare(
        args: &SaveArgs,
        result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        match args.to {
            SaveTarget::User => player::save_to_user(args, result, ctx),
            SaveTarget::Project | SaveTarget::Platform | SaveTarget::AllProjects => {
                author_work!(ctx, args, crate::commands::project::save_to_file)
            }
        }
    }

    fn save_apply(
        _args: &SaveArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Read again files of settings, all or one, and apply what changed.
    ///
    /// A file another tool rewrote replaces what the engine held of it: that version is kept first
    /// as a copy, which `way_back` names. `backup.restore` puts it back, and it is read again.
    #[command(name = "setting.file.reload", effect = control, undone_by = result, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = file_reload_prepare,
              applied_at_boundary = file_reload_apply,
              example(args = "{}"),
              example(args = r#"{"path":"project:settings/project.toml"}"#),
              errors = AUTHOR_BY_PATH)]
    fn file_reload(
        _args: &PathArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The files read again.
    #[plan]
    fn file_reload_plan(args: &PathArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        file_plan(match &args.path {
            Some(path) => format!("reads {path} again"),
            None => String::from("reads every file of settings again"),
        })
    }

    fn file_reload_prepare(
        args: &PathArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        let place = files::published_place(ctx);
        crate::commands::edit::prepare(ctx, |service| {
            files::reload_work(service, args, place.as_ref())
        })
    }

    fn file_reload_apply(
        _args: &PathArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        // What it takes away is a text kept as a copy, which then says how it comes back.
        ctx.site().took_nothing();
        files::written_apply(result, ctx)
    }

    /// Migrate a file of settings: former names renamed, the format brought up to date.
    ///
    /// The report says what was kept, renamed and dropped, with the value of each line dropped.
    #[command(name = "setting.file.migrate", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = file_migrate_prepare,
              applied_at_boundary = file_migrate_apply, checked_by = files::migrate_check,
              example(args = r#"{"path":"project:settings/project.toml"}"#),
              errors = WRITES_FILE_BY_PATH)]
    fn file_migrate(
        _args: &PathArgs,
        result: &mut MigrateResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::migrate_run(result, ctx)
    }

    /// The file migrated.
    #[plan]
    fn file_migrate_plan(args: &PathArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        file_plan(format!(
            "migrates {}",
            args.path.as_deref().unwrap_or_default()
        ))
    }

    fn file_migrate_prepare(
        args: &PathArgs,
        _result: &mut MigrateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        let place = files::published_place(ctx);
        crate::commands::edit::prepare(ctx, |service| {
            files::migrate_work(service, args, place.as_ref())
        })
    }

    fn file_migrate_apply(
        _args: &PathArgs,
        result: &mut MigrateResult,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::migrate_apply(result, ctx)
    }

    /// Pose values in the session, from a file of settings or given in the call.
    ///
    /// Each entry refused is said with its place; the others are posed. With `clear`, settings lose
    /// their own value in the same call; with `to: user`, both act on the player's file. The answer
    /// names, in `way_back`, the call that gives back what was there before.
    #[command(name = "setting.import", effect = control, undone_by = result, phase = background, scope = global,
              priority = interactive,
              prepared_at_boundary = import_prepare, applied_at_boundary = import_apply,
              checked_by = import_check,
              example(args = r#"{"values":[{"name":"setting.list_page_size","value":"20"}]}"#),
              example(args = r#"{"path":"project:exports/settings.json"}"#),
              errors = WRITE_FROM_FILE_OR_ALL_PROJECTS)]
    fn import(
        _args: &ImportArgs,
        result: &mut ImportResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::import_run(result, ctx)
    }

    /// The values posed in the session.
    #[plan]
    fn import_plan(args: &ImportArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let mut plan = Plan {
            summary: match &args.path {
                Some(path) => format!("poses the values of {path} in the session"),
                None => {
                    let place = match args.to {
                        ImportTarget::Session => "the session",
                        ImportTarget::User => "the player's file",
                    };
                    let (posed, cleared) = (args.values.len(), args.clear.len());
                    format!("poses {posed} values in {place} and removes {cleared}")
                }
            },
            ..Plan::default()
        };
        let source = args.to.source();
        let (targets, change) = many_writes(&args.values, source);
        session::mark_plan(&mut plan, ctx, targets, change);
        let cleared = MarkedTargets::Names {
            names: &args.clear,
            prefix: None,
            all: false,
        };
        session::mark_plan(&mut plan, ctx, cleared, MarkedChange::Clear(source));
        Ok(plan)
    }

    fn import_prepare(
        args: &ImportArgs,
        result: &mut ImportResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::import_prepare(args, result, ctx)
    }

    fn import_apply(
        _args: &ImportArgs,
        result: &mut ImportResult,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::import_apply(result, ctx)
    }

    // ----- S2, then a job that answers -----------------------------------------------------

    /// Give every value, or those a source writes, or write them in a JSON file.
    ///
    /// The file is written at the path given, in the form of the player's file.
    #[command(name = "setting.export", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, scope = global,
              prepared_at_boundary = export_prepare, checked_by = export_check,
              example(args = "{}"),
              example(args = r#"{"path":"project:exports/settings.json","include":"explicit"}"#),
              errors = FILE_WRITE_ERRORS)]
    fn export(
        args: &ExportArgs,
        result: &mut ExportResult,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        files::export_run(args, result, ctx)
    }

    /// The values given, or the file written.
    #[plan]
    fn export_plan(args: &ExportArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: match &args.path {
                Some(path) => format!("writes the values in {path}"),
                None => String::from("gives the values"),
            },
            ..Plan::default()
        })
    }

    fn export_prepare(
        args: &ExportArgs,
        result: &mut ExportResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::export_prepare(args, result, ctx)
    }

    fn export_check(
        registry: &t3dd_command::Registry,
        args: &ExportArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        files::export_check(registry, args, grants)
    }

    /// Compare two sides: sources of the registry, exports or files; the values that differ.
    #[command(name = "setting.diff", effect = observe, phase = background, scope = global,
              priority = interactive, prepared_at_boundary = diff_prepare,
              example(args = r#"{"a":{"source":"project"},"b":{"source":"effective"}}"#),
              errors = WRITE_FROM_FILE_OR_ALL_PROJECTS)]
    fn diff(
        _args: &DiffArgs,
        result: &mut DiffResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::diff_run(result, ctx)
    }

    fn diff_prepare(
        args: &DiffArgs,
        result: &mut DiffResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::diff_prepare(args, result, ctx)
    }

    /// Check files of settings: errors with line and column, masked values, merge conflicts.
    ///
    /// Without a path, the values of the project each platform that applies masks; with one,
    /// the file read again.
    #[command(name = "setting.file.check", effect = observe, phase = background,
              scope = global, priority = interactive, prepared_at_boundary = file_check_prepare,
              example(args = "{}"),
              example(args = r#"{"path":"project:settings/project.toml"}"#),
              errors = READS_FILE_BY_PATH)]
    fn file_check(
        _args: &PathArgs,
        result: &mut CheckResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::check_run(result, ctx)
    }

    fn file_check_prepare(
        args: &PathArgs,
        result: &mut CheckResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::check_prepare(args, result, ctx)
    }

    /// Merge three versions of a file of the author by name of setting; conflicts listed.
    ///
    /// Conflicts stay in the file, in `[[merge_conflict]]`; the file is written to `out` when
    /// given, nothing is written otherwise.
    #[command(name = "setting.file.merge", effect = persist, undone_by = t3dd_command::BACKUP_RESTORE,
              undo = recoverable, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = file_merge_prepare, checked_by = file_merge_check,
              example(args = r#"{"base":"project:a.base.toml","ours":"project:a.toml","theirs":"project:a.theirs.toml"}"#),
              errors = FILE_WRITE_ERRORS)]
    fn file_merge(
        _args: &MergeArgs,
        result: &mut MergeResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::merge_run(result, ctx)
    }

    /// The conflicts found, and the file written.
    #[plan]
    fn file_merge_plan(args: &MergeArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        file_plan(format!(
            "merges {} and {} from {}",
            args.ours, args.theirs, args.base
        ))
    }

    fn file_merge_prepare(
        args: &MergeArgs,
        result: &mut MergeResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::merge_prepare(args, result, ctx)
    }

    fn file_merge_check(
        registry: &t3dd_command::Registry,
        args: &MergeArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        files::merge_check(registry, args, grants)
    }

    /// Show what each synthetic machine would run: files that apply, values, limits, errors.
    #[command(name = "setting.machine.check", effect = observe, phase = background,
              scope = global, priority = background, prepared_at_boundary = machine_check_prepare,
              example(args = "{}"), example(args = r#"{"prefix":"setting."}"#),
              errors = READS_FILE)]
    fn machine_check(
        _args: &MachineCheckArgs,
        result: &mut MachineCheck,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::machine_run(result, ctx)
    }

    fn machine_check_prepare(
        args: &MachineCheckArgs,
        result: &mut MachineCheck,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        files::machine_prepare(args, result, ctx)
    }
}

/// The commands of the domain `setting`, seen from outside the crate: `commands::SET` is their
/// set, without the topics (`SETTING_COMMANDS` has both), with their lists of codes and the
/// marker of each, its name (`NAME`) and its reference (`REF`); their functions stay inside.
///
/// A system never sends one: their scope is `global`, and `SystemSendable`, which
/// `DeferredWriter::send` takes, is not theirs. This does not compile:
///
/// ```compile_fail
/// fn sendable<C: t3dd_command::SystemSendable>() {}
/// sendable::<t3dd_settings::commands::commands::SetCommand>();
/// ```
///
/// while the same command is a typed command:
///
/// ```
/// fn typed<C: t3dd_command::TypedCommand>() {}
/// typed::<t3dd_settings::commands::commands::SetCommand>();
/// ```
pub mod commands {
    pub use super::handlers::markers::*;
    pub use super::handlers::{AUTHOR_ERRORS, FILE_WRITE_ERRORS, LIST_ERRORS, READ_ERRORS, SET};
}

// The name of `setting.get` that `t3dd_command`, below this crate, cites, held once by
// `t3dd_command::grammar::cited_below`: it is the name declared here.
t3dd_base::named_below! {
    commands::GetCommand::NAME => t3dd_command::grammar::cited_below::SETTING_GET,
}

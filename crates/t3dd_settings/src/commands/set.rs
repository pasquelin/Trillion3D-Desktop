//! The commands `setting.*` (`docs/design/reglages.md` §9, amendment 16): generic, never one per
//! setting, declared once by the macro of `t3dd_command`, in the domain `setting` of the
//! foundation. Each runs where amendments 16 and 17 place it:
//!
//! | Where | Commands |
//! |-------|----------|
//! | at once, on the caller's thread | `search`, `get_schema`, `coverage.check` |
//! | a job the gate starts | `schema.generate` |
//! | S2, reading | `list`, `describe`, `get` without facts, `source.list`, `pending.list`, `selector.list`, `profile.list`, `profile.describe`, `profile.diff`, `platform.list`, `fact.list`, `file.list`, `get_fingerprint`, `user.list` |
//! | S2, in the pass | `set`, `clear`, `fact.simulate`, `fact.clear` |
//! | S2, in the pass, class `persist`, answered by the preparation | `user.set`, `user.clear`, `user.create` |
//! | S2, a job, S2 | the writes of `project.*`, `platform.*`, `profile.*`, `file.migrate`, `file.reload`, `import {path}` |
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

/// The commands of the domain `setting`, each a thin call to the module that does its work;
/// `commands::SET` is their set, without the topics (`SETTING_COMMANDS` has both).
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
#[t3dd_command::command_set]
pub mod commands {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, EditCtx, HandlerResult, JobCtx, JobStep, ObserveCtx,
        PersistCtx, Plan, Prepared,
    };

    use crate::codes;
    use crate::commands::answer::{
        catalog, failure, no_service, read_service, search as published_search,
    };
    use crate::commands::forms::{
        CheckResult, Cleared, CoverageResult, Description, DiffArgs, DiffResult, ExportArgs,
        ExportResult, FactClearArgs, FactList, FactSimulateArgs, FactsResult, FileList,
        FileWritten, FingerprintArgs, FingerprintResult, GetArgs, GetResult, ImportArgs,
        ImportResult, ListArgs, ListResult, MachineCheck, MachineCheckArgs, MatchClearArgs,
        MatchSetArgs, MergeArgs, MergeResult, MigrateResult, NameArgs, NamesArgs, OrderArgs,
        PathArgs, PendingResult, PlatformArgs, PlatformClearArgs, PlatformCreateArgs, PlatformList,
        PlatformSetArgs, ProfileArgs, ProfileClearArgs, ProfileDiffArgs, ProfileList,
        ProfileListArgs, ProfileRow, ProfileWriteArgs, ProjectSetArgs, ProvenanceResult, SaveArgs,
        SaveTarget, SchemaArgs, SchemaFormat, SchemaGenerateArgs, SchemaResult, SchemaWritten,
        SearchArgs, SearchResult, SelectorList, SetArgs, UserArgs, UserCreateArgs, UserCreated,
        UserList, UserSaved, Written,
    };
    use crate::commands::service::SettingsService;
    use crate::commands::{files, observe, player, session};
    use crate::decl::Source;

    /// The answer of the `persist` handlers of `setting.user.set`, `user.clear` and
    /// `user.create`, which are never called: the macro asks a handler of a `persist` command,
    /// but these commands pose their value at S2, in their preparation, which always answers
    /// and never starts a job; the file is written later by `setting.user.save`
    /// (`docs/design/reglages.md`, amendment 17, point 11). Reached, it is a fault of ours.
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
        let schema = catalog(ctx.registry())?.schema();
        let bytes = match args.format {
            SchemaFormat::Index => &schema.index,
            SchemaFormat::Full => &schema.full,
        };
        Ok(SchemaResult {
            fingerprint: schema.fingerprint.to_string(),
            schema: if args.fingerprint_only {
                String::new()
            } else {
                String::from_utf8_lossy(bytes).into_owned()
            },
        })
    }

    /// Report the settings whose declaration is incomplete, and the defaults still to measure.
    ///
    /// The check C-9 of every setting declared: the origin of its default, bounds and a unit for
    /// a number, a description, a group, a source, the reason of a moment that waits.
    #[command(name = "setting.coverage.check", effect = observe, phase = immediate,
              example(args = "{}"))]
    fn coverage_check(
        _args: &t3dd_command::NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<CoverageResult, CommandError> {
        Ok(published_search(ctx.registry())?.coverage().clone())
    }

    /// Write the schema of the settings in the project, for the editors of TOML.
    ///
    /// Written at `.t3dd/schema/settings.schema.json` unless a path is given, the former file
    /// kept. Every file of the author the engine writes names it on its first line.
    #[command(name = "setting.schema.generate", effect = persist, phase = background,
              priority = background, example(args = "{}"),
              errors(codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                     codes::AUTHOR_FILES_ABSENT, codes::WRONG_TYPE))]
    fn schema_generate(
        args: &SchemaGenerateArgs,
        result: &mut SchemaWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::schema_generate(args, result, ctx)
    }

    /// What `setting.schema.generate` would write.
    #[plan]
    fn schema_generate_plan(
        args: &SchemaGenerateArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        // Not prepared: its job always starts.
        Ok(Plan {
            summary: format!(
                "writes the schema at {}",
                args.path
                    .as_deref()
                    .unwrap_or(crate::commands::work::SCHEMA_PATH)
            ),
            starts_job: true,
            ..Plan::default()
        })
    }

    // ----- S2, reading ---------------------------------------------------------------------

    /// List the settings, a page at a time, with their effective value and its source.
    ///
    /// Filtered by prefix, module, group, value changed from the default, or value waiting for
    /// a reload. `next` is the cursor of the next page.
    #[command(name = "setting.list", effect = observe, scope = global,
              example(args = "{}"), example(args = r#"{"prefix":"setting.","limit":20}"#))]
    fn list(args: &ListArgs, ctx: &ObserveCtx<'_>) -> Result<ListResult, CommandError> {
        let by_name = published_search(ctx.registry())?.by_name();
        read_service(ctx, |service| Ok(observe::list(service, by_name, args)))
    }

    /// Describe a setting: its declaration, its default and why, its limits on this device.
    #[command(name = "setting.describe", effect = observe, scope = global,
              example(args = r#"{"name":"setting.list_page_size"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID))]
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
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::FILE_INVALID,
                     codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                     codes::AUTHOR_FILES_ABSENT, codes::WRONG_TYPE, codes::FACT_UNKNOWN,
                     codes::ARGUMENT_INVALID, codes::OUT_OF_RANGE, codes::FACT_CYCLE,
                     codes::DEFAULT_CYCLE, codes::USER_PROFILE_EXISTS, codes::SOURCE_NOT_ALLOWED))]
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
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID))]
    fn source_list(
        args: &NameArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ProvenanceResult, CommandError> {
        read_service(ctx, |service| observe::source_list(service, args))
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
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID))]
    fn profile_list(
        args: &ProfileListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ProfileList, CommandError> {
        read_service(ctx, |service| observe::profile_list(service, args))
    }

    /// Describe a profile: the values it poses, its parents resolved, its file and its line.
    #[command(name = "setting.profile.describe", effect = observe, scope = global,
              example(args = r#"{"selector":"render.level","profile":"high"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::PROFILE_UNKNOWN))]
    fn profile_describe(
        args: &ProfileArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ProfileRow, CommandError> {
        read_service(ctx, |service| observe::profile_describe(service, args))
    }

    /// Compare two profiles of one selector: the settings whose value differs.
    #[command(name = "setting.profile.diff", effect = observe, scope = global,
              example(args = r#"{"selector":"render.level","a":"low","b":"high"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::PROFILE_UNKNOWN))]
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
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID))]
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
    #[command(name = "setting.set", effect = control, scope = global,
              example(args = r#"{"name":"setting.list_page_size","value":"50"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY))]
    pub fn set(args: &SetArgs, result: &mut Written, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        let call = ctx.site().invocation();
        let outcome = ctx
            .with_module_state::<SettingsService, _>(|service| {
                let outcome = session::write(service, call, args, Source::Session)?;
                *result = session::written(service.registry(), &args.name, &outcome);
                Ok::<_, CommandError>(outcome)
            })
            .map_err(|_| no_service())??;
        for code in session::warnings_of(&outcome) {
            ctx.site().warn(code);
        }
        Ok(match outcome.status {
            crate::registry::types::WriteStatus::Done => Applied::Done,
            crate::registry::types::WriteStatus::Unchanged => Applied::Unchanged,
        })
    }

    /// The value before and after, the consumers told, what they redo, the reload awaited.
    #[plan]
    fn set_plan(args: &SetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        read_service(ctx, |service| {
            session::write_plan(service.registry(), args, Source::Session)
        })
    }

    /// Remove settings from the session: by name, by prefix, or all; what was under shows.
    #[command(name = "setting.clear", effect = control, scope = global,
              example(args = r#"{"names":["setting.list_page_size"]}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID))]
    fn clear(args: &NamesArgs, result: &mut Cleared, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        let call = ctx.site().invocation();
        *result = ctx
            .with_module_state::<SettingsService, _>(|service| {
                session::clear(service, call, args, Source::Session)
            })
            .map_err(|_| no_service())??;
        Ok(if result.removed == 0 {
            Applied::Unchanged
        } else {
            Applied::Done
        })
    }

    /// The entries each clear would remove.
    #[plan]
    fn clear_plan(args: &NamesArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        read_service(ctx, |service| {
            session::clear_plan(service.registry(), args, Source::Session)
        })
    }

    /// Replace facts of the machine for the session, to try another machine (development).
    #[command(name = "setting.fact.simulate", effect = control, scope = global,
              example(args = r#"{"facts":[{"name":"memory.total_bytes","value":"4294967296"}]}"#),
              errors(codes::FACT_UNKNOWN, codes::ARGUMENT_INVALID, codes::OUT_OF_RANGE))]
    fn fact_simulate(
        args: &FactSimulateArgs,
        result: &mut FactsResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let call = ctx.site().invocation();
        *result = ctx
            .with_module_state::<SettingsService, _>(|service| {
                session::simulate_facts(service, call, &args.facts)
            })
            .map_err(|_| no_service())??;
        Ok(facts_applied(result))
    }

    /// The facts replaced and the settings that read them.
    #[plan]
    fn fact_simulate_plan(
        args: &FactSimulateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        read_service(ctx, |service| {
            session::simulate_plan(service.registry(), &args.facts)
        })
    }

    /// Give simulated facts back to the machine: those named, or all.
    #[command(name = "setting.fact.clear", effect = control, scope = global,
              example(args = "{}"))]
    fn fact_clear(
        args: &FactClearArgs,
        result: &mut FactsResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let call = ctx.site().invocation();
        *result = ctx
            .with_module_state::<SettingsService, _>(|service| {
                session::clear_facts(service, call, &args.names)
            })
            .map_err(|_| no_service())??;
        Ok(facts_applied(result))
    }

    /// The facts given back and the settings that read them.
    #[plan]
    fn fact_clear_plan(args: &FactClearArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        read_service(ctx, |service| {
            Ok(session::clear_facts_plan(service, &args.names))
        })
    }

    // ----- S2, in the pass, the file of the player -----------------------------------------

    /// Set a setting in the player's file: posed now, the file written shortly after.
    ///
    /// The file is written `setting.user_save_delay_ms` after the last change of the profile,
    /// its former version kept; `name@user:<profile>` writes a user profile.
    #[command(name = "setting.user.set", effect = persist, scope = global,
              prepared_at_boundary = user_set_prepare,
              example(args = r#"{"name":"setting.list_page_size","value":"50"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY))]
    fn user_set(_args: &SetArgs, _ctx: &mut PersistCtx<'_>) -> Result<Written, CommandError> {
        Err(answered_at_preparation())
    }

    /// The value before and after in the player's file.
    #[plan]
    fn user_set_plan(args: &SetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        read_service(ctx, |service| {
            session::write_plan(service.registry(), args, Source::User)
        })
    }

    fn user_set_prepare(
        args: &SetArgs,
        result: &mut Written,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        player::user_set(args, result, ctx)
    }

    /// Remove settings from the player's file: by name, by prefix, or all.
    #[command(name = "setting.user.clear", effect = persist, scope = global,
              prepared_at_boundary = user_clear_prepare,
              example(args = r#"{"names":["setting.list_page_size"]}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID))]
    fn user_clear(_args: &NamesArgs, _ctx: &mut PersistCtx<'_>) -> Result<Cleared, CommandError> {
        Err(answered_at_preparation())
    }

    /// The entries each clear would remove from the player's file.
    #[plan]
    fn user_clear_plan(args: &NamesArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        read_service(ctx, |service| {
            session::clear_plan(service.registry(), args, Source::User)
        })
    }

    fn user_clear_prepare(
        args: &NamesArgs,
        result: &mut Cleared,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        player::user_clear(args, result, ctx)
    }

    /// Create a user profile, its starting values from the accessibility of the platform.
    #[command(name = "setting.user.create", effect = persist, scope = global,
              prepared_at_boundary = user_create_prepare,
              example(args = r#"{"profile":"guest"}"#),
              errors(codes::USER_PROFILE_EXISTS))]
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
    #[command(name = "setting.user.save", effect = persist, phase = background,
              scope = global, priority = background,
              prepared_at_boundary = user_save_prepare, applied_at_boundary = user_save_apply,
              example(args = "{}"), example(args = r#"{"profile":"guest"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::FILE_INVALID,
                     codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                     codes::AUTHOR_FILES_ABSENT, codes::WRONG_TYPE))]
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
    #[command(name = "setting.user.remove", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = user_remove_prepare,
              applied_at_boundary = user_remove_apply,
              example(args = r#"{"profile":"guest"}"#),
              errors(codes::UNKNOWN_USER))]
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
    #[command(name = "setting.project.set", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = project_set_prepare, applied_at_boundary = written_apply,
              example(args = r#"{"name":"setting.list_page_size","value":"50"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PROFILE_EXISTS,
                     codes::PROFILE_OUTSIDE_GROUP, codes::PROFILE_IN_USE))]
    fn project_set(
        _args: &ProjectSetArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The value written in the project.
    #[plan]
    fn project_set_plan(
        args: &ProjectSetArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!(
            "settings/project.toml: {} = {}",
            args.name, args.value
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
    #[command(name = "setting.project.clear", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = project_clear_prepare,
              applied_at_boundary = project_clear_apply,
              example(args = r#"{"names":["setting.list_page_size"]}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED))]
    fn project_clear(
        _args: &NamesArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The values removed from the project.
    #[plan]
    fn project_clear_plan(args: &NamesArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        file_plan(format!(
            "settings/project.toml: {} removed",
            names_text(args)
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

    /// What a clear names, for a plan.
    fn names_text(args: &NamesArgs) -> String {
        if args.all {
            return String::from("every value");
        }
        let mut parts = args.names.clone();
        if let Some(prefix) = &args.prefix {
            parts.push(format!("{prefix}*"));
        }
        parts.join(", ")
    }

    /// Set a value, or a limit of the device, in a platform file, keeping its form.
    #[command(name = "setting.platform.set", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = platform_set_prepare,
              applied_at_boundary = platform_set_apply,
              example(args = r#"{"platform":"small","name":"setting.list_page_size","value":"20"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PLATFORM_UNKNOWN, codes::PLATFORM_EXISTS,
                     codes::PLATFORM_NOT_LISTED, codes::FACT_UNKNOWN))]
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
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!("platform {}: {} written", args.platform, args.name))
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
    #[command(name = "setting.platform.clear", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = platform_clear_prepare,
              applied_at_boundary = platform_clear_apply,
              example(args = r#"{"platform":"small","names":["setting.list_page_size"]}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PLATFORM_UNKNOWN, codes::PLATFORM_EXISTS,
                     codes::PLATFORM_NOT_LISTED, codes::FACT_UNKNOWN))]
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
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!("platform {}: entries removed", args.platform))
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
    #[command(name = "setting.platform.create", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = platform_create_prepare,
              applied_at_boundary = platform_create_apply,
              example(args = r#"{"platform":"small","conditions":[{"fact":"memory.total_bytes","max":8589934592.0}]}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PLATFORM_UNKNOWN, codes::PLATFORM_EXISTS,
                     codes::PLATFORM_NOT_LISTED, codes::FACT_UNKNOWN))]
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
        _args: &PlatformCreateArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Remove a platform file, its last version kept, and take it out of the order.
    #[command(name = "setting.platform.remove", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = platform_remove_prepare,
              applied_at_boundary = platform_remove_apply,
              example(args = r#"{"platform":"small"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PLATFORM_UNKNOWN, codes::PLATFORM_EXISTS,
                     codes::PLATFORM_NOT_LISTED, codes::FACT_UNKNOWN))]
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
    #[command(name = "setting.platform.match.set", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = match_set_prepare, applied_at_boundary = match_set_apply,
              example(args = r#"{"platform":"small","conditions":[{"fact":"os","equals":"linux"}]}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PLATFORM_UNKNOWN, codes::PLATFORM_EXISTS,
                     codes::PLATFORM_NOT_LISTED, codes::FACT_UNKNOWN))]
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
    #[command(name = "setting.platform.match.clear", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = match_clear_prepare,
              applied_at_boundary = match_clear_apply,
              example(args = r#"{"platform":"small","all":true}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PLATFORM_UNKNOWN, codes::PLATFORM_EXISTS,
                     codes::PLATFORM_NOT_LISTED, codes::FACT_UNKNOWN))]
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
    #[command(name = "setting.platform.order.set", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = order_set_prepare, applied_at_boundary = order_set_apply,
              example(args = r#"{"order":["small","large"]}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PLATFORM_UNKNOWN, codes::PLATFORM_EXISTS,
                     codes::PLATFORM_NOT_LISTED, codes::FACT_UNKNOWN))]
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
    #[command(name = "setting.profile.create", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_create_prepare,
              applied_at_boundary = profile_create_apply,
              example(args = r#"{"selector":"render.level","profile":"ultra","extends":"high"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PROFILE_EXISTS,
                     codes::PROFILE_OUTSIDE_GROUP, codes::PROFILE_IN_USE))]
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
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!(
            "creates the profile {} of {}",
            args.profile, args.selector
        ))
    }

    fn profile_create_prepare(
        args: &ProfileWriteArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        author_work!(ctx, args, crate::commands::project::profile_create)
    }

    fn profile_create_apply(
        _args: &ProfileWriteArgs,
        result: &mut FileWritten,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::written_apply(result, ctx)
    }

    /// Change a profile; one shipped by the engine is replaced by one of the project.
    #[command(name = "setting.profile.set", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_set_prepare,
              applied_at_boundary = profile_set_apply,
              example(args = r#"{"selector":"render.level","profile":"high","values":[{"name":"setting.list_page_size","value":"20"}]}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PROFILE_EXISTS,
                     codes::PROFILE_OUTSIDE_GROUP, codes::PROFILE_IN_USE))]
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
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!(
            "changes the profile {} of {}",
            args.profile, args.selector
        ))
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
    #[command(name = "setting.profile.clear", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_clear_prepare,
              applied_at_boundary = profile_clear_apply,
              example(args = r#"{"selector":"render.level","profile":"high","all":true}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PROFILE_EXISTS,
                     codes::PROFILE_OUTSIDE_GROUP, codes::PROFILE_IN_USE))]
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
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!(
            "clears the profile {} of {}",
            args.profile, args.selector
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
    #[command(name = "setting.profile.remove", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = profile_remove_prepare,
              applied_at_boundary = profile_remove_apply,
              example(args = r#"{"selector":"render.level","profile":"ultra"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PROFILE_EXISTS,
                     codes::PROFILE_OUTSIDE_GROUP, codes::PROFILE_IN_USE))]
    fn profile_remove(
        _args: &ProfileArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The profile removed.
    #[plan]
    fn profile_remove_plan(
        args: &ProfileArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        file_plan(format!(
            "removes the profile {} of {}",
            args.profile, args.selector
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
    /// To the player's file, they are posed at once and the file written shortly after; to a
    /// file of the author, the file is edited keeping its form. They leave the session unless
    /// `keep_in_session`.
    #[command(name = "setting.save", effect = persist, phase = background, scope = global,
              priority = interactive,
              prepared_at_boundary = save_prepare, applied_at_boundary = save_apply,
              example(args = r#"{"all":true,"to":"user"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED, codes::PLATFORM_UNKNOWN, codes::PLATFORM_EXISTS,
                     codes::PLATFORM_NOT_LISTED, codes::FACT_UNKNOWN))]
    fn save(
        _args: &SaveArgs,
        result: &mut FileWritten,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        crate::commands::edit::run(result, ctx)
    }

    /// The values moved and the file written.
    #[plan]
    fn save_plan(args: &SaveArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let to = match args.to {
            SaveTarget::User => "user",
            SaveTarget::Project => "project",
            SaveTarget::Platform => "platform",
        };
        file_plan(format!("moves values of the session to the {to} file"))
    }

    fn save_prepare(
        args: &SaveArgs,
        _result: &mut FileWritten,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        match args.to {
            SaveTarget::User => player::save_to_user(args, ctx),
            SaveTarget::Project | SaveTarget::Platform => {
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
    #[command(name = "setting.file.reload", effect = control, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = file_reload_prepare,
              applied_at_boundary = file_reload_apply,
              example(args = "{}"),
              example(args = r#"{"path":"project:settings/project.toml"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT,
                     codes::WRITTEN_NOT_APPLIED))]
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
        files::written_apply(result, ctx)
    }

    /// Migrate a file of settings: former names renamed, the format brought up to date.
    ///
    /// The report says what was kept, renamed and dropped, with the value of each line dropped.
    #[command(name = "setting.file.migrate", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = file_migrate_prepare,
              applied_at_boundary = file_migrate_apply,
              example(args = r#"{"path":"project:settings/project.toml"}"#),
              errors(codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                     codes::AUTHOR_FILES_ABSENT, codes::WRONG_TYPE))]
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
    /// Each entry refused is said with its place; the others are posed.
    #[command(name = "setting.import", effect = control, phase = background, scope = global,
              priority = interactive,
              prepared_at_boundary = import_prepare, applied_at_boundary = import_apply,
              example(args = r#"{"values":[{"name":"setting.list_page_size","value":"20"}]}"#),
              example(args = r#"{"path":"project:exports/settings.json"}"#),
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT))]
    fn import(
        _args: &ImportArgs,
        result: &mut ImportResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        files::import_run(result, ctx)
    }

    /// The values posed in the session.
    #[plan]
    fn import_plan(args: &ImportArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: match &args.path {
                Some(path) => format!("poses the values of {path} in the session"),
                None => format!("poses {} values in the session", args.values.len()),
            },
            ..Plan::default()
        })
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

    /// Give every value, or those a source writes, or write them in a file of the player.
    #[command(name = "setting.export", effect = persist, scope = global,
              prepared_at_boundary = export_prepare, checked_by = export_check,
              example(args = "{}"),
              example(args = r#"{"path":"project:exports/settings.json","include":"explicit"}"#),
              errors(codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                     codes::AUTHOR_FILES_ABSENT, codes::WRONG_TYPE))]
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
              errors(codes::UNKNOWN, codes::NOT_PER_TRACK, codes::UNKNOWN_TRACK,
                     codes::NOT_PER_OUTPUT, codes::UNKNOWN_OUTPUT, codes::NOT_PER_USER,
                     codes::UNKNOWN_USER, codes::ADDRESS_INVALID, codes::WRONG_TYPE,
                     codes::OUT_OF_RANGE, codes::NOT_IN_CHOICES, codes::PROFILE_UNKNOWN,
                     codes::TEXT_TOO_LONG, codes::LIST_TOO_LONG, codes::ARGUMENT_INVALID,
                     codes::SOURCE_NOT_ALLOWED, codes::NOT_WRITABLE_BY_PLAYER,
                     codes::BEYOND_DEVICE_LIMIT, codes::BUILD_TIME, codes::INVALID_COMBINATION,
                     codes::IMPOSED_BY_AUTHORITY, codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW,
                     codes::FILE_FORMAT_UNKNOWN, codes::AUTHOR_FILES_ABSENT))]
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
              errors(codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                     codes::AUTHOR_FILES_ABSENT, codes::WRONG_TYPE))]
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
    #[command(name = "setting.file.merge", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = file_merge_prepare, checked_by = file_merge_check,
              example(args = r#"{"base":"project:a.base.toml","ours":"project:a.toml","theirs":"project:a.theirs.toml"}"#),
              errors(codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                     codes::AUTHOR_FILES_ABSENT, codes::WRONG_TYPE))]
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
              errors(codes::FILE_INVALID, codes::FILE_VERSION_TOO_NEW, codes::FILE_FORMAT_UNKNOWN,
                     codes::AUTHOR_FILES_ABSENT, codes::WRONG_TYPE))]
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

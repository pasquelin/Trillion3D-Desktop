//! The file of the player and of its profiles (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, §9, `191-reglages-decision-016-validation.md` points 9 and 10):
//! `setting.user.set`, `user.clear`, `user.create` and
//! `save {to: user}` pose their value at once, at S2, in the user source (the person hears the
//! volume change while dragging the slider) and mark the file to write; `setting.user.save`
//! writes it later, `setting.user_save_delay_ms` after the last change, one write per profile
//! at a time; `setting.user.remove` takes its file away in a job, its last version kept, then
//! the profile out at S2 once the file is gone.
//!
//! A replayed call writes no file (`002-boucle-d-image` A7.7): its writes
//! mark nothing, and a `setting.user.save` it makes answers « not written » without a job.

use t3dd_collections::ContentHash;
use t3dd_command::{
    Applied, CommandError, ControlCtx, EditCtx, FileWrite, JobCtx, JobState, JobStep, Prepared,
    StoragePath, StorageRoot,
};

use crate::address::{Address, UserProfileId};
use crate::codes;
use crate::commands::answer::{
    ValueTexts, catalog, failure, no_service, refusal_error, settings_file_error,
};
use crate::commands::edit::{name_key, replace_unchanged};
use crate::commands::files::published_place;
use crate::commands::former::{Former, say_way_back, session_value};
use crate::commands::forms::{
    Cleared, FileWritten, ImportTarget, NamesArgs, SaveArgs, SetArgs, UserArgs, UserCreateArgs,
    UserCreated, UserSaved, Written,
};
use crate::commands::observe::{Aim, Said, states_of, written_said};
use crate::commands::service::{SettingsService, replayed};
use crate::commands::session::{
    clear, clear_one, internal, session_keys, try_write, warnings_of, write, written,
};
use crate::decl::Source;
use crate::file::{
    FileLimits, KeptEntries, SettingsFileError, UserFilePlace, aside_name, aside_or_conflict,
    parse_player_file_keeping, read_settings_text, stamp_of_today, write_player_file,
};
use crate::index::SettingKey;
use crate::own::RegistrySettings;
use crate::registry::types::{
    ReplyOutcome, SettingTarget, SettingsEntry, WriteRequest, WriteStatus,
};
use crate::source::{FileLayer, FileOrigin, SourceSnapshot, prepare_source};

/// The member of the object `meta` of the player's file that says the version of the game:
/// a name of format, kept from the file read.
const GAME_VERSION: &str = "game_version";

/// Where the files of the player lie: the place the facade publishes with the registry of
/// commands (`published`); a shipped game without it writes the file `setting.user_file`
/// names.
pub(crate) fn user_place(
    published: Option<UserFilePlace>,
    service: &SettingsService,
) -> Result<UserFilePlace, CommandError> {
    if let Some(place) = published {
        return Ok(place);
    }
    let named = &service.file_settings().user_file;
    if crate::commands::answer::shipped(service.registry())
        && !named.is_empty()
        && let Some(file) = StoragePath::new(StorageRoot::User, named)
    {
        return Ok(UserFilePlace::at(file));
    }
    Err(failure(
        t3dd_command::codes::UNAVAILABLE,
        String::from(
            "the place of the files of the player is not published: the facade publishes it with the registry of commands",
        ),
    ))
}

/// The answer of a write of the user source, prepared at S2: posed in the pass and answered at
/// once (a dry run asks the registry the same question).
pub(crate) fn user_set(
    args: &SetArgs,
    result: &mut Written,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
    let commands = ctx.site().registry();
    let dry_run = ctx.site().dry_run();
    let (outcome, way_back) = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let mut former = Former::of(ImportTarget::User);
            former.keep_named(service.registry(), &args.name);
            let outcome = if dry_run {
                try_write(service.registry(), args, Source::User)?
            } else {
                write(service, call, commands, args, Source::User)?
            };
            *result = written(service.registry(), &args.name, &outcome);
            Ok::<_, CommandError>((outcome, former.way_back(service.registry())))
        })
        .map_err(|_| no_service())??;
    say_way_back(way_back, ctx.site());
    for code in warnings_of(&outcome, &result.state) {
        ctx.site().warn(code);
    }
    Ok(Prepared::Answered(match outcome.status {
        WriteStatus::Done => Applied::Done,
        WriteStatus::Unchanged => Applied::Unchanged,
    }))
}

/// `setting.user.clear`, prepared at S2: entries removed from the user source.
pub(crate) fn user_clear(
    args: &NamesArgs,
    result: &mut Cleared,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
    let commands = ctx.site().registry();
    let dry_run = ctx.site().dry_run();
    let (said, way_back);
    (*result, said, way_back) = ctx
        .with_module_state::<SettingsService, _>(|service| {
            if dry_run {
                let cleared = Cleared {
                    removed: crate::commands::session::clear_count(
                        service.registry(),
                        args,
                        Source::User,
                    )?,
                    states: Vec::new(),
                    refused: Vec::new(),
                };
                return Ok::<_, CommandError>((cleared, Said::default(), None));
            }
            let mut former = Former::of(ImportTarget::User);
            let (cleared, said) = clear(service, call, commands, args, &mut former)?;
            Ok((cleared, said, former.way_back(service.registry())))
        })
        .map_err(|_| no_service())??;
    say_way_back(way_back, ctx.site());
    for code in said.codes() {
        ctx.site().warn(code);
    }
    Ok(Prepared::Answered(if result.removed == 0 {
        Applied::Unchanged
    } else {
        Applied::Done
    }))
}

/// `setting.user.create`, prepared at S2: the profile comes in, its starting values written
/// from the facts of the platform unless `from_platform` is false, its file to write.
pub(crate) fn user_create(
    args: &UserCreateArgs,
    result: &mut UserCreated,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
    let commands = ctx.site().registry();
    let dry_run = ctx.site().dry_run();
    let id = UserProfileId(name_key(&args.profile)?);
    *result = ctx
        .with_module_state::<SettingsService, _>(|service| {
            if service.registry().context_of(Address::User(id)).is_some() {
                return Err(failure(
                    codes::USER_PROFILE_EXISTS,
                    format!(
                        "{id}: a user profile of this name is alive; setting.user.list lists them"
                    ),
                ));
            }
            if dry_run {
                return Ok(UserCreated {
                    profile: args.profile.clone(),
                    values: Vec::new(),
                });
            }
            let posed = service
                .create_user(call, commands, id)
                .map_err(|error| failure(codes::USER_PROFILE_EXISTS, error.to_string()))?;
            if args.from_platform == Some(false) {
                for (key, _) in &posed {
                    let target = format!("{}{}", service.registry().name(*key), Address::User(id));
                    // Its answer keeps no place for a refusal: a note of the lot.
                    if let Some(cleared) = clear_one(
                        service,
                        call,
                        commands,
                        target.into_boxed_str(),
                        Source::User,
                    ) {
                        service.note_refused(&cleared.refused);
                    }
                }
            }
            let registry = service.registry();
            let mut texts = ValueTexts::new(registry.decl_index());
            let mut values = Vec::new();
            for (key, _) in &posed {
                let name = String::from(registry.name(*key));
                states_of(
                    registry,
                    &mut texts,
                    *key,
                    Address::User(id),
                    &name,
                    &mut values,
                )?;
            }
            Ok(UserCreated {
                profile: args.profile.clone(),
                values,
            })
        })
        .map_err(|_| no_service())??;
    ctx.site().undone_by(
        crate::commands::set::commands::UserRemoveCommand::NAME,
        &UserArgs {
            profile: Some(args.profile.clone()),
        },
    );
    Ok(Prepared::Answered(Applied::Done))
}

/// `setting.save {to: user}`, prepared at S2: the values of the session written in the user
/// source, and taken out of the session unless they stay: the answer gives them, and names the
/// call that gives the player's file its values back.
pub(crate) fn save_to_user(
    args: &SaveArgs,
    result: &mut FileWritten,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
    let commands = ctx.site().registry();
    let dry_run = ctx.site().dry_run();
    let saved = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let keys = session_keys(service.registry(), args)?;
            // All or nothing: every value checked by the registry before one is posed
            // (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 5).
            // Each request beside the name it clears from the session.
            let mut requests = Vec::with_capacity(keys.len());
            // A write of the user source under a value of the session is masked by it, and
            // answers `Done`: each value saved counts.
            let mut changes = 0_u32;
            for key in keys {
                let registry = service.registry();
                let name: Box<str> = Box::from(registry.name(key));
                let Some(entry) = registry.session.get(key.index()).and_then(Option::as_ref) else {
                    continue;
                };
                let request = WriteRequest {
                    target: SettingTarget::Name(name.clone()),
                    value: entry.value.clone(),
                    source: Source::User,
                    dry_run,
                };
                let outcome = registry
                    .try_write(&request)
                    .map_err(|refusal| refusal_error(registry, registry.name(key), &refusal))?;
                if outcome.status == WriteStatus::Done {
                    changes += 1;
                }
                requests.push((name, request));
            }
            if dry_run {
                return Ok((changes, Said::default(), None));
            }
            let mut former = Former::of(ImportTarget::User);
            for (name, _) in &requests {
                former.keep_named(service.registry(), name);
            }
            let mut saved = 0_u32;
            let mut posed = Vec::with_capacity(requests.len());
            // The settings whose lines a judgment refused: nothing more said of them.
            let mut refused_keys: std::collections::HashSet<crate::index::SettingKey> =
                std::collections::HashSet::new();
            for (name, request) in requests {
                let value = request.value.clone();
                match service.apply_call(call, commands, SettingsEntry::Write(request)) {
                    ReplyOutcome::Written(Ok(outcome)) => {
                        if outcome.status == WriteStatus::Done {
                            saved += 1;
                        }
                        posed.push(outcome.key);
                        refused_keys
                            .extend(outcome.refused.iter().filter_map(|(_, _, error)| error.key));
                        service.note_refused(&outcome.refused);
                    }
                    ReplyOutcome::Written(Err(refusal)) => {
                        return Err(refusal_error(service.registry(), &name, &refusal));
                    }
                    _ => return Err(internal()),
                }
                if !args.keep_in_session
                    && let Some(cleared) =
                        clear_one(service, call, commands, name.clone(), Source::Session)
                {
                    if cleared.removed > 0 {
                        result.left_session.extend(session_value(
                            service.registry(),
                            &name,
                            &value,
                        ));
                    }
                    refused_keys
                        .extend(cleared.refused.iter().filter_map(|(_, _, error)| error.key));
                    service.note_refused(&cleared.refused);
                }
            }
            posed.retain(|key| !refused_keys.contains(key));
            let aim = Aim::Direct(crate::Position::direct(Source::User, false));
            for &key in &posed {
                service.say_saved_waits_again(call, key, aim);
            }
            // What the values saved say once the session gave them up, as any write
            // (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): masked when the session keeps them.
            // Judged on the common row alone, no state of another row built.
            let registry = service.registry();
            let mut texts = ValueTexts::new(registry.decl_index());
            let said = posed.into_iter().fold(Said::default(), |said, key| {
                said.and(written_said(
                    registry,
                    &mut texts,
                    (key, Address::Common),
                    aim,
                ))
            });
            Ok((saved, said, former.way_back(registry)))
        })
        .map_err(|_| no_service())??;
    let (saved, said, way_back) = saved;
    say_way_back(way_back, ctx.site());
    for code in said.codes() {
        ctx.site().warn(code);
    }
    Ok(Prepared::Answered(if saved == 0 {
        Applied::Unchanged
    } else {
        Applied::Done
    }))
}

/// What a write of a file of the player carries from its preparation to its job and to its
/// end applied: the copy of its source, made at S2.
pub(crate) struct UserWrite {
    profile: Option<UserProfileId>,
    /// The count of changes of the profile the copy was made at.
    generation: u64,
    path: StoragePath,
    source: SourceSnapshot,
    /// The settings whose list from this file the registry refused for the cap since it last
    /// loaded it: kept as written, whatever the cap at the write.
    refused_lists: Vec<crate::index::SettingKey>,
    own: RegistrySettings,
    limits: FileLimits,
    /// `setting.unreadable_user_file_suffix`: what an unreadable file is renamed with.
    suffix: String,
    /// The file as the job left it (written, or found the same): set by the job once its
    /// reads are answered, given to the registry at the end applied.
    origin: Option<FileOrigin>,
    /// The hash of the file as the registry last read or wrote it; none when it never did.
    held: Option<ContentHash>,
    /// The settings marked `admin` the file says otherwise than the registry: written back as the
    /// file says them, never from memory.
    unapplied: Vec<SettingKey>,
    /// Whether the call may set aside a file it cannot read: not while such an entry waits, but for
    /// a caller with the scope `admin` who is not the service.
    sets_aside: bool,
    /// Whether the job found the file changed by another program.
    overtaken: bool,
}

/// The copy of the user source of `profile` (`None`: the file of the user), as the registry
/// holds it now, and the settings whose list from its file it refused for the cap.
fn user_source(
    service: &SettingsService,
    profile: Option<UserProfileId>,
) -> Result<(SourceSnapshot, Vec<crate::index::SettingKey>), CommandError> {
    let registry = service.registry();
    match profile {
        None => Ok((
            registry.user_snapshot(),
            registry.user_refused_lists.clone(),
        )),
        Some(id) => {
            let ctx = registry.context_of(Address::User(id)).ok_or_else(|| {
                refusal_error(
                    registry,
                    &id.to_string(),
                    &crate::registry::types::Refusal::UnknownUser,
                )
            })?;
            // The values only: the rest of the own source is not written in the file.
            let (values, refused_lists) = registry
                .context(ctx)
                .map(|context| (context.own.values.clone(), context.refused_lists.clone()))
                .unwrap_or_default();
            Ok((
                SourceSnapshot {
                    values,
                    ..SourceSnapshot::default()
                },
                refused_lists,
            ))
        }
    }
}

/// `setting.user.save`, prepared at S2: the copy of the source of the profile, and its count of
/// changes; a replayed call answers « not written » without a job. Every write holds the file
/// of its profile until its end applied, whoever calls it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 3): while another work holds it, the call waits. The service's own call
/// that cannot start is due again later, or not before the next change when the place of the
/// files is not published (a cause that does not change by itself).
pub(crate) fn user_save_prepare(
    args: &UserArgs,
    result: &mut UserSaved,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
    let dry_run = ctx.site().dry_run();
    let profile = args
        .profile
        .as_deref()
        .map(|name| name_key(name).map(UserProfileId))
        .transpose()?;
    if replayed(call) {
        result.written = false;
        return Ok(Prepared::Answered(Applied::Unchanged));
    }
    let published = published_place(ctx);
    let admin = ctx.caller_grants().admin();
    let prepared = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let own_call = call.source == service.save_source();
            let generation = service.user_generation(profile);
            let place = match user_place(published, service) {
                Ok(place) => place,
                Err(error) => {
                    if own_call {
                        service.stall_user_save(profile);
                    }
                    return Err(error);
                }
            };
            let made = (|| -> Result<Option<UserWrite>, CommandError> {
                let path = match profile {
                    None => place.file().clone(),
                    Some(id) => place.profile_file(id).ok_or_else(|| {
                        failure(
                            t3dd_command::codes::INVALID_ARGUMENTS,
                            format!("{id}: no file of a profile of this name"),
                        )
                    })?,
                };
                // The file held first, the copy made after: a call that waits copies nothing.
                // The service's own call holds the file already: it marked it running.
                let holds = !own_call && !dry_run;
                if holds && !service.hold_user_file(profile) {
                    return Ok(None);
                }
                let (source, refused_lists) = match user_source(service, profile) {
                    Ok(source) => source,
                    Err(error) => {
                        if holds {
                            service.unhold_user_file(profile);
                        }
                        return Err(error);
                    }
                };
                let layer = profile.map_or(FileLayer::User, FileLayer::UserProfile);
                let unapplied: Vec<SettingKey> = service.unapplied_of(layer).collect();
                Ok(Some(UserWrite {
                    held: service.user_file_held(profile),
                    sets_aside: unapplied.is_empty() || admin && !own_call,
                    unapplied,
                    overtaken: false,
                    profile,
                    generation,
                    path,
                    source,
                    refused_lists,
                    own: service.registry().registry_settings().clone(),
                    limits: service.file_settings().file_limits(),
                    suffix: service.file_settings().unreadable_user_file_suffix.clone(),
                    origin: None,
                }))
            })();
            // The service's own call that cannot start: its file is due again later.
            if own_call && made.is_err() {
                service.user_saved(profile, generation, false);
            }
            made
        })
        .map_err(|_| no_service())??;
    Ok(match prepared {
        Some(write) => {
            result.path = write.path.to_text();
            Prepared::Job(Box::new(write))
        }
        None => Prepared::Later,
    })
}

/// Sets the file `path` of the player, which gives nothing to write back, aside before a write over
/// it; the journal says its new name, as at the start: its choices are there, no more in force.
fn set_aside(ctx: &mut JobCtx<'_>, path: &StoragePath, suffix: &str) -> Result<(), CommandError> {
    let aside = aside_name(&mut ctx.files(), path, suffix, &stamp_of_today())
        .and_then(|aside| {
            let set = ctx.set_aside(path, &aside);
            aside_or_conflict(aside, set)
        })
        .map_err(|error| settings_file_error(&error))?;
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the file of the player cannot be read: set aside as {}, never read again",
        aside.to_text()
    );
    Ok(())
}

/// The refusal of a write over the file `path` that another program changed, noted for the end
/// applied: the service then waits for a reading of the file.
fn overtaken(ctx: &mut JobCtx<'_>, path: &StoragePath) -> CommandError {
    if let Some(write) = ctx
        .handed()
        .and_then(|handed| handed.downcast_mut::<UserWrite>())
    {
        write.overtaken = true;
    }
    settings_file_error(&SettingsFileError::Conflict {
        path: path.to_text().into_boxed_str(),
    })
}

/// The copy `source` with each setting of `keys` as the file says it (`said`): posed, or absent.
fn source_with(
    source: &SourceSnapshot,
    keys: &[SettingKey],
    said: Option<&SourceSnapshot>,
) -> SourceSnapshot {
    let mut source = source.clone();
    source.values.retain(|(key, _)| !keys.contains(key));
    source.values.extend(
        keys.iter()
            .filter_map(|key| Some((*key, said?.get(*key)?.clone()))),
    );
    source.values.sort_unstable_by_key(|(key, _)| *key);
    source
}

/// The job of `setting.user.save`: the file written from the copy, keeping what the file read
/// holds that was not applied (unknown names, absent modules, refused values, the `meta`).
pub(crate) fn user_save_run(
    result: &mut UserSaved,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let index = catalog(ctx.registry())?.index();
    // What the job reads of the handed state besides the copy, taken once.
    let (path, limits, suffix, layer, sets_aside) = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<UserWrite>())
        .map(|write| {
            let layer = write
                .profile
                .map_or(FileLayer::User, FileLayer::UserProfile);
            (
                write.path.clone(),
                write.limits,
                write.suffix.clone(),
                layer,
                write.sets_aside,
            )
        })
        .ok_or_else(internal)?;
    let dry_run = ctx.dry_run();
    let mut read = match read_settings_text(&mut ctx.files(), &path, &limits) {
        Ok(read) => read,
        // A file that cannot be read (too big, not UTF-8) is set aside, as at the start
        // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.13, `001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 4), then written anew.
        Err(SettingsFileError::Invalid(_)) if !dry_run => {
            if !sets_aside {
                return Err(overtaken(ctx, &path));
            }
            set_aside(ctx, &path, &suffix)?;
            None
        }
        // A file of a newer engine, even one that is not UTF-8 here, is never written over:
        // nothing to write, nothing to retry, as for one read whole.
        Err(SettingsFileError::VersionTooNew) => {
            result.path = path.to_text();
            result.written = false;
            return Ok(JobStep::Done);
        }
        Err(error) => return Err(settings_file_error(&error)),
    };
    let path_text = path.to_text();
    // The copy made at S2 is read where it was handed: nothing of it is copied again.
    let write = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<UserWrite>())
        .ok_or_else(internal)?;
    // What the file says of the settings that wait for the scope `admin`, when there are some.
    let mut said: Option<SourceSnapshot> = None;
    let (whole_refused, kept) = match &read {
        Some(read) => {
            let origin = FileOrigin {
                layer,
                path: Box::from(path_text.as_str()),
                content: read.content,
            };
            let (parsed, kept) = parse_player_file_keeping(
                &read.text,
                origin,
                index,
                &write.own,
                &limits,
                &write.refused_lists,
            );
            let whole_refused = parsed.whole_refused;
            said = (!write.unapplied.is_empty())
                .then(|| prepare_source(&SourceSnapshot::default(), parsed).snapshot);
            (whole_refused, kept)
        }
        None => (false, KeptEntries::default()),
    };
    if kept.is_too_new() {
        // A file of a newer engine is never written over: nothing to write, nothing to retry.
        result.path = path_text;
        result.written = false;
        return Ok(JobStep::Done);
    }
    // A text that is no JSON gives no entry to copy back: written over, every choice it holds would
    // go with it. It is set aside like a file that cannot be read.
    if whole_refused && !dry_run {
        if !sets_aside {
            return Err(overtaken(ctx, &path));
        }
        set_aside(ctx, &path, &suffix)?;
        read = None;
    }
    // Taken again: the storage was lent meanwhile.
    let write = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<UserWrite>())
        .ok_or_else(internal)?;
    let game_version = kept
        .meta()
        .iter()
        .find(|(name, _)| &**name == GAME_VERSION)
        .and_then(|(_, text)| serde_json::from_str::<String>(text).ok())
        .unwrap_or_default();
    let mut text = String::new();
    let as_the_file_says = (!write.unapplied.is_empty())
        .then(|| source_with(&write.source, &write.unapplied, said.as_ref()));
    let source = as_the_file_says.as_ref().unwrap_or(&write.source);
    let held = write.held;
    write_player_file(index, source, &kept, &game_version, &mut text)
        .map_err(|error| settings_file_error(&error))?;
    // A file that already says it is kept as it is: no temporary, no copy kept
    // (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 8).
    let (written, content) = match &read {
        Some(read) if read.text == text => (false, Some(read.content)),
        // Another program changed it since the registry read it: what it says now would go.
        Some(read) if held.is_some_and(|held| held != read.content) => {
            return Err(overtaken(ctx, &path));
        }
        _ => {
            let written = replace_unchanged(
                ctx,
                &[FileWrite {
                    path: &path,
                    bytes: text.as_bytes(),
                }],
                &[read.as_ref().map(|read| read.content)],
            )?;
            let content = written.files.first().map(|file| file.hash);
            (!written.dry_run, content.filter(|_| !written.dry_run))
        }
    };
    // The results set whole, once every read is answered: the file as the job leaves it,
    // which the end applied gives the registry.
    let origin = content.map(|content| FileOrigin {
        layer,
        path: Box::from(path_text.as_str()),
        content,
    });
    if let Some(write) = ctx
        .handed()
        .and_then(|handed| handed.downcast_mut::<UserWrite>())
    {
        write.origin = origin;
    }
    result.path = path_text;
    result.written = written;
    Ok(JobStep::Done)
}

/// The end applied of `setting.user.save`, at S2: the profile marked written when nothing
/// changed since the copy, due again otherwise; a write that failed is tried again later.
pub(crate) fn user_save_apply(
    _result: &mut UserSaved,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    let Some(Ok(write)) = ctx
        .take_handed()
        .map(|handed| handed.downcast::<UserWrite>())
    else {
        return Err(internal());
    };
    if ctx.dry_run() {
        return Ok(JobStep::Done);
    }
    // A job finished has written the file, found it saying the same, or found one of a newer
    // engine, which is never written: either way nothing waits; a job that failed is tried
    // again later. The file as the job left it is the one the registry holds from now:
    // `setting.file.list` names it, a reading of it unchanged changes nothing.
    let written = ctx.job_outcome() == JobState::Finished;
    let UserWrite {
        profile,
        generation,
        origin,
        path,
        overtaken,
        ..
    } = *write;
    ctx.with_module_state::<SettingsService, _>(|service| {
        if let Some(origin) = origin.filter(|_| written) {
            service.user_file_written(origin);
        }
        if overtaken {
            service.user_file_overtaken(profile, &path.to_text());
        } else {
            service.user_saved(profile, generation, written);
        }
    })
    .map_err(|_| no_service())?;
    Ok(JobStep::Done)
}

/// What `setting.user.remove` carries to its job and to its end applied: the profile and its
/// file.
pub(crate) struct UserRemoval {
    profile: UserProfileId,
    path: StoragePath,
}

/// `setting.user.remove`, prepared at S2: the profile must be alive; nothing changes yet. Its
/// file goes first, in the job; the profile leaves the registry at the end applied, once the
/// file is gone (`001-socle-du-moteur-et-reglages/192-reglages-decision-017-validation.md`, point 7): a profile never leaves its
/// file behind, which would bring it back at the next start. Its file is held meanwhile, so
/// that no write of it starts; a write that runs is waited for. A replayed call removes
/// nothing (`002-boucle-d-image` A7.7).
pub(crate) fn user_remove_prepare(
    args: &UserArgs,
    result: &mut UserSaved,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let profile = UserProfileId(name_key(args.profile.as_deref().unwrap_or_default())?);
    if replayed(ctx.site().invocation()) {
        result.written = false;
        return Ok(Prepared::Answered(Applied::Unchanged));
    }
    let dry_run = ctx.site().dry_run();
    let published = published_place(ctx);
    let removal = ctx
        .with_module_state::<SettingsService, _>(|service| {
            if service
                .registry()
                .context_of(Address::User(profile))
                .is_none()
            {
                return Err(refusal_error(
                    service.registry(),
                    &profile.to_string(),
                    &crate::registry::types::Refusal::UnknownUser,
                ));
            }
            let place = user_place(published, service)?;
            let path = place.profile_file(profile).ok_or_else(internal)?;
            if !dry_run && !service.hold_user_file(Some(profile)) {
                return Ok(None);
            }
            Ok(Some(UserRemoval { profile, path }))
        })
        .map_err(|_| no_service())??;
    Ok(match removal {
        Some(removal) => Prepared::Job(Box::new(removal)),
        None => Prepared::Later,
    })
}

/// The job of `setting.user.remove`: the file of the profile removed, its last version kept in
/// the common store of copies (`JobCtx::remove_files`). Nothing of the file is read: a file
/// that cannot be read goes the same way.
pub(crate) fn user_remove_run(
    result: &mut UserSaved,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let path = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<UserRemoval>())
        .map(|removal| removal.path.clone())
        .ok_or_else(internal)?;
    let removed = ctx.remove_files(&[&path])?;
    result.path = path.to_text();
    result.written = !removed.dry_run && !removed.files.is_empty();
    Ok(JobStep::Done)
}

/// The end applied of `setting.user.remove`, at S2: the profile leaves the registry once its
/// file is gone; a job that failed leaves it alive, its file let go, and the envelope keeps
/// the failure.
pub(crate) fn user_remove_apply(
    _result: &mut UserSaved,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    let Some(Ok(removal)) = ctx
        .take_handed()
        .map(|handed| handed.downcast::<UserRemoval>())
    else {
        return Err(internal());
    };
    if ctx.dry_run() {
        return Ok(JobStep::Done);
    }
    let removed = ctx.job_outcome() == JobState::Finished;
    let commands = ctx.site().registry();
    ctx.with_module_state::<SettingsService, _>(|service| {
        if removed {
            service.remove_user(commands, removal.profile);
        } else {
            service.release_user_file(Some(removal.profile));
        }
    })
    .map_err(|_| no_service())?;
    Ok(JobStep::Done)
}

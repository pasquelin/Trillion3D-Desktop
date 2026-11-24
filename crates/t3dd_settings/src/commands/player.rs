//! The file of the player and of its profiles (`docs/design/reglages.md` §3.11, §9, amendment
//! 16, points 9 and 10): `setting.user.set`, `user.clear`, `user.create` and
//! `save {to: user}` pose their value at once, at S2, in the user source (the person hears the
//! volume change while dragging the slider) and mark the file to write; `setting.user.save`
//! writes it later, `setting.user_save_delay_ms` after the last change, one write per profile
//! at a time; `setting.user.remove` takes its file away in a job, its last version kept, then
//! the profile out at S2 once the file is gone.
//!
//! A replayed call writes no file (`docs/design/frame.md`, amendment 7, point 7): its writes
//! mark nothing, and a `setting.user.save` it makes answers « not written » without a job.

use t3dd_command::{
    Applied, CommandError, ControlCtx, EditCtx, FileWrite, InvocationId, JobCtx, JobState, JobStep,
    Prepared, StoragePath, StorageRoot, published,
};

use crate::address::{Address, UserProfileId};
use crate::codes;
use crate::commands::answer::{
    ValueTexts, catalog, failure, no_service, refusal_error, settings_file_error,
};
use crate::commands::edit::name_key;
use crate::commands::forms::{
    Cleared, NamesArgs, SaveArgs, SetArgs, UserArgs, UserCreateArgs, UserCreated, UserSaved,
    Written,
};
use crate::commands::observe::states_of;
use crate::commands::service::SettingsService;
use crate::commands::session::{
    clear, internal, session_keys, try_write, warnings_of, write, written,
};
use crate::decl::Source;
use crate::file::{
    FileLimits, KeptEntries, UserFilePlace, parse_player_file, read_settings_text,
    write_player_file,
};
use crate::own::RegistrySettings;
use crate::registry::types::{
    ClearRequest, ClearWhat, ReplyOutcome, SettingTarget, SettingsEntry, WriteRequest, WriteStatus,
};
use crate::source::{FileLayer, FileOrigin, SourceEntry, SourceSnapshot};

/// The member of the object `meta` of the player's file that says the version of the game:
/// a name of format, kept from the file read.
const GAME_VERSION: &str = "game_version";

/// Whether `call` is a replay: its source derived for a run of a script.
pub(crate) fn replayed(call: InvocationId) -> bool {
    call.source.run != 0
}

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

/// The place of the files of the player the facade published, copied out of the registry of
/// commands before the service is reached.
fn published_place(ctx: &ControlCtx<'_>) -> Option<UserFilePlace> {
    published::<UserFilePlace>(ctx.registry()).cloned()
}

/// The answer of a write of the user source, prepared at S2: posed in the pass and answered at
/// once (a dry run asks the registry the same question).
pub(crate) fn user_set(
    args: &SetArgs,
    result: &mut Written,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
    let dry_run = ctx.site().dry_run();
    let outcome = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let outcome = if dry_run {
                try_write(service.registry(), args, Source::User)?
            } else {
                write(service, call, args, Source::User)?
            };
            *result = written(service.registry(), &args.name, &outcome);
            Ok::<_, CommandError>(outcome)
        })
        .map_err(|_| no_service())??;
    for code in warnings_of(&outcome) {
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
    let dry_run = ctx.site().dry_run();
    *result = ctx
        .with_module_state::<SettingsService, _>(|service| {
            if dry_run {
                return Ok(Cleared {
                    removed: crate::commands::session::clear_count(
                        service.registry(),
                        args,
                        Source::User,
                    )?,
                    states: Vec::new(),
                });
            }
            clear(service, call, args, Source::User)
        })
        .map_err(|_| no_service())??;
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
                .create_user(call, id)
                .map_err(|error| failure(codes::USER_PROFILE_EXISTS, error.to_string()))?;
            if args.from_platform == Some(false) {
                for (key, _) in &posed {
                    let target = format!("{}@user:{id}", service.registry().name(*key));
                    let request = ClearRequest {
                        what: ClearWhat::One(SettingTarget::Name(target.into_boxed_str())),
                        source: Source::User,
                    };
                    let _ = service.apply_call(call, SettingsEntry::Clear(request));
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
    Ok(Prepared::Answered(Applied::Done))
}

/// `setting.save {to: user}`, prepared at S2: the values of the session written in the user
/// source, and taken out of the session unless they stay.
pub(crate) fn save_to_user(
    args: &SaveArgs,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
    let dry_run = ctx.site().dry_run();
    let saved = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let keys = session_keys(service.registry(), args)?;
            let mut saved = 0_u32;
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
                if dry_run {
                    registry
                        .try_write(&request)
                        .map_err(|refusal| refusal_error(registry, &name, &refusal))?;
                    saved += 1;
                    continue;
                }
                match service.apply_call(call, SettingsEntry::Write(request)) {
                    ReplyOutcome::Written(Ok(_)) => saved += 1,
                    ReplyOutcome::Written(Err(refusal)) => {
                        return Err(refusal_error(service.registry(), &name, &refusal));
                    }
                    _ => return Err(internal()),
                }
                if !args.keep_in_session {
                    let request = ClearRequest {
                        what: ClearWhat::One(SettingTarget::Name(name)),
                        source: Source::Session,
                    };
                    let _ = service.apply_call(call, SettingsEntry::Clear(request));
                }
            }
            Ok(saved)
        })
        .map_err(|_| no_service())??;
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
    own: RegistrySettings,
    limits: FileLimits,
}

/// The copy of the user source of `profile` (`None`: the file of the user), as the registry
/// holds it now.
fn user_source(
    service: &SettingsService,
    profile: Option<UserProfileId>,
) -> Result<SourceSnapshot, CommandError> {
    let registry = service.registry();
    match profile {
        None => Ok(SourceSnapshot {
            values: registry
                .user
                .iter()
                .enumerate()
                .filter_map(|(at, entry)| {
                    Some((crate::registry::key_at(at)?, entry.as_ref()?.clone()))
                })
                .collect::<Vec<(crate::index::SettingKey, SourceEntry)>>(),
            ..SourceSnapshot::default()
        }),
        Some(id) => {
            let ctx = registry.context_of(Address::User(id)).ok_or_else(|| {
                refusal_error(
                    registry,
                    &id.to_string(),
                    &crate::registry::types::Refusal::UnknownUser,
                )
            })?;
            let own = registry
                .context(ctx)
                .map(|context| context.own.clone())
                .unwrap_or_default();
            Ok(SourceSnapshot {
                values: own.values,
                ..SourceSnapshot::default()
            })
        }
    }
}

/// `setting.user.save`, prepared at S2: the copy of the source of the profile, and its count of
/// changes; a replayed call answers « not written » without a job; while another write of the
/// profile runs, the call waits for it.
pub(crate) fn user_save_prepare(
    args: &UserArgs,
    result: &mut UserSaved,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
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
    let prepared = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let own_call = call.source == service.save_source();
            let generation = service.user_generation(profile);
            let made = (|| -> Result<Option<UserWrite>, CommandError> {
                // One write per profile at a time: a write of another caller waits for the one
                // that runs; the service's own call is the one it marked running.
                if !own_call
                    && service
                        .user_saves()
                        .iter()
                        .any(|save| save.profile == profile && save.writing)
                {
                    return Ok(None);
                }
                let place = user_place(published, service)?;
                let path = match profile {
                    None => place.file().clone(),
                    Some(id) => place.profile_file(id).ok_or_else(|| {
                        failure(
                            t3dd_command::codes::INVALID_ARGUMENTS,
                            format!("{id}: no file of a profile of this name"),
                        )
                    })?,
                };
                Ok(Some(UserWrite {
                    profile,
                    generation,
                    path,
                    source: user_source(service, profile)?,
                    own: service.registry().registry_settings().clone(),
                    limits: service.file_settings().file_limits(),
                }))
            })();
            // The service's own call that cannot start: its file is due again later.
            if own_call && !matches!(made, Ok(Some(_))) {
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

/// The job of `setting.user.save`: the file written from the copy, keeping what the file read
/// holds that was not applied (unknown names, absent modules, refused values, the `meta`).
pub(crate) fn user_save_run(
    result: &mut UserSaved,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let index = catalog(ctx.registry())?.index().clone();
    let write = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<UserWrite>())
        .ok_or_else(internal)?;
    let (path, source, own, limits) = (
        write.path.clone(),
        write.source.clone(),
        write.own.clone(),
        write.limits,
    );
    let read = read_settings_text(&mut ctx.files(), &path, &limits)
        .map_err(|error| settings_file_error(&error))?;
    let kept = match &read {
        Some(read) => {
            let origin = FileOrigin {
                layer: FileLayer::User,
                path: path.to_text().into_boxed_str(),
                content: read.content,
            };
            parse_player_file(&read.text, origin, &index, &own, &limits).1
        }
        None => KeptEntries::default(),
    };
    if kept.is_too_new() {
        // A file of a newer engine is never written over: nothing to write, nothing to retry.
        result.path = path.to_text();
        result.written = false;
        return Ok(JobStep::Done);
    }
    let game_version = kept
        .meta()
        .iter()
        .find(|(name, _)| &**name == GAME_VERSION)
        .and_then(|(_, text)| serde_json::from_str::<String>(text).ok())
        .unwrap_or_default();
    let mut text = String::new();
    write_player_file(&index, &source, &kept, &game_version, &mut text)
        .map_err(|error| settings_file_error(&error))?;
    let written = ctx.replace_files(&[FileWrite {
        path: &path,
        bytes: text.as_bytes(),
    }])?;
    result.path = path.to_text();
    result.written = !written.dry_run;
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
    // A job finished has written the file, or found one of a newer engine, which is never
    // written: either way nothing waits; a job that failed is tried again later.
    let written = ctx.job_outcome() == JobState::Finished;
    ctx.with_module_state::<SettingsService, _>(|service| {
        service.user_saved(write.profile, write.generation, written);
    })
    .map_err(|_| no_service())?;
    Ok(JobStep::Done)
}

/// What `setting.user.remove` carries to its job and to its end applied: the profile and its
/// file.
pub(crate) struct UserRemoval {
    profile: UserProfileId,
    path: StoragePath,
    limits: FileLimits,
}

/// `setting.user.remove`, prepared at S2: the profile must be alive; nothing changes yet. Its
/// file goes first, in the job; the profile leaves the registry at the end applied, once the
/// file is gone (`docs/design/reglages.md`, amendment 17, point 7): a profile never leaves its
/// file behind, which would bring it back at the next start. Its file is held meanwhile, so
/// that no write of it starts; a write that runs is waited for.
pub(crate) fn user_remove_prepare(
    args: &UserArgs,
    _result: &mut UserSaved,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let profile = UserProfileId(name_key(args.profile.as_deref().unwrap_or_default())?);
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
            if !dry_run && !service.hold_user_file(profile) {
                return Ok(None);
            }
            Ok(Some(UserRemoval {
                profile,
                path,
                limits: service.file_settings().file_limits(),
            }))
        })
        .map_err(|_| no_service())??;
    Ok(match removal {
        Some(removal) => Prepared::Job(Box::new(removal)),
        None => Prepared::Later,
    })
}

/// The job of `setting.user.remove`: the file of the profile removed, its last version kept in
/// the common store of copies (written again as it is, which keeps the former one, then
/// removed).
pub(crate) fn user_remove_run(
    result: &mut UserSaved,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let (path, limits) = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<UserRemoval>())
        .map(|removal| (removal.path.clone(), removal.limits))
        .ok_or_else(internal)?;
    result.path = path.to_text();
    let read = read_settings_text(&mut ctx.files(), &path, &limits)
        .map_err(|error| settings_file_error(&error))?;
    let Some(read) = read else {
        return Ok(JobStep::Done);
    };
    let written = ctx.replace_files(&[FileWrite {
        path: &path,
        bytes: read.text.as_bytes(),
    }])?;
    if !written.dry_run {
        ctx.files()
            .remove(&path)
            .map_err(crate::commands::answer::storage_error)?;
        result.written = true;
    }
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
    ctx.with_module_state::<SettingsService, _>(|service| {
        if removed {
            service.remove_user(removal.profile);
        } else {
            service.release_user_file(removal.profile);
        }
    })
    .map_err(|_| no_service())?;
    Ok(JobStep::Done)
}

//! The module `link` (docs/design/commandes.md §3.1.1, §3.2, §5): the entry point of a host as
//! a feature a project chooses. It declares its settings and its codes; its preparation, off
//! the frame, opens the endpoint and starts its one thread; a change of its settings gives the
//! loop, through atomic words, the values that take effect without a restart; its stop asks
//! that thread to end.
//!
//! Not chosen, the crate is not in the game. Chosen and switched off before any switch-on, it
//! has made nothing: no thread, no socket, no file, no doorbell. Switched off after a
//! switch-on, the host holds its doorbell — the loop of the system and its waker, a few
//! descriptors —: no thread, no wake, no computing. Running, one thread sleeps in the wait of
//! the system, and nothing of the module is on the path of an image but the ring of the
//! doorbell when envelopes wait.
//!
//! The preparation runs in this order, each step before the next that may fail:
//! 1. the doorbell: made and handed to the host at the first switch-on, before anything that
//!    may fail, so that no failure, no panic and no abandon loses it; read, never taken, by
//!    each preparation after;
//! 2. its waker installed in the registry, once for the life of the host, then the doorbell
//!    marked; a registry that holds another waker refuses the module (`link.waker_taken`);
//! 3. the loop of the doorbell borrowed by the endpoint, which opens, then its thread started.

use std::sync::Arc;

use t3dd_base::{EngineError, HasErrorCode as _};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, RunningModule,
    ServiceContext, StartOutput,
};
use t3dd_reflect::value_as;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_tasks::{DedicatedContext, DedicatedSpec, TaskError, TaskSettings};

use crate::doorbell::LinkDoorbell;
use crate::endpoint::{Endpoint, EndpointHandle, HostDescription};
use crate::error::{LinkError, OWN_DIR_HINT, SHORTER_DIR_HINT, codes};
use crate::settings::LinkSettings;

/// Fixed (format): the name of the thread of the entry point, as the list of the threads
/// shows it.
pub const THREAD_NAME: &str = "t3dd-link";

/// The module `link`.
#[derive(Debug)]
pub struct LinkModule;

/// The module `link`, which the generated list of a game names.
pub static MODULE: LinkModule = LinkModule;

impl ModuleDefinition for LinkModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(LinkSettings::DECL);
        // `link.interrupted` is not among them: written by the commands with the envelope that
        // carries it, it is in the table of every host, the module present or not.
        declared.error_codes(&codes::LIST);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let doorbell = doorbell_of(context)?;
        doorbell
            .install_in(context.commands())
            .map_err(|error| refused(&error))?;
        let settings = settings_of(context.settings(LinkSettings::DECL));
        let registry = context.shared_commands();
        // The name of the project as the facade gave it to the registry: empty when it gave
        // none, written as it is.
        let host = HostDescription {
            kind: registry.host().kind.as_str().to_owned(),
            project: registry.project().to_owned(),
        };
        let endpoint = Endpoint::open(registry, &settings, &host, &doorbell)
            .map_err(|error| refused(&error))?;
        // Held before the thread starts: a thread started for a life that ended meanwhile is
        // stopped as it drops; one that never started dropped its endpoint, which gave the loop
        // back.
        let serving = Serving(endpoint.handle());
        #[cfg(all(test, unix))]
        lives::record(&context.shared_commands(), endpoint.handle());
        let spec = DedicatedSpec::sleeping_service(THREAD_NAME);
        let body = Box::new(move |_: &DedicatedContext| serve(endpoint));
        context
            .opener()
            .spawn_dedicated(spec, body)
            .map_err(|error| thread_refused(&error))?;
        Ok(Box::new(Prepared { serving }))
    }
}

/// The doorbell the host holds for the module: the one a preparation before handed it, or one
/// made now and handed at once, before any other step that may fail.
fn doorbell_of(context: &mut PrepareContext<'_>) -> Result<Arc<LinkDoorbell>, EngineError> {
    if let Some(kept) = context
        .kept_for_host()
        .and_then(|kept| kept.downcast::<LinkDoorbell>().ok())
    {
        return Ok(kept);
    }
    let made = Arc::new(LinkDoorbell::new().map_err(|error| refused(&error))?);
    context.keep_for_host(made.clone());
    Ok(made)
}

/// The settings a preparation opens the endpoint with: the copy of `link.*` it was given; the
/// defaults when it was given none, said in the journal once — the values that take effect
/// without a restart follow when the module is told of its settings, those of the restart stay
/// at their defaults for this life.
pub(crate) fn settings_of(copy: Option<&dyn SettingSetValue>) -> LinkSettings {
    if let Some(settings) = copy.and_then(|copy| value_as::<LinkSettings>(copy)) {
        return settings.clone();
    }
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        t3dd_base::joined_text!(
            "the module ",
            crate::MODULE_NAME.0,
            " opens without the copy of its settings: ",
            LinkSettings::SOCKET_DIR_NAME,
            ", ",
            LinkSettings::LOCAL_TRANSPORT_NAME,
            " and ",
            LinkSettings::MAX_MESSAGE_BYTES_NAME,
            " take their defaults until it starts again"
        )
    );
    LinkSettings::default()
}

/// Serves on the thread of the module until the module stops; an error of the wait of the
/// system ends the life early, said in the journal.
fn serve(endpoint: Endpoint) {
    if let Err(error) = endpoint.serve() {
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            "the entry point stopped serving: {}",
            error.to_string().as_str()
        );
    }
}

/// What every refusal of a start of the module begins with, its name the declaration's.
const NOT_STARTING: &str =
    t3dd_base::joined_text!("the module ", crate::MODULE_NAME.0, " does not start: ");

/// The refusal of a preparation of the module by `error`: its code kept, its cause in the fixed
/// text of each case, never in an argument, which a message cuts; the whole of it, the path of
/// a folder included, in the journal.
fn refused(error: &LinkError) -> EngineError {
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        t3dd_base::joined_text!(NOT_STARTING, "{}"),
        error.to_string().as_str()
    );
    let message = match error {
        LinkError::UnsafeDir { .. } => t3dd_base::message!(
            t3dd_base::joined_text!(NOT_STARTING, "its private folder is not the user's alone; the journal names it");
            hint = t3dd_base::joined_text!(OWN_DIR_HINT, ", in 0700")
        ),
        LinkError::NoPrivateDir => t3dd_base::message!(
            t3dd_base::joined_text!(NOT_STARTING, "the system gives no private folder of the user");
            hint = OWN_DIR_HINT
        ),
        LinkError::SocketPathTooLong { .. } => t3dd_base::message!(
            t3dd_base::joined_text!(NOT_STARTING, "the path of its socket is too long for the system, and so is its fallback");
            hint = SHORTER_DIR_HINT
        ),
        LinkError::LocalTransportUnavailable { .. } => t3dd_base::message!(
            t3dd_base::joined_text!(
                NOT_STARTING, "the socket of the Unix domain asked by ",
                LinkSettings::LOCAL_TRANSPORT_NAME,
                " is not available"
            );
            hint = t3dd_base::joined_text!(
                "set ",
                LinkSettings::LOCAL_TRANSPORT_NAME,
                " to unix_then_tcp or tcp"
            )
        ),
        LinkError::WakerTaken => t3dd_base::message!(
            t3dd_base::joined_text!(NOT_STARTING, "the registry of the commands holds the waker of another entry point");
            hint = "one host serves its answers through one entry point"
        ),
        LinkError::LoopLent => t3dd_base::message!(t3dd_base::joined_text!(
            NOT_STARTING,
            "the thread of its life before still holds its loop"
        )),
        _ => t3dd_base::message!(t3dd_base::joined_text!(
            NOT_STARTING,
            "the system refused its loop, its token, its socket or its files; the journal says why"
        )),
    };
    EngineError::new(error.code(), message)
}

/// The refusal of the thread of the entry point: the code of `error` kept, its cause in the
/// fixed text of each case.
fn thread_refused(error: &TaskError) -> EngineError {
    let message = match *error {
        TaskError::TooManyThreads { .. } => t3dd_base::message!(
            t3dd_base::joined_text!(
                NOT_STARTING, "every place for the dedicated threads is taken (",
                TaskSettings::MAX_DEDICATED_THREADS_NAME,
                ")"
            );
            hint = t3dd_base::joined_text!("raise ", TaskSettings::MAX_DEDICATED_THREADS_NAME)
        ),
        TaskError::ThreadSpawnFailed { reason } => t3dd_base::message!(
            t3dd_base::joined_text!(
                NOT_STARTING,
                "the system refused the thread of its entry point: {reason}"
            ),
            reason = reason
        ),
        _ => t3dd_base::message!(t3dd_base::joined_text!(
            NOT_STARTING,
            "the scheduler refused the thread of its entry point; its code says why"
        )),
    };
    EngineError::new(error.code(), message)
}

/// The endpoint of one life of the module, stopped when its holder drops — the module stopped,
/// or prepared and dropped without being installed: an atomic store and a ring of the doorbell.
/// Its thread then closes every connection, removes the files of the host, gives the loop back
/// and ends; the host never waits for it.
struct Serving(EndpointHandle);

impl Drop for Serving {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// The module prepared: its endpoint, whose thread already serves.
struct Prepared {
    serving: Serving,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(Box::new(Running {
            serving: self.serving,
        }))
    }
}

/// The module running: its endpoint, stopped with it.
struct Running {
    serving: Serving,
}

/// The endpoint of the newest life of the module on each registry of the tests, for those that
/// read its counters without passing through the gate.
#[cfg(all(test, unix))]
pub(crate) mod lives {
    use std::sync::{Arc, Mutex, PoisonError, Weak};

    use t3dd_command::Registry;

    use crate::endpoint::EndpointHandle;

    /// The newest life on each registry still alive. A registry is known by its allocation,
    /// which its weak pointer keeps from being given to another while it is listed.
    static NEWEST: Mutex<Vec<(Weak<Registry>, EndpointHandle)>> = Mutex::new(Vec::new());

    /// Records `handle` as the newest life of the module on `registry`, the lives of the
    /// registries gone let go.
    pub(crate) fn record(registry: &Arc<Registry>, handle: EndpointHandle) {
        let mine = Arc::downgrade(registry);
        let mut newest = NEWEST.lock().unwrap_or_else(PoisonError::into_inner);
        newest.retain(|(kept, _)| kept.strong_count() > 0 && !kept.ptr_eq(&mine));
        newest.push((mine, handle));
    }

    /// The endpoint of the newest life of the module on `registry`, when one was prepared.
    pub(crate) fn newest(registry: &Arc<Registry>) -> Option<EndpointHandle> {
        let mine = Arc::downgrade(registry);
        NEWEST
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(kept, _)| kept.ptr_eq(&mine))
            .map(|(_, handle)| handle.clone())
    }
}

/// The module running over the endpoint of `handle`, for the tests that tell it of its
/// settings as node S3 does.
#[cfg(all(test, unix))]
pub(crate) fn running_over(handle: EndpointHandle) -> Box<dyn RunningModule> {
    Box::new(Running {
        serving: Serving(handle),
    })
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    /// The set `link.*` changed, or the module was installed (every field marked): the values
    /// that take effect without a restart go to the words the loop reads, those that differ
    /// alone, and the loop is rung only when one did; the others wait for the module to start
    /// again. No lock, no allocation.
    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        if let Some(settings) = value_as::<LinkSettings>(values) {
            self.serving.0.set_live(settings);
        }
    }

    // The endpoint stops as the module drops.
    t3dd_module::stops_nothing!();
}

//! The contract a module implements (`docs/design/core.md` §3.7, §4): eight steps, the same in
//! every scenario — `declare`, `prepare`, `install`, `trim`, `settings_changed`,
//! `facts_changed`, `serve`, `stop`.
//!
//! - `declare` is pure: it gives back a private value, merged by the host in the order of the
//!   sort; two calls give the same value. It declares everything the module may ever bring,
//!   its systems included, so that the graphs of a set of modules are compiled before any of
//!   them is installed.
//! - `prepare` runs as a task of the background, never with the world: it reads its files,
//!   builds its tables, and gives back its own prepared value; the modules of one rank prepare
//!   at once, none sees another's.
//! - `install` runs at node S3 of the service lot, in the order of the sort: it places in the
//!   world what `prepare` built, and writes its own `StartOutput`.
//! - `trim`, `settings_changed`, `facts_changed`, `serve` and `stop` run in the service lot
//!   too, on what the module owns; so does `settings_waiting`, which a module whose settings
//!   take effect at the reload of one of its resources implements (`docs/design/core.md`
//!   amendment 52).
//!
//! What a module opens of the scheduler goes through its `ModuleOpener`, and the facts it
//! gives through its `FactOutbox`: both given at its preparation, kept by the module, used
//! anywhere out of a step. The opener also says a resource of the module reloaded
//! (`ModuleOpener::say_reloaded`).
//!
//! Each crate of a module exposes `pub static MODULE`, whose type implements
//! `ModuleDefinition`; the generated list of the game names it `&<crate>::MODULE`.

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostProfile, HostSet, ModuleName, Nanos};
use t3dd_settings::{
    FactSet, FieldBits, FieldIndex, SettingSetDecl, SettingSetValue, SettingValue,
};

use crate::declarations::ModuleDeclarations;
use crate::fingerprint::LoadFingerprint;
use crate::output::{StartOutput, StopContext};
use crate::prepare::PrepareContext;

pub use t3dd_frame::service::ServiceContext;

/// A module linked into this game: one entry of the list the game generates
/// (`project.module.generate`), in the order of the sort.
pub struct PresentModule {
    /// Its name, which is also its domain of commands.
    pub name: ModuleName,
    /// The other domains of commands it owns.
    pub extra_domains: &'static [&'static str],
    /// The modules it requires, by name.
    pub requires: &'static [&'static str],
    /// The hosts it lives on.
    pub hosts: HostSet,
    /// Whether switching it on or off needs the scope `admin`.
    pub switch_needs_admin: bool,
    /// The facts without which it cannot run, by name (`domain.name`).
    pub needs: &'static [&'static str],
    /// Whether it is on at launch, by profile: the key `initial-state` of its manifest.
    pub initial_state: InitialState,
    /// Its definition: the static `MODULE` of its crate.
    pub module: &'static dyn ModuleDefinition,
    /// Whether its code may be reloaded on the workstation; ignored by a shipped game.
    pub reloadable: bool,
    /// Its load fingerprint.
    pub fingerprint: LoadFingerprint,
}

impl core::fmt::Debug for PresentModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PresentModule")
            .field("name", &self.name)
            .field("extra_domains", &self.extra_domains)
            .field("requires", &self.requires)
            .field("hosts", &self.hosts)
            .field("switch_needs_admin", &self.switch_needs_admin)
            .field("needs", &self.needs)
            .field("initial_state", &self.initial_state)
            .field("reloadable", &self.reloadable)
            .field("fingerprint", &self.fingerprint)
            .finish_non_exhaustive()
    }
}

/// Whether a module is on at launch, by profile, as its manifest says (`initial-state`): what
/// gives each key of `module.*.initial_state` its default. True: on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct InitialState {
    /// In a host of development, and in a host without window.
    pub development: bool,
    /// In a game built for players.
    pub shipped: bool,
}

impl InitialState {
    /// Whether the module is on at the launch of a host of `profile`: a host without window
    /// takes the state of development.
    pub const fn for_profile(self, profile: HostProfile) -> bool {
        match profile {
            HostProfile::Development | HostProfile::Headless => self.development,
            HostProfile::ShippedGame => self.shipped,
        }
    }
}

/// The build mark of the program (`t3dd.build_mark.v1`): the modules present, the options it
/// was built with, its target and the hash of its graph, as one constant text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BuildMark(pub &'static str);

/// What a module is, to the host: its declarations, then its preparation.
pub trait ModuleDefinition: Send + Sync {
    /// Says, by data, what the module declares: its commands, its settings, its components,
    /// its memory accounts, its journal channels, its systems and their families. Pure: it
    /// touches neither the world, nor the scheduler, nor a file, and two calls give the same
    /// value. One table of the process only is written: the tags of the allocator, where
    /// `ModuleDeclarations::memory_account` declares its account — by name, so a second call
    /// finds the tag the first declared.
    ///
    /// # Errors
    ///
    /// The module cannot declare itself: the start of the program fails, naming it.
    fn declare(&self) -> Result<ModuleDeclarations, EngineError>;

    /// Prepares what is long and needs no world: reads its files, decodes, reserves, builds
    /// its tables, opens its threads and timers (`PrepareContext::opener`), publishes the facts
    /// it found (`PrepareContext::facts_out`). Runs as a work of the background, on what was
    /// moved into it; never sees the world, never writes a registry.
    ///
    /// # Errors
    ///
    /// The preparation failed: what it built is dropped, what it opened is closed and the
    /// facts it gives go absent; the module stays off.
    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError>;
}

/// A module prepared, waiting for its installation.
pub trait PreparedModule: Send {
    /// Places in the world what the preparation built, and writes in `output` what it
    /// registers (the resources it placed): at node S3 of the service lot, within its share of
    /// the lot. Its systems are those it declared; they enter the graphs of the steps while it
    /// is asked on, and run once it is installed.
    ///
    /// # Errors
    ///
    /// The installation failed: `output` is undone by the host, the module stays off.
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError>;
}

/// A module installed and running.
pub trait RunningModule: Send {
    /// Gives back what it keeps in reserve, within `scope`: only what it owns, never the
    /// world.
    fn trim(&mut self, scope: TrimScope, report: &mut TrimReport);

    /// A set of its settings changed (`changed` marks the fields): called at node S3 only
    /// for the sets that changed, and once at its installation with every field marked.
    fn settings_changed(
        &mut self,
        set: &'static SettingSetDecl,
        changed: &FieldBits,
        values: &dyn SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        let _ = (set, changed, values, ctx);
    }

    /// A value of one of its settings waits for the reload of its target — a resource of the
    /// module (`reload(resource("…"))`) or the module itself (`reload(module)`) —, or waits no
    /// more. `waiting` is the value the setting at `field` of `set` will run with once the target
    /// is said reloaded; `None`: nothing waits any more (the value written back to the one that
    /// runs, or the reload done). Called at node S3, after `settings_changed`: for a wait that
    /// began, changed or ended in the lot; at its installation, for each value that waits; after
    /// a lot that came without the host, for each setting of a target, waiting or not. The
    /// module remakes its resource with the value (`SettingSetValue::write` on a copy of its
    /// set), then says it reloaded (`ModuleOpener::say_reloaded`): the value runs from the next
    /// lot of service. A module that says nothing leaves the value waiting, as
    /// `setting.pending.list` shows it.
    fn settings_waiting(
        &mut self,
        set: &'static SettingSetDecl,
        field: FieldIndex,
        waiting: Option<&SettingValue>,
        ctx: &mut ServiceContext<'_>,
    ) {
        let _ = (set, field, waiting, ctx);
    }

    /// Facts it reads (`ModuleDeclarations::reads_fact`) changed: `changed` names them as the
    /// module declared them — for a family, the pattern declared (`platform.a11y.*`), never the
    /// name of a member; `facts` holds every fact as the registry has it now, where the members
    /// of a family are read (`FactSet::members`). Called at node S3 of the main track, after
    /// `settings_changed`, only when one of the facts it reads changed.
    fn facts_changed(
        &mut self,
        changed: &[&'static str],
        facts: &FactSet,
        ctx: &mut ServiceContext<'_>,
    ) {
        let _ = (changed, facts, ctx);
    }

    /// Its service was asked (`ModuleOpener::request_service`, `ServiceRequester::request`):
    /// called at node S3 of the main track, after `facts_changed`, once per request gathered
    /// since the last call. What a command asked it reads in its state in the world.
    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let _ = ctx;
    }

    /// The instant, on the clock of the engine (`PrepareContext::clock`), at which it wants to
    /// be served again without a request: its due of service; `None` for none. The host reads
    /// it after each `serve` of this module, in the same guard against a panic — a panic here
    /// is a panic of `serve` —, and nowhere else. Once that instant has passed, node S3 of the
    /// next lot of the main track serves it, once: the due is cleared before the `serve` it
    /// causes, and this call, at the end of that `serve`, gives the next one or none. To disarm
    /// it, give `None`, or a due further away. A due never outlives the life of the module.
    /// A due given at the end of the service or before it is kept `module.service_min_gap_us`
    /// after that end (one nominal step of the main track by default): such a module is served
    /// once per gap, never at each cycle of the conductor, and `module.status` counts it in
    /// `dues_in_past`; to be served at once, ask for it (`ServiceRequester::request`).
    fn service_due(&self) -> Option<Nanos> {
        None
    }

    /// Gives back everything `prepare` and `install` took: its resources, and it asks its own
    /// threads to stop and disarms its timers. It never waits: what must wait — closing a
    /// device, emptying a queue of the system — is done on a thread of the module, which `stop`
    /// asks, then returns. What it leaves, the host closes itself and says
    /// (`module.stop_left_over`): a resource still in the world, a timer still armed; a thread
    /// still running past the time the module gives its threads (`stop_wait`) plus
    /// `module.thread_stop_grace_ms` is said once. The host never waits for a thread.
    fn stop(self: Box<Self>, context: &mut StopContext<'_>);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host of development and a host without window read the state of development; a game
    /// built for players reads the shipped one.
    #[test]
    fn initial_state_reads_by_profile() {
        let link = InitialState {
            development: true,
            shipped: false,
        };
        assert!(link.for_profile(HostProfile::Development));
        assert!(link.for_profile(HostProfile::Headless));
        assert!(!link.for_profile(HostProfile::ShippedGame));
        let shipped_only = InitialState {
            development: false,
            shipped: true,
        };
        assert!(!shipped_only.for_profile(HostProfile::Development));
        assert!(!shipped_only.for_profile(HostProfile::Headless));
        assert!(shipped_only.for_profile(HostProfile::ShippedGame));
    }
}

//! The contract a module implements (`docs/design/core.md` §3.7, §4): six steps, the same in
//! every scenario — `declare`, `prepare`, `install`, `trim`, `settings_changed`, `stop`.
//!
//! - `declare` is pure: it gives back a private value, merged by the host in the order of the
//!   sort; two calls give the same value.
//! - `prepare` runs as a task of the background, never with the world: it reads its files,
//!   builds its tables, and gives back its own prepared value; the modules of one rank prepare
//!   at once, none sees another's.
//! - `install` runs at node S3 of the service lot, in the order of the sort: it places in the
//!   world what `prepare` built, and writes its own `StartOutput`.
//! - `trim`, `settings_changed` and `stop` run in the service lot too, on what the module owns.
//!
//! Each crate of a module exposes `pub static MODULE`, whose type implements
//! `ModuleDefinition`; the generated list of the game names it `&<crate>::MODULE`.

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostSet, ModuleName};
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};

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
            .field("reloadable", &self.reloadable)
            .field("fingerprint", &self.fingerprint)
            .finish_non_exhaustive()
    }
}

/// The build mark of the program (`t3dd.build_mark.v1`): the modules present, the options it
/// was built with, its target and the hash of its graph, as one constant text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BuildMark(pub &'static str);

/// What a module is, to the host: its declarations, then its preparation.
pub trait ModuleDefinition: Send + Sync {
    /// Says, by data, what the module declares: its commands, its settings, its components,
    /// its memory accounts, its journal channels and the families of its systems. Pure: it
    /// touches neither the world, nor the scheduler, nor a file, nor any global state, and
    /// two calls give the same value.
    ///
    /// # Errors
    ///
    /// The module cannot declare itself: the start of the program fails, naming it.
    fn declare(&self) -> Result<ModuleDeclarations, EngineError>;

    /// Prepares what is long and needs no world: reads its files, decodes, reserves, builds
    /// its tables, starts its own tasks. Runs as a task of the background; never sees the
    /// world, never writes a registry.
    ///
    /// # Errors
    ///
    /// The preparation failed: what it built is dropped, the module stays off.
    fn prepare(&self, context: &PrepareContext<'_>)
    -> Result<Box<dyn PreparedModule>, EngineError>;
}

/// A module prepared, waiting for its installation.
pub trait PreparedModule: Send {
    /// Places in the world what the preparation built, and writes in `output` what it
    /// registers (systems, resources, timers): at node S3 of the service lot, within its share
    /// of the lot.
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
    /// world. A trim left unfinished says so in `report` and goes on at the next service.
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

    /// Gives back everything `prepare` and `install` took. What it leaves, the host removes
    /// itself and says (`module.stop_left_over`).
    fn stop(self: Box<Self>, context: &mut StopContext<'_>);
}

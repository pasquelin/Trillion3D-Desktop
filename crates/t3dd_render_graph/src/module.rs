//! The module `render_graph` (§3.2): a module a project chooses, which requires `gpu`. Taken
//! without an output, it costs a word read at its point of service; switched off, its outputs give
//! their forms back.
//!
//! **Its state** lives in the world (`RenderGraphState`): the outputs, which the owners of the
//! outputs (`present`) open and serve at their own point of service, and which the commands read.
//! **Its point of service**, asked by each contribution deposited, applies the contributions and
//! makes the forms whose shape changed, by the compiler the board of the outputs lends.

use core::num::NonZeroUsize;

use t3dd_base::{EngineError, HasErrorCode as _, ModuleName, MonotonicClock, Nanos};
use t3dd_ecs::{Resource, ResourceSet, World};
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext,
    PreparedModule, RunningModule, ServiceContext, StartOutput, StopContext, TopicEmitter,
};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};

use crate::compile::FootprintSource;
use crate::graphs::{RenderGraphs, Said};
use crate::settings::{
    RenderGraphAliasSettings, RenderGraphArenaSettings, RenderGraphBaseSettings,
    RenderGraphCutsSettings, RenderGraphExtentSettings, RenderGraphKeptSettings,
    RenderGraphLimitsSettings, RenderGraphMemorySettings, RenderGraphPolicySettings,
    RenderGraphRecordSettings, RenderGraphSettings, RenderGraphStatsSettings,
    RenderGraphTimingSettings, RenderGraphUnusedSettings, SETTING_SETS,
};

/// Fixed (format): the name a project takes the module under, its domain of commands.
pub const MODULE_NAME: ModuleName = ModuleName("render_graph");

/// Fixed (format): the account of the memory of the objects the graph makes.
const ACCOUNT: &str = "render_graph.objects";

/// The state of the module in the world: its outputs, and its settings as last applied.
#[derive(Reflect, Resource)]
#[reflect(name = "render_graph.state")]
pub struct RenderGraphState {
    /// The outputs.
    #[reflect(skip)]
    pub graphs: RenderGraphs,
    /// The settings, as last applied.
    #[reflect(skip)]
    pub settings: RenderGraphSettings,
}

impl core::fmt::Debug for RenderGraphState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RenderGraphState")
            .field("graphs", &self.graphs)
            .finish_non_exhaustive()
    }
}

/// The name of the state, as the installation registers it.
const STATE_RESOURCE: &str = <RenderGraphState as Resource>::DECL.desc.stable_name;

/// The resources of the module, for the registry of the types of its world.
pub(crate) static RENDER_GRAPH_RESOURCES: ResourceSet = ResourceSet {
    module: "render_graph",
    resources: &[RenderGraphState::DECL],
    events: &[],
};

/// The module `render_graph`, which the generated list of a game names.
pub static MODULE: RenderGraphModule = RenderGraphModule;

/// The module `render_graph`.
#[derive(Debug)]
pub struct RenderGraphModule;

/// What reads the footprints of a device for the module: none yet (`gpu.md` demand G6, in
/// amendment 1 of `render-graph.md`); a form that holds a resource of its own is refused by its
/// budget, and said, until the device gives them.
fn device_footprints() -> Option<Box<dyn FootprintSource + Send + Sync>> {
    None
}

impl ModuleDefinition for RenderGraphModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        declared.error_codes(&crate::codes::LIST);
        declared.resources(&RENDER_GRAPH_RESOURCES);
        declared.commands(&crate::commands::SET);
        let _ = declared.memory_account(ACCOUNT)?;
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let settings = RenderGraphSettings {
            base: context.settings_or_default(RenderGraphBaseSettings::DECL),
            alias: context.settings_or_default(RenderGraphAliasSettings::DECL),
            cuts: context.settings_or_default(RenderGraphCutsSettings::DECL),
            arena: context.settings_or_default(RenderGraphArenaSettings::DECL),
            policy: context.settings_or_default(RenderGraphPolicySettings::DECL),
            extent: context.settings_or_default(RenderGraphExtentSettings::DECL),
            memory: context.settings_or_default(RenderGraphMemorySettings::DECL),
            kept: context.settings_or_default(RenderGraphKeptSettings::DECL),
            record: context.settings_or_default(RenderGraphRecordSettings::DECL),
            unused: context.settings_or_default(RenderGraphUnusedSettings::DECL),
            stats: context.settings_or_default(RenderGraphStatsSettings::DECL),
            timing: context.settings_or_default(RenderGraphTimingSettings::DECL),
            limits: context.settings_or_default(RenderGraphLimitsSettings::DECL),
        };
        let account = t3dd_alloc::declare_account(ACCOUNT).map_err(|error| {
            EngineError::new(
                error.code(),
                t3dd_base::message!("the module render_graph has no account of memory left"),
            )
        })?;
        let queue = NonZeroUsize::new(
            usize::try_from(settings.base.contribution_queue).unwrap_or(usize::MAX),
        )
        .unwrap_or(NonZeroUsize::MIN);
        let mut graphs = RenderGraphs::new(
            MODULE_NAME,
            settings.graph_settings(),
            queue,
            account,
            device_footprints(),
        );
        graphs.set_service(context.opener().service_requester());
        Ok(Box::new(Prepared {
            state: RenderGraphState { graphs, settings },
            opener: context.opener().clone(),
            clock: context.clock(),
            emitters: Emitters {
                compiled: context.emitter(crate::commands::COMPILED.name)?,
                failed: context.emitter(crate::commands::COMPILE_FAILED.name)?,
                skipped: context.emitter(crate::commands::PASS_SKIPPED.name)?,
                import_lost: context.emitter(crate::commands::IMPORT_LOST.name)?,
                switched: context.emitter(crate::commands::PASS_STATE_CHANGED.name)?,
            },
        }))
    }
}

/// The module prepared: its state, placed in the world at its installation.
struct Prepared {
    state: RenderGraphState,
    opener: ModuleOpener,
    clock: MonotonicClock,
    emitters: Emitters,
}

/// Takes the state out of `world`.
fn remove_state(world: &mut World) -> bool {
    matches!(world.remove_resource::<RenderGraphState>(), Ok(Some(_)))
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        ctx.world.insert_resource(self.state).map_err(|error| {
            EngineError::new(
                error.code(),
                t3dd_base::message!("the module render_graph could not place its state"),
            )
        })?;
        output.resource(HeldResource {
            name: STATE_RESOURCE,
            remove: remove_state,
        });
        Ok(Box::new(Running {
            _opener: self.opener,
            clock: self.clock,
            due: None,
            emitters: self.emitters,
        }))
    }
}

/// The module running.
struct Running {
    /// Held for the life of the module: its service is asked through it.
    _opener: ModuleOpener,
    clock: MonotonicClock,
    /// When the module wants to be served again without a request.
    due: Option<u64>,
    emitters: Emitters,
}

/// The emitters of the events of the module.
struct Emitters {
    compiled: TopicEmitter,
    failed: TopicEmitter,
    skipped: TopicEmitter,
    import_lost: TopicEmitter,
    switched: TopicEmitter,
}

impl Running {
    /// Says `said` by its event: one compare and a store into the ring of the event, nothing
    /// when no one listens.
    fn say(&self, said: Said) {
        let emitters = &self.emitters;
        let (emitter, output, first, second) = match said {
            Said::Compiled { output, passes } => (&emitters.compiled, output, u64::from(passes), 0),
            Said::Refused { output, error } => {
                let code = error.code();
                let rank = crate::codes::LIST
                    .codes
                    .iter()
                    .position(|known| **known == code)
                    .map_or(0, |rank| {
                        u64::try_from(rank).map_or(u64::MAX, |rank| rank + 1)
                    });
                (&emitters.failed, output, rank, 0)
            }
            Said::Skipped { output, passes } => (&emitters.skipped, output, passes, 0),
            Said::ImportLost { output, imports } => (&emitters.import_lost, output, imports, 0),
            Said::Switched {
                output,
                position,
                off,
            } => (
                &emitters.switched,
                output,
                u64::from(position),
                u64::from(off),
            ),
        };
        let (slot, generation) = RenderGraphs::words(output);
        let _ = emitter.emit([slot, generation, first, second, 0, 0]);
    }
}

/// Writes the set `values` into `settings`: whether it was one of the module's.
fn write_set(settings: &mut RenderGraphSettings, values: &dyn SettingSetValue) -> bool {
    macro_rules! take {
        ($($field:ident: $ty:ty),+) => {
            $(if let Some(value) = value_as::<$ty>(values) {
                settings.$field = value.clone();
                return true;
            })+
        };
    }
    take!(
        base: RenderGraphBaseSettings,
        alias: RenderGraphAliasSettings,
        cuts: RenderGraphCutsSettings,
        arena: RenderGraphArenaSettings,
        policy: RenderGraphPolicySettings,
        extent: RenderGraphExtentSettings,
        memory: RenderGraphMemorySettings,
        kept: RenderGraphKeptSettings,
        record: RenderGraphRecordSettings,
        unused: RenderGraphUnusedSettings,
        stats: RenderGraphStatsSettings,
        timing: RenderGraphTimingSettings,
        limits: RenderGraphLimitsSettings
    );
    false
}

impl RunningModule for Running {
    // The arenas are given back by `render_graph.memory.trim` and by their release after
    // `render_graph.memory.release_after_ms`, both with the world in hand.
    t3dd_module::trims_nothing!();

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        if let Ok(mut state) = ctx.world.resource_mut::<RenderGraphState>()
            && write_set(&mut state.settings, values)
        {
            let applied = state.settings.graph_settings();
            state.graphs.apply_settings(applied);
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("render_graph.serve");
        let Some(compiler) = ctx.output.and_then(|board| board.graph_compiler()) else {
            return;
        };
        let now = self.clock.now().0;
        if let Ok(mut state) = ctx.world.resource_mut::<RenderGraphState>() {
            let _ = state.graphs.serve(&compiler, now);
            for said in state.graphs.take_said() {
                self.say(said);
            }
            self.due = state.graphs.next_due();
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        self.due.map(Nanos)
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        context.remove_resource(STATE_RESOURCE);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_module::ModuleDefinition;

    use super::MODULE;

    /// The module declares its settings, its codes, its state and its commands, twice the same.
    /// Fault seen failing: a declaration that refuses a set of settings of the module.
    #[test]
    fn the_module_declares_itself() {
        assert!(MODULE.declare().is_ok());
        assert!(MODULE.declare().is_ok());
    }
}

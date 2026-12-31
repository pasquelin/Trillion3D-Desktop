//! The module `screen_pass`: a module a project chooses, which requires `present`, `render_graph` and
//! `shader` (PF.3). At rest it costs nothing: its point of service runs when a creation of a pipeline
//! ends, when a package is loaded, or when the window of loading opens or closes, never by a period.
//! It asks its pipelines while the game loads, says once those that will not draw, and tells its
//! followers when a plan may give something else.

use std::sync::{Arc, Weak};

use t3dd_base::{EngineError, HasErrorCode as _, ModuleName};
use t3dd_command::EVENT_PAYLOAD_WORDS;
use t3dd_ecs::{Resource, ResourceSet, World};
use t3dd_gpu::{GpuDevice, PipelineEnds, PipelineId};
use t3dd_module::{
    HeldResource, LoadingWatch, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext,
    PreparedModule, RunningModule, ServiceContext, StartOutput, StopContext, TopicEmitter,
};
use t3dd_reflect::Reflect;
use t3dd_shader::ShaderState;

use crate::pipelines::{OWNER, Shaders, Unavailable};
use crate::state::{ScreenPass, stretched_samplers};

/// Fixed (format): the name a project takes the module under, its domain of commands.
pub const MODULE_NAME: ModuleName = ModuleName("screen_pass");

/// The state of the module in the world: what its commands and the producers of images reach.
#[derive(Reflect, Resource)]
#[reflect(name = "screen_pass.state")]
pub(crate) struct ScreenPassState {
    #[reflect(skip)]
    pub(crate) pass: Arc<ScreenPass>,
}

impl core::fmt::Debug for ScreenPassState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ScreenPassState").finish_non_exhaustive()
    }
}

/// The name of the state, as the installation registers it.
const STATE_RESOURCE: &str = <ScreenPassState as Resource>::DECL.desc.stable_name;

/// The resources of the module, for the registry of the types of its world.
pub(crate) static SCREEN_PASS_RESOURCES: ResourceSet = ResourceSet {
    module: MODULE_NAME.0,
    resources: &[ScreenPassState::DECL],
    events: &[],
};

/// The final pass, as a producer of images reaches it at its point of service; `None` when the
/// module `screen_pass` is absent, off, or not installed in `world`.
pub fn screen_pass(world: &World) -> Option<Arc<ScreenPass>> {
    world
        .resource::<ScreenPassState>()
        .ok()
        .map(|state| Arc::clone(&state.pass))
}

/// The module `screen_pass`, which the generated list of a game names.
pub static MODULE: ScreenPassModule = ScreenPassModule;

/// The module `screen_pass`.
#[derive(Debug)]
pub struct ScreenPassModule;

impl ModuleDefinition for ScreenPassModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.error_codes(&crate::codes::LIST);
        declared.resources(&SCREEN_PASS_RESOURCES);
        declared.commands(&crate::commands::SET);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Prepared {
            pass: Arc::new(ScreenPass::new()),
            opener: context.opener().clone(),
            loading: context.opener().loading_watch(),
            unavailable: context.emitter(crate::commands::UNAVAILABLE.name)?,
        }))
    }
}

/// The module prepared: its state, placed in the world at its installation.
struct Prepared {
    pass: Arc<ScreenPass>,
    opener: ModuleOpener,
    loading: LoadingWatch,
    unavailable: TopicEmitter,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        ctx.world
            .insert_resource(ScreenPassState {
                pass: Arc::clone(&self.pass),
            })
            .map_err(|error| {
                EngineError::new(
                    error.code(),
                    t3dd_base::message!("the module screen_pass could not place its state"),
                )
            })?;
        output.resource(HeldResource::of::<ScreenPassState>(STATE_RESOURCE));
        // `shader`, which this module requires, is installed: a package it loads later, by a command
        // or as it comes back, wakes the module.
        if let Ok(mut shader) = ctx.world.resource_mut::<ShaderState>() {
            shader.follow_packages(OWNER, self.opener.service_requester());
        }
        // One first point of service: the creations of the device watched, the recipes asked.
        self.opener.request_service();
        Ok(Box::new(Running {
            pass: self.pass,
            opener: self.opener,
            _loading: self.loading,
            unavailable: self.unavailable,
            watched: None,
            ended: Vec::new(),
        }))
    }
}

/// The device whose creations wake the module.
struct Watched {
    device: Weak<GpuDevice>,
    ends: PipelineEnds,
}

/// The module running.
struct Running {
    pass: Arc<ScreenPass>,
    /// Held for the life of the module: its service is asked through it.
    opener: ModuleOpener,
    /// Held for the life of the module: the closing of the window of loading wakes it, when what no
    /// package gave becomes absent.
    _loading: LoadingWatch,
    unavailable: TopicEmitter,
    watched: Option<Watched>,
    /// The creations that ended since the last point of service: emptied in place, its room kept.
    ended: Vec<PipelineId>,
}

/// The words of `screen_pass.unavailable`: the format by its number, then the code by its own.
fn event_words(said: Unavailable) -> [u64; EVENT_PAYLOAD_WORDS] {
    let format = u64::from(t3dd_base::saturated_u32(said.format.rank())) + 1;
    [format, crate::codes::LIST.number_of(said.code), 0, 0, 0, 0]
}

impl Running {
    /// Watches the creations of `device`, and forgets what was held of another one. Whether a plan
    /// may have changed.
    fn follow_device(&mut self, device: Option<&Arc<GpuDevice>>) -> bool {
        let same = match (&self.watched, device) {
            (Some(watched), Some(device)) => {
                core::ptr::eq(watched.device.as_ptr(), Arc::as_ptr(device))
            }
            (None, None) => true,
            _ => false,
        };
        if same {
            return false;
        }
        self.watched = device.map(|device| Watched {
            device: Arc::downgrade(device),
            ends: device.watch_pipeline_ends_for(self.opener.service_requester()),
        });
        self.pass.forget_device()
    }
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("screen_pass.serve");
        let device = t3dd_gpu::module_device(ctx.world).and_then(|device| device.upgrade());
        let mut changed = self.follow_device(device.as_ref());
        if let Some(watched) = &self.watched {
            // Which creations ended is not needed: each line reads its own. Taken, so that the next
            // one wakes the module again.
            let _ = watched.ends.take(&mut self.ended);
            self.ended.clear();
        }
        if let Some(device) = &device
            && let Ok(mut state) = ctx.world.resource_mut::<ShaderState>()
        {
            let mut shaders = Shaders {
                system: &mut state.system,
                device,
                unserved: false,
            };
            let emitter = &self.unavailable;
            changed |= self.pass.serve(
                &mut shaders,
                &mut || stretched_samplers(device),
                &mut |said| {
                    let _ = emitter.emit(event_words(said));
                },
            );
            if shaders.unserved {
                // A cause that passes: `shader` takes the device at its own next service.
                self.opener.request_service();
            }
        }
        if changed {
            self.pass.ask_followers();
        }
    }

    /// Its pipelines let go in `shader`, its samplers given back, its state taken out of the world;
    /// its followers told, so that they plan nothing more.
    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        if let Some(device) = self
            .watched
            .as_ref()
            .and_then(|watched| watched.device.upgrade())
        {
            if let Ok(mut state) = context.world().resource_mut::<ShaderState>() {
                let _ = state.system.release(device.id(), OWNER);
            }
            self.pass.give_back(&device);
        }
        context.remove_resource(STATE_RESOURCE);
        self.pass.ask_followers();
    }
}

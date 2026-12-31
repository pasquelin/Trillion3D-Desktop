//! The module `render_graph` (§3.2): a module a project chooses, which requires `gpu`. Taken
//! without an output, it costs a word read at its point of service; switched off, its outputs give
//! their forms back.
//!
//! **Its state** lives in the world (`RenderGraphState`): the outputs, which the owners of the
//! outputs (`present`) open and serve at their own point of service, and which the commands read.
//! **Its point of service**, asked by each contribution deposited, applies the contributions and
//! posts the compilation of each form whose shape changed in a work of the background
//! (`compile_work.rs`); at the end of a compilation (`background_done`, at node S3 before the
//! point of service), it makes the objects of the form, binds it and makes the graph of its image,
//! by the compiler the board of the outputs lends.

use core::num::NonZeroUsize;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HasErrorCode as _, ModuleName, MonotonicClock, Nanos};
use t3dd_command::EventPayload;
use t3dd_ecs::{Resource, ResourceSet, RoomToFree};
use t3dd_module::{
    BackgroundDone, BackgroundTicket, HeldResource, JobTraits, ModuleDeclarations,
    ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule, RunningModule, ServiceContext,
    StartOutput, StopContext, TopicEmitter,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};

use crate::compile_work::{CompileEnd, CompilePoster, CompileWork};
use crate::graphs::{RenderGraphs, Said, device_footprints};
use crate::loading::{GraphLoading, HostSide};
use crate::settings::{RenderGraphSettings, SETTING_SETS};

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
    /// The clock of the engine: the commands read the age of a compilation on it.
    #[reflect(skip)]
    pub clock: MonotonicClock,
}

impl core::fmt::Debug for RenderGraphState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RenderGraphState")
            .field("graphs", &self.graphs)
            .finish_non_exhaustive()
    }
}

/// Fixed (format): the journal channel of the module.
const RENDER_GRAPH_CHANNEL: &str = "render_graph";

/// Setting default (journal.level.render_graph): what the module says of the outputs whose images are
/// lost, and why.
pub const RENDER_GRAPH_CHANNEL_LEVEL: t3dd_journal::JournalLevel = t3dd_journal::JournalLevel::Info;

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

/// The poster of the compilations of the module: its opener.
struct OpenerPoster<'a>(&'a ModuleOpener);

impl CompilePoster for OpenerPoster<'_> {
    fn post(
        &mut self,
        work: Box<CompileWork>,
        traits: JobTraits,
    ) -> Result<BackgroundTicket, EngineError> {
        self.0.spawn_background(work, traits)
    }

    fn cancel_idle(&mut self, ticket: BackgroundTicket) -> bool {
        self.0.cancel_background_idle(ticket)
    }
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
        declared.journal_channel(
            RENDER_GRAPH_CHANNEL,
            t3dd_module::channel_level!(RENDER_GRAPH_CHANNEL_LEVEL),
        );
        let _ = declared.memory_account(ACCOUNT)?;
        // The forms compiled, handed to `shader` through the window of loading (render graph R2.3, `loading.rs`).
        declared.loading_depot_posts(t3dd_gpu::SHAPE_PIPELINES_DEPOT);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let settings = RenderGraphSettings::read(context);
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
        let clock = context.clock();
        // Each compilation asks the device of its output (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md` G6).
        let footprints = device_footprints(account).map_err(|error| {
            EngineError::new(
                error.code(),
                t3dd_base::message!("the module render_graph has no name for its resources"),
            )
        })?;
        let mut graphs = RenderGraphs::new(
            MODULE_NAME,
            settings.graph_settings(),
            queue,
            account,
            footprints,
            clock,
        );
        let opener = context.opener();
        graphs.set_service(opener.service_requester());
        let loading = GraphLoading::new(Box::new(HostSide {
            hold: opener.loading_hold()?,
            watch: opener.loading_watch(),
            depot: opener.loading_depot(t3dd_gpu::SHAPE_PIPELINES_DEPOT)?,
        }));
        Ok(Box::new(Prepared {
            loading,
            state: RenderGraphState {
                graphs,
                settings,
                clock,
            },
            opener: opener.clone(),
            clock,
            emitters: Emitters {
                compiled: context.emitter(crate::commands::COMPILED.name)?,
                failed: context.emitter(crate::commands::COMPILE_FAILED.name)?,
                skipped: context.emitter(crate::commands::PASS_SKIPPED.name)?,
                import_lost: context.emitter(crate::commands::IMPORT_LOST.name)?,
                unused: context.emitter(crate::commands::DECLARED_UNUSED.name)?,
                switched: context.emitter(crate::commands::PASS_STATE_CHANGED.name)?,
                rejected: context.emitter(crate::commands::FORM_REJECTED.name)?,
            },
        }))
    }
}

/// The module prepared: its state, placed in the world at its installation.
struct Prepared {
    loading: GraphLoading,
    state: RenderGraphState,
    opener: ModuleOpener,
    clock: MonotonicClock,
    emitters: Emitters,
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
        output.resource(HeldResource::of::<RenderGraphState>(STATE_RESOURCE));
        Ok(Box::new(Running {
            loading: self.loading,
            opener: self.opener,
            clock: self.clock,
            due: None,
            emitters: self.emitters,
            trim_asked: false,
        }))
    }
}

/// The module running.
struct Running {
    /// Its part in the window of loading: its hold, the forms it hands `shader`.
    loading: GraphLoading,
    /// Held for the life of the module: its service is asked through it.
    opener: ModuleOpener,
    clock: MonotonicClock,
    /// When the module wants to be served again without a request.
    due: Option<u64>,
    emitters: Emitters,
    /// A trim of the memory asked: its arenas are given back at the point of service, with the
    /// world in hand.
    trim_asked: bool,
}

/// The emitters of the events of the module.
struct Emitters {
    compiled: TopicEmitter,
    failed: TopicEmitter,
    skipped: TopicEmitter,
    import_lost: TopicEmitter,
    unused: TopicEmitter,
    switched: TopicEmitter,
    rejected: TopicEmitter,
}

impl Running {
    /// Says `said` by its event: one compare and a store into the ring of the event, nothing
    /// when no one listens.
    fn say(&self, said: Said) {
        let emitters = &self.emitters;
        let emitter = match &said {
            Said::Compiled { .. } => &emitters.compiled,
            Said::Refused { .. } => &emitters.failed,
            Said::Skipped { .. } => &emitters.skipped,
            Said::ImportLost { .. } => &emitters.import_lost,
            Said::Unused { .. } => &emitters.unused,
            Said::Switched { .. } => &emitters.switched,
            Said::Rejected { .. } => &emitters.rejected,
        };
        let _ = emitter.emit(event_words(said));
    }
}

/// The words of the event that says `said`: its output (its slot, its generation), then what
/// the event declares, the words left zero.
fn event_words(said: Said) -> EventPayload {
    let (output, first, second) = match said {
        Said::Compiled { output, passes } => (output, u64::from(passes), 0),
        Said::Refused { output, error } => (output, crate::codes::LIST.number_of(error.code()), 0),
        Said::Skipped {
            output,
            passes,
            faults,
        } => (output, passes, faults),
        Said::ImportLost { output, imports } => (output, imports, 0),
        Said::Unused {
            output,
            position,
            rank,
        } => (output, u64::from(position), u64::from(rank)),
        Said::Switched {
            output,
            position,
            off,
        } => (output, u64::from(position), u64::from(off)),
        Said::Rejected {
            output,
            lost,
            form_before,
        } => (output, u64::from(lost), u64::from(form_before)),
    };
    let (slot, generation) = RenderGraphs::words(output);
    [slot, generation, first, second, 0, 0]
}

impl RunningModule for Running {
    /// The arenas of the transients past the forms in place are given back at the point of
    /// service this asks, with the world in hand: the trim of the memory of the card, under the
    /// scopes of the buffers and of everything.
    fn trim(&mut self, scope: TrimScope, _report: &mut TrimReport, _gone: &mut RoomToFree) {
        if scope.covers_buffers() {
            self.trim_asked = true;
            self.opener.request_service();
        }
    }

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        if let Ok(mut state) = ctx.world.resource_mut::<RenderGraphState>()
            && state.settings.write(values)
        {
            let applied = state.settings.graph_settings();
            // What it changes is compiled at the point of service it asks.
            state.graphs.apply_settings(applied);
        }
    }

    /// The end of a compilation of the background: its form made, bound and its graph ready, at
    /// node S3 before the point of service; without a board of the outputs, a form or a refusal is
    /// let go, counted, and its demand posted again at the first point of service that has one,
    /// a cancel, an interruption or an end without its form noted as with one — the last as
    /// interrupted —, and the service asked. The end of a work of another type
    /// is let go.
    fn background_done(&mut self, done: BackgroundDone, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("render_graph.compile_ended");
        let Some(end) = CompileEnd::of(done.end) else {
            return;
        };
        let compiler = ctx.output.and_then(|board| board.graph_compiler());
        let now = self.clock.now().0;
        if let Ok(mut state) = ctx.world.resource_mut::<RenderGraphState>() {
            match compiler {
                Some(compiler) => {
                    let _ = state.graphs.compile_ended(done.ticket, end, &compiler, now);
                }
                None => state.graphs.let_go_compilation(done.ticket, end),
            }
            for said in state.graphs.take_said() {
                self.say(said);
            }
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("render_graph.serve");
        let compiler = ctx.output.and_then(|board| board.graph_compiler());
        let Ok(mut state) = ctx.world.resource_mut::<RenderGraphState>() else {
            return;
        };
        self.loading.before(&mut state.graphs);
        if let Some(compiler) = compiler {
            let now = self.clock.now().0;
            if core::mem::take(&mut self.trim_asked) {
                let _ = state.graphs.trim();
            }
            let _ = state
                .graphs
                .serve(&compiler, now, &mut OpenerPoster(&self.opener));
            for said in state.graphs.take_said() {
                self.say(said);
            }
            for starved in state.graphs.take_without_room() {
                t3dd_journal::journal!(
                    warn,
                    RENDER_GRAPH_CHANNEL,
                    "the pass `{}` of the output `{}` has no room in the upload ring, which can grow no more: {} images lost in a row, the last one stays shown (the channel `gpu` says what holds the ring)",
                    starved.pass.as_str(),
                    starved.output.as_str(),
                    starved.images
                );
            }
            self.due = state.graphs.next_due();
        }
        self.loading.after(&mut state.graphs);
    }

    fn service_due(&self) -> Option<Nanos> {
        self.due.map(Nanos)
    }

    /// Its state taken out of the world and dropped: every output closed, every object and
    /// every heap given back (`RenderGraphs`'s drop).
    fn stop(mut self: Box<Self>, context: &mut StopContext<'_>) {
        // The forms in place let go with the module: said to the taker of the depot.
        if let Ok(mut state) = context.world().resource_mut::<RenderGraphState>() {
            self.loading.stop(&mut state.graphs.shapes);
        }
        context.remove_resource(STATE_RESOURCE);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_module::ModuleDefinition;

    use super::{MODULE, event_words};
    use crate::graphs::Said;

    /// The module declares its settings, its codes, its state and its commands, twice the same.
    /// Fault seen failing: a declaration that refuses a set of settings of the module.
    #[test]
    fn the_module_declares_itself() {
        assert!(MODULE.declare().is_ok());
        assert!(MODULE.declare().is_ok());
    }

    /// `render_graph.pass_skipped` says the output, the passes skipped, then the passes at fault.
    /// Fault seen failing: the count of the passes at fault left zero.
    #[test]
    fn pass_skipped_says_the_skips_then_the_faults() {
        let output = crate::graphs_tests::Opened::new(1).id;
        let said = Said::Skipped {
            output,
            passes: 2,
            faults: 3,
        };
        let (slot, generation) = crate::graphs::RenderGraphs::words(output);
        assert_eq!(event_words(said), [slot, generation, 2, 3, 0, 0]);
    }

    /// The number of each code published never moves. Fault seen failing: two codes changed place.
    #[test]
    fn the_numbers_of_the_codes_do_not_move() {
        t3dd_base::test_support::codes_keep_their_numbers(
            &crate::codes::LIST,
            &[
                "render_graph.name_taken",
                "render_graph.too_many",
                "render_graph.pass_without_record",
                "render_graph.wrong_resource_kind",
                "render_graph.foreign_token",
                "render_graph.unknown_resource",
                "render_graph.not_exportable",
                "render_graph.history_layers",
                "render_graph.read_before_write",
                "render_graph.conflicting_uses",
                "render_graph.cycle",
                "render_graph.unknown_anchor",
                "render_graph.import_mismatch",
                "render_graph.export_never_written",
                "render_graph.optional_reaches_output",
                "render_graph.aliased_read_uninitialized",
                "render_graph.memory_over_budget",
                "render_graph.over_limits",
                "render_graph.alias_without_cut",
                "render_graph.unknown_output",
                "render_graph.contribution_queue_full",
                "render_graph.undeclared_pipeline",
                "render_graph.not_optional",
                "render_graph.range_on_import",
                "render_graph.current_import_use",
                "render_graph.form_rejected",
                "render_graph.compile_interrupted",
                "render_graph.device_ended",
                "render_graph.pass_over_declared",
                "render_graph.pass_unbound",
                "render_graph.kept_tape_missing",
                "render_graph.pass_panicked",
                "render_graph.node_panicked",
                "render_graph.footprint_refused",
            ],
        );
    }

    /// `render_graph.compile_failed` says the code of the refusal by its rank in the list plus one,
    /// 0 for a code of another domain. Fault seen failing: the rank said without the one more.
    #[test]
    fn compile_failed_says_the_number_of_the_code() {
        let output = crate::graphs_tests::Opened::new(1).id;
        let number = |code| {
            let error = crate::RenderGraphError::Refused { code };
            event_words(Said::Refused { output, error })[2]
        };
        for (code, wanted) in crate::codes::LIST.codes.iter().zip(1_u64..) {
            assert_eq!(number(**code), wanted, "{code}");
        }
        assert_eq!(number(t3dd_base::codes::TEXT_INVALID), 0);
    }

    /// `render_graph.form_rejected` says the output, the images lost, then whether a form before
    /// draws again. Fault seen failing: the last word left zero.
    #[test]
    fn form_rejected_says_the_images_then_the_form_before() {
        let output = crate::graphs_tests::Opened::new(1).id;
        let said = Said::Rejected {
            output,
            lost: 2,
            form_before: true,
        };
        let (slot, generation) = crate::graphs::RenderGraphs::words(output);
        assert_eq!(event_words(said), [slot, generation, 2, 1, 0, 0]);
    }
}

//! The template of the graph of service (`docs/design/frame.md` §3.8): its nodes in their
//! order, each after the one before, compiled off the frame and bound without a share of the
//! storage (none of its nodes takes one).

use std::sync::Arc;

use t3dd_base::{HasErrorCode, MonotonicClock};
use t3dd_command::Registry;
use t3dd_tasks::{
    CompiledGraph, ExclusiveTask, GraphSpec, NodeKind, NodeOrigin, NodeSpec, Scheduler,
};

use super::ServiceGraph;
use super::nodes::{ServiceEnd, ServiceTrim, SettingsIntake, SettingsPublication};
use super::swap::ServiceHookNode;
use crate::step::{FRAME_MODULE, errors};
use crate::track::FrameError;

/// Fixed (format): the name of the graph of service, as `task.graph.list` shows it.
const SERVICE_GRAPH_NAME: &str = "frame.service";

/// Fixed (format): the name of node S1, the intake of the settings service.
const INTAKE_NODE: &str = "frame.service.settings_intake";
/// Fixed (format): the name of node S2, the publication of the settings.
const PUBLICATION_NODE: &str = "frame.service.settings_publication";
/// Fixed (format): the name of the node of the hooks of the service lot.
const HOOK_NODE: &str = "frame.service.hooks";
/// Fixed (format): the name of node S5, the trim.
const TRIM_NODE: &str = "frame.service.trim";
/// Fixed (format): the name of node S6, the end of the lot.
const END_NODE: &str = "frame.service.end";

/// What the service lot of the main track reaches besides its input: the registry of the
/// commands the settings service begins and closes its passes with, and the clock of the
/// engine.
struct MainService {
    commands: Arc<Registry>,
    clock: MonotonicClock,
}

/// The template of the graph of service of a track.
pub struct ServiceTemplate {
    main: Option<MainService>,
}

impl ServiceTemplate {
    /// The graph of service of a track that is not the main one: no node of the settings.
    pub fn track() -> Self {
        Self { main: None }
    }

    /// The graph of service of the main track, whose lot carries the settings service and the
    /// hook of the service lot: `commands` is the registry of the commands, `clock` the
    /// engine's.
    pub fn main(commands: Arc<Registry>, clock: MonotonicClock) -> Self {
        Self {
            main: Some(MainService { commands, clock }),
        }
    }

    /// The nodes of the graph, in their order.
    pub fn assemble(self) -> GraphSpec {
        let mut spec = GraphSpec::new(SERVICE_GRAPH_NAME, Vec::new());
        if let Some(main) = self.main {
            push_after(
                &mut spec,
                INTAKE_NODE,
                Box::new(SettingsIntake {
                    commands: Arc::clone(&main.commands),
                    clock: main.clock,
                }),
            );
            push_after(
                &mut spec,
                PUBLICATION_NODE,
                Box::new(SettingsPublication {
                    commands: main.commands,
                    clock: main.clock,
                }),
            );
            push_after(
                &mut spec,
                HOOK_NODE,
                Box::new(ServiceHookNode { clock: main.clock }),
            );
        }
        push_after(&mut spec, TRIM_NODE, Box::new(ServiceTrim));
        push_after(&mut spec, END_NODE, Box::new(ServiceEnd));
        spec
    }

    /// The graph compiled, off the frame, by a work of the background: bound in the lot of
    /// service of its track (node S6, or S2 for a track being born).
    ///
    /// # Errors
    ///
    /// The scheduler refused the graph.
    pub fn compile(self, scheduler: &Scheduler) -> Result<CompiledService, FrameError> {
        let main = self.main.is_some();
        let graph = scheduler
            .compile_graph(self.assemble())
            .map_err(|error| errors::of_code(error.code(), "the scheduler"))?;
        Ok(CompiledService { graph, main })
    }

    /// The graph compiled and bound, off the frame: what a host gives a track it adds.
    ///
    /// # Errors
    ///
    /// The scheduler refused the graph, or a node its binding.
    pub fn bound(self, scheduler: &Scheduler) -> Result<ServiceGraph, FrameError> {
        self.compile(scheduler)?
            .bind()
            .map_err(|refused| refused.error)
    }
}

/// A graph of service compiled and not bound yet, and whether it is the main one.
pub struct CompiledService {
    graph: CompiledGraph,
    main: bool,
}

/// A binding of a graph of service refused: why, and the compiled graph, to try again at the
/// next service.
pub struct ServiceBindRefused {
    /// Why.
    pub error: FrameError,
    /// The graph, unchanged.
    pub service: CompiledService,
}

impl CompiledService {
    /// Whether it holds the nodes of the main track (S1, S2, the hook).
    pub fn is_main(&self) -> bool {
        self.main
    }

    /// Binds the graph: none of its nodes takes a share of the storage, so it binds without the
    /// world. Out of a step.
    ///
    /// # Errors
    ///
    /// A node refused its binding: the graph comes back with the error.
    pub fn bind(self) -> Result<ServiceGraph, Box<ServiceBindRefused>> {
        let main = self.main;
        match self.graph.bind(&mut ()) {
            Ok(graph) => Ok(ServiceGraph { graph, main }),
            Err(refused) => Err(Box::new(ServiceBindRefused {
                error: errors::of_code(refused.error.code, refused.node),
                service: Self {
                    graph: refused.graph,
                    main,
                },
            })),
        }
    }
}

/// Appends an exclusive node of the template, after the node before it.
fn push_after(spec: &mut GraphSpec, name: &'static str, task: Box<dyn ExclusiveTask>) {
    let mut node = NodeSpec::new(name, FRAME_MODULE, NodeKind::Exclusive(task));
    node.origin = NodeOrigin::Template;
    spec.nodes.push(node);
}

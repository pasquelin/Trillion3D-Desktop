//! The template of the graph of service (`docs/design/frame.md` §3.8): its nodes in their
//! order, each after the one before, compiled off the frame and bound without a share of the
//! storage (none of its nodes takes one).

use std::sync::Arc;

use t3dd_base::{HasErrorCode, MonotonicClock};
use t3dd_command::Registry;
use t3dd_tasks::{BoundGraph, ExclusiveTask, GraphSpec, NodeKind, NodeOrigin, NodeSpec, Scheduler};

use super::nodes::{ServiceEnd, ServiceTrim, SettingsIntake, SettingsPublication};
use super::swap::{FrameReloadSettings, ServiceHookNode};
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
    max_pause_steps: u32,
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
    /// hooks: `commands` is the registry of the commands, `clock` the engine's, `reload` the
    /// cap of a swap of the code.
    pub fn main(
        commands: Arc<Registry>,
        clock: MonotonicClock,
        reload: &FrameReloadSettings,
    ) -> Self {
        Self {
            main: Some(MainService {
                commands,
                clock,
                max_pause_steps: reload.max_pause_steps,
            }),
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
                }),
            );
            push_after(
                &mut spec,
                HOOK_NODE,
                Box::new(ServiceHookNode {
                    clock: main.clock,
                    max_pause_steps: main.max_pause_steps,
                }),
            );
        }
        push_after(&mut spec, TRIM_NODE, Box::new(ServiceTrim));
        push_after(&mut spec, END_NODE, Box::new(ServiceEnd));
        spec
    }

    /// The graph compiled and bound, off the frame.
    ///
    /// # Errors
    ///
    /// The scheduler refused the graph, or a node its binding.
    pub fn bound(self, scheduler: &Scheduler) -> Result<BoundGraph, FrameError> {
        let compiled = scheduler
            .compile_graph(self.assemble())
            .map_err(|error| errors::of_code(error.code(), "the scheduler"))?;
        compiled
            .bind(&mut ())
            .map_err(|refused| errors::of_code(refused.error.code, refused.node))
    }
}

/// Appends an exclusive node of the template, after the node before it.
fn push_after(spec: &mut GraphSpec, name: &'static str, task: Box<dyn ExclusiveTask>) {
    let mut node = NodeSpec::new(name, FRAME_MODULE, NodeKind::Exclusive(task));
    node.origin = NodeOrigin::Template;
    spec.nodes.push(node);
}

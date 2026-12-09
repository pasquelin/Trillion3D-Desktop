//! The nodes a crate above the frame adds to the template of the graph of service
//! (`docs/design/frame.md` §3.8): each at its place — before the trim by its rank, then in the
//! order of the calls; after the trim in the order of the calls —, with its owner and the
//! origin of the template; and the graphs compiled by the handle of compilation as the
//! scheduler compiles them.

use std::sync::Arc;

use t3dd_base::ModuleName;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::service::{ServicePlace, ServiceTemplate};
use t3dd_frame::step::{StepTarget, StepTemplate};
use t3dd_tasks::{BoundGraph, ExclusiveOutcome, NodeOrigin, Scheduler};

use super::boundary::tally_world;
use super::tally::tally_commands;
use super::trial::node_names;
use crate::l2_common::{Rig, within};
use t3dd_tasks::test_support::exclusive_task;

/// The owner of the nodes the tests add.
const ADDER: ModuleName = ModuleName("adder");

/// An exclusive node that does nothing.
fn idle() -> Box<dyn t3dd_tasks::ExclusiveTask> {
    exclusive_task(|_, _| Ok(ExclusiveOutcome::Continue))
}

/// The template `template` with four nodes added, out of the order of their places.
fn with_four(template: ServiceTemplate) -> ServiceTemplate {
    template
        .with_node(ServicePlace::AfterTrim, "added.after", ADDER, idle())
        .with_node(ServicePlace::BeforeTrim(1), "added.rank_1", ADDER, idle())
        .with_node(ServicePlace::BeforeTrim(0), "added.rank_0", ADDER, idle())
        .with_node(
            ServicePlace::BeforeTrim(1),
            "added.rank_1_later",
            ADDER,
            idle(),
        )
}

#[test]
fn added_service_nodes_take_their_place() {
    within(|| {
        let main = ServiceTemplate::main(Arc::new(tally_commands()));
        assert!(main.is_main());
        let spec = with_four(main).assemble();
        let names: Vec<&str> = spec.nodes.iter().map(|node| node.name).collect();
        assert_eq!(
            names,
            [
                "frame.service.settings_intake",
                "frame.service.settings_publication",
                "frame.service.hooks",
                "added.rank_0",
                "added.rank_1",
                "added.rank_1_later",
                "frame.service.trim",
                "added.after",
                "frame.service.end",
            ]
        );
        for node in spec
            .nodes
            .iter()
            .filter(|node| node.name.starts_with("added."))
        {
            assert_eq!(node.module, ADDER);
            assert_eq!(node.origin, NodeOrigin::Template);
            assert!(node.presence.is_none());
        }
        // Out of the main track, the nodes before the trim are at the head.
        let track = ServiceTemplate::track();
        assert!(!track.is_main());
        let spec = with_four(track).assemble();
        let names: Vec<&str> = spec.nodes.iter().map(|node| node.name).collect();
        assert_eq!(
            names,
            [
                "added.rank_0",
                "added.rank_1",
                "added.rank_1_later",
                "frame.service.trim",
                "added.after",
                "frame.service.end",
            ]
        );
    });
}

/// The names of the nodes of `graph`, in their ranks, as the scheduler reads them installed in
/// a slot of its own, given back after.
fn installed_names(scheduler: &Scheduler, graph: BoundGraph) -> Vec<&'static str> {
    let slot = match scheduler.reserve_graph_slot() {
        Ok(slot) => slot,
        Err(error) => panic!("a slot of graph is reserved: {error}"),
    };
    if let Err(refused) = scheduler.install_graph(slot, graph) {
        panic!("the graph installs: {}", refused.error);
    }
    let names = match scheduler.graph_nodes(slot) {
        Ok(nodes) => nodes.iter().map(|node| node.name).collect(),
        Err(error) => panic!("the nodes of the graph read: {error}"),
    };
    if let Err(error) = scheduler.release_graph_slot(slot) {
        panic!("the slot of graph is given back: {error}");
    }
    names
}

/// The handle of compilation gives the graphs the scheduler gives: the same nodes in the same
/// ranks, the nodes of the template assembled, and whether the graph of service is the main one.
/// The lanes and the clock it gives a graph of steps are proven beside the graph of steps.
#[test]
fn compile_with_gives_the_graph_compile_gives() {
    within(|| {
        let rig = Rig::new(1, &FrameSettings::default());
        let compiler = rig.scheduler.graph_compiler();
        let service = |template: Result<_, _>| match template {
            // Compiled for no world: bound to a world of the tests it leaves at once.
            Ok(compiled) => {
                match t3dd_frame::service::CompiledService::bind(compiled, &mut tally_world()) {
                    Ok(graph) => (installed_names(&rig.scheduler, graph.graph), graph.main),
                    Err(refused) => panic!("the graph of service binds: {}", refused.error),
                }
            }
            Err(error) => panic!("the graph of service compiles: {error}"),
        };
        let assembled: Vec<&str> = with_four(ServiceTemplate::track())
            .assemble()
            .nodes
            .iter()
            .map(|node| node.name)
            .collect();
        let by_scheduler = service(with_four(ServiceTemplate::track()).compile(&rig.scheduler));
        let by_handle = service(with_four(ServiceTemplate::track()).compile_with(&compiler));
        assert_eq!(by_scheduler, by_handle);
        assert_eq!(by_handle, (assembled, false));
        let mut world = tally_world();
        let step = |world: &mut t3dd_ecs::World, by_handle: bool| {
            let graph = match StepTemplate::ordinary().assemble(&StepTarget::of(world), &[]) {
                Ok(graph) => graph,
                Err(error) => panic!("the graph of steps assembles: {error}"),
            };
            let assembled = node_names(&graph);
            let compiled = if by_handle {
                graph.compile_with(&compiler, None)
            } else {
                graph.compile(&rig.scheduler, None)
            };
            match compiled.map(|compiled| compiled.bind(world)) {
                Ok(Ok(bound)) => (installed_names(&rig.scheduler, bound), assembled),
                Ok(Err(refused)) => panic!("the graph of steps binds: {}", refused.error),
                Err(error) => panic!("the graph of steps compiles: {error}"),
            }
        };
        let (by_scheduler, assembled) = step(&mut world, false);
        assert_eq!(by_scheduler, assembled);
        assert_eq!(by_scheduler, step(&mut world, true).0);
    });
}

//! What the measured programs of the benches share of the scheduler of `t3dd_tasks`, written once
//! (README.md): the topology of the machine read on it (DEC-148), the base settings of a scheduler
//! of a bench, the busy threads checked against the units of the machine, the scheduler started
//! and its workers checked, a graph installed, and one run of a graph from the thread attached.
//! Each caller gives its own words for what it names. Served by `bench/ordonnanceur/timed` and
//! `bench/timed-gpu`; nothing of the graphics layer.

use t3dd_tasks::{
    AttachedThread, Band, Count, GraphSlot, GraphSpec, NodeSpec, RunOutcome, RunWait, Scheduler,
    SchedulerConfig, ThrottleConfig, VersionBase,
};
use t3dd_topology::CpuTopology;

/// Fixed (structure): no worker of service: the graph of a bench runs on the workers of frame,
/// and nothing serves between two runs on the scheduler.
pub const NO_SERVICE_WORKER: u32 = 0;

/// The base settings of a scheduler of a bench: `frame` workers of frame, none of service, the
/// probe off. The rest at the declared defaults of the crate built.
pub fn config(frame: u32) -> SchedulerConfig {
    let defaults = SchedulerConfig::default();
    SchedulerConfig {
        frame_workers: Count::Set(frame),
        service_workers: Count::Set(NO_SERVICE_WORKER),
        throttle: ThrottleConfig {
            probe: false,
            ..defaults.throttle
        },
        ..defaults
    }
}

/// The topology of the machine, read on it (DEC-148), with the line and the page the memory of
/// the engine reads: the line read, else the alignment the engine is compiled with.
///
/// # Errors
///
/// The topology not read.
pub fn machine() -> Result<CpuTopology, String> {
    let memory =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let line = memory
        .cache_line_bytes
        .unwrap_or(t3dd_alloc::CACHE_ALIGNMENT_BYTES);
    t3dd_topology::read_topology(
        line,
        memory.page_bytes,
        SchedulerConfig::default().same_level_ratio,
    )
    .map_err(|e| format!("the topology of the machine: {e}"))
}

/// Refuses `threads` busy threads past the units `topology` lets the process run on: a thread of
/// the bench that waits for a core measures the system, not what the bench times (DEC-148: the
/// units read, never assumed). `what` names the path or the shape, `lower` what to lower.
///
/// # Errors
///
/// The refusal.
pub fn fits(threads: u64, topology: &CpuTopology, what: &str, lower: &str) -> Result<(), String> {
    let units = u64::from(topology.permitted_units().len());
    if threads > units {
        return Err(format!(
            "{what}: {threads} busy threads on a machine of {units} units; lower {lower}"
        ));
    }
    Ok(())
}

/// Starts a scheduler with `config` on `topology`, and checks its workers: `frame` workers of
/// frame and none of service. Stopped again when refused. `what` names the path or the shape.
///
/// # Errors
///
/// The scheduler refused, or other workers than asked.
pub fn started(
    config: &SchedulerConfig,
    topology: &CpuTopology,
    frame: u32,
    what: &str,
) -> Result<Scheduler, String> {
    let scheduler =
        Scheduler::start(config, topology).map_err(|e| format!("the scheduler of {what}: {e}"))?;
    let counts = scheduler.worker_counts();
    if counts.frame != frame || counts.service != NO_SERVICE_WORKER {
        let why = format!(
            "{what}: the scheduler runs {} workers of frame and {} of service, not {frame} and 0",
            counts.frame, counts.service
        );
        scheduler.stop();
        return Err(why);
    }
    Ok(scheduler)
}

/// Compiles, binds and installs the graph `graph` of `nodes` in a slot of its own of `scheduler`;
/// `what` names it in a refusal (`the bench`, `an image`).
///
/// # Errors
///
/// The graph refused at its compilation, its binding, its slot or its installation.
pub fn install(
    scheduler: &Scheduler,
    graph: &'static str,
    nodes: Vec<NodeSpec>,
    what: &str,
) -> Result<GraphSlot, String> {
    let compiled = scheduler
        .compile_graph(GraphSpec::new(graph, nodes))
        .map_err(|e| format!("the graph of {what}: {e}"))?;
    let bound = compiled
        .bind(&mut ())
        .map_err(|refused| format!("the graph of {what}, node {}", refused.node))?;
    let slot = scheduler
        .reserve_graph_slot()
        .map_err(|e| format!("a slot of graph: {e}"))?;
    scheduler
        .install_graph(slot, bound)
        .map_err(|refused| format!("installing the graph of {what}: {}", refused.error))?;
    Ok(slot)
}

/// The words a run of a graph is said with when it fails: the run refused, the end that is not
/// done, the wait refused.
#[derive(Clone, Copy, Debug)]
pub struct RunWords {
    /// The run refused (`a run of the bench`).
    pub run: &'static str,
    /// The run ended otherwise than done (`a run ended so`).
    pub ended: &'static str,
    /// The wait refused (`the wait of the conductor`).
    pub wait: &'static str,
}

/// Runs the graph of `slot` once, in the band of a frame, and waits for its end, from the
/// thread attached `conductor`: a run that does not end done stops the path. `words` say a
/// failure.
///
/// # Errors
///
/// The run refused, ended otherwise than done, or its wait refused.
pub fn run_once(
    conductor: &mut AttachedThread,
    slot: GraphSlot,
    words: &RunWords,
) -> Result<(), String> {
    let ticket = conductor
        .run_graph(slot, Band::Frame, VersionBase(0))
        .map_err(|e| format!("{}: {e}", words.run))?;
    loop {
        match conductor.wait(ticket) {
            Ok(RunWait::Finished(RunOutcome::Done)) => return Ok(()),
            Ok(RunWait::Finished(other)) => return Err(format!("{}: {other:?}", words.ended)),
            Ok(RunWait::NotYet) => {}
            Err(e) => return Err(format!("{}: {e}", words.wait)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scheduler of a bench runs its workers of frame alone, the probe off.
    #[test]
    fn the_scheduler_of_a_bench_runs_its_frame_workers_alone() {
        let config = config(3);
        assert_eq!(config.frame_workers, Count::Set(3));
        assert_eq!(config.service_workers, Count::Set(NO_SERVICE_WORKER));
        assert!(!config.throttle.probe);
    }

    /// Past the units of the machine, the busy threads are refused, with what to lower.
    #[test]
    fn busy_threads_past_the_units_are_refused() {
        let topology = machine().unwrap_or_else(|e| panic!("{e}"));
        let units = u64::from(topology.permitted_units().len());
        assert!(fits(units, &topology, "a path", "the parts").is_ok());
        let refused = fits(units + 1, &topology, "a path", "the parts");
        assert!(refused.is_err_and(|why| why.ends_with("; lower the parts")));
    }
}

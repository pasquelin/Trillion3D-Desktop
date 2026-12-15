//! The errors of the graphs (§4), each with its stable code of the domain `task`: what the
//! compilation refuses, what an installation or a run refuses, and the codes a run ends with.
//! Small and `Copy`: an error never allocates.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use super::{MOST_GRAPHS, MOST_NODES};
use crate::participant::TaskError;
use crate::{GraphTableSettings, TaskPortsSettings, TaskSettings};

/// The codes of the graphs.
pub mod codes {

    t3dd_base::error_codes! {
        /// The slot is busy: a run of this graph is in flight, its body is read at this
        /// instant, or a signal of a milestone is still to be played — a fault named, never a
        /// wait.
        pub GRAPH_BUSY = "task.graph_busy";
        /// The constraints of order of the graph make a cycle.
        pub GRAPH_CYCLE = "task.graph_cycle";
        /// A node of a band of a frame depends on a node of service or of background.
        pub GRAPH_BAND_INVERSION = "task.graph_band_inversion";
        /// A constraint of order names a node the graph does not have.
        pub GRAPH_UNKNOWN_NODE = "task.graph_unknown_node";
        /// Past what a reference of a task or the word of a plan holds: 65 534 nodes
        /// (`MOST_NODES`), 65 535 blocks in a plan (`MOST_BLOCKS`), or 4 294 967 294 rows in a
        /// plan (`MOST_ROWS`).
        pub GRAPH_TOO_LARGE = "task.graph_too_large";
        /// The slot holds no graph, or no longer this one.
        pub UNKNOWN_GRAPH = "task.unknown_graph";
        /// Past `task.graphs.limit`, or the 16 384 a reference of a task holds.
        pub TOO_MANY_GRAPHS = "task.too_many_graphs";
        /// The input of the run was taken when an exclusive node asked for it.
        pub INPUT_BUSY = "task.input_busy";
        /// `RepeatStep` or `Finish` given by a node that is not the final one.
        pub REPEAT_NOT_FINAL = "task.repeat_not_final";
        /// The port of end is not registered.
        pub UNKNOWN_PORT = "task.unknown_port";
        /// An output ranged by block has a case still borrowed.
        pub OUTPUT_BUSY = "task.output_busy";
        /// A block past the cases of the round of an output ranged by block.
        pub OUTPUT_OUT_OF_RANGE = "task.output_out_of_range";
        /// The inbox of an attached thread cannot hold the nodes bound to it.
        pub INBOX_TOO_SMALL = "task.inbox_too_small";
        /// Every place of port of end is taken (`task.ports.max`).
        pub PORT_TABLE_FULL = "task.port_table_full";
        /// A node refused its binding, or the body of the graph was shared.
        pub BIND_FAILED = "task.bind_failed";
        /// A milestone declares the flag of presence of a module: absent, it would end without
        /// its signal and release its successors.
        pub MILESTONE_WITH_PRESENCE = "task.milestone_with_presence";
        /// A GPU version declared on a node whose determinism is required (DEC-173).
        pub GPU_VARIANT_ON_DETERMINISTIC_NODE = "task.gpu_variant_on_deterministic_node";
        /// A node panicked: of the template, or of a system under `task.panic.on_system =
        /// stop` (amendment 12 point 3).
        pub NODE_PANICKED = "task.node_panicked";
        /// The system named is not suspended.
        pub SYSTEM_NOT_SUSPENDED = "task.system_not_suspended";
        /// The node named is not a system a module declares: a node the engine poses (of the
        /// template of the step, or of the service) and a milestone are never switched off.
        pub NODE_NOT_A_SYSTEM = "task.node_not_a_system";
        /// The attached thread a node is bound to left while the node waited in its inbox.
        pub BOUND_THREAD_GONE = "task.bound_thread_gone";
        /// The list of the bodies replaced and not freed yet is full (`task.graphs.limit`):
        /// the installation or the release is refused rather than drop a body a participant
        /// may still hold.
        pub GRAPH_RETIRED_FULL = "task.graph_retired_full";
        /// An output ranged by block has fewer cases than a round asks: whoever holds it in
        /// `&mut` makes it grow (distinct from a case borrowed).
        pub OUTPUT_NEEDS_GROWTH = "task.output_needs_growth";
        /// A milestone signalled with no run of its graph in flight, or signalled already in
        /// this step: one signal per step.
        pub MILESTONE_REFUSED = "task.milestone_refused";
    }
}

/// What the graphs refuse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum GraphError {
    /// `task.graph_busy`.
    Busy,
    /// `task.graph_cycle`: a node on the cycle.
    Cycle {
        /// A node of the cycle.
        node: &'static str,
    },
    /// `task.graph_band_inversion`.
    BandInversion {
        /// The node of a band of a frame.
        node: &'static str,
        /// The node of service or background it depends on.
        depends_on: &'static str,
    },
    /// `task.graph_unknown_node`.
    UnknownNode {
        /// The node whose constraint names nothing.
        node: &'static str,
    },
    /// `task.graph_too_large`.
    TooLarge,
    /// `task.unknown_graph`.
    UnknownGraph,
    /// `task.too_many_graphs`.
    TooManyGraphs,
    /// `task.unknown_port`.
    UnknownPort,
    /// `task.inbox_too_small`.
    InboxTooSmall,
    /// `task.port_table_full`.
    PortTableFull,
    /// `task.gpu_variant_on_deterministic_node`.
    GpuVariantOnDeterministicNode {
        /// The node.
        node: &'static str,
    },
    /// `task.milestone_with_presence`.
    MilestoneWithPresence {
        /// The milestone.
        node: &'static str,
    },
    /// `task.system_not_suspended`.
    SystemNotSuspended,
    /// `task.node_not_a_system`.
    NodeNotASystem,
    /// `task.milestone_refused`: no run in flight, or a signal already in this step.
    MilestoneRefused,
    /// `task.graph_retired_full`.
    RetiredFull,
    /// An error of the core of the scheduler (a queue full, the stop).
    Task(TaskError),
}

impl HasErrorCode for GraphError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Busy => codes::GRAPH_BUSY,
            Self::Cycle { .. } => codes::GRAPH_CYCLE,
            Self::BandInversion { .. } => codes::GRAPH_BAND_INVERSION,
            Self::UnknownNode { .. } => codes::GRAPH_UNKNOWN_NODE,
            Self::TooLarge => codes::GRAPH_TOO_LARGE,
            Self::UnknownGraph => codes::UNKNOWN_GRAPH,
            Self::TooManyGraphs => codes::TOO_MANY_GRAPHS,
            Self::UnknownPort => codes::UNKNOWN_PORT,
            Self::InboxTooSmall => codes::INBOX_TOO_SMALL,
            Self::PortTableFull => codes::PORT_TABLE_FULL,
            Self::GpuVariantOnDeterministicNode { .. } => codes::GPU_VARIANT_ON_DETERMINISTIC_NODE,
            Self::MilestoneWithPresence { .. } => codes::MILESTONE_WITH_PRESENCE,
            Self::SystemNotSuspended => codes::SYSTEM_NOT_SUSPENDED,
            Self::NodeNotASystem => codes::NODE_NOT_A_SYSTEM,
            Self::MilestoneRefused => codes::MILESTONE_REFUSED,
            Self::RetiredFull => codes::GRAPH_RETIRED_FULL,
            Self::Task(error) => error.code(),
        }
    }
}

/// Fixed (standard): the digits of a group, as the docs write a number (ISO 80000-1: groups of
/// three digits, a space between two groups).
const GROUP_DIGITS: u32 = 3;

/// Fixed (standard): the space between two groups of digits (ISO 80000-1).
const GROUP_SEPARATOR: char = ' ';

/// The base of the writing of a number in decimal, the socle's (`t3dd_base::DECIMAL_BASE`),
/// widened without loss.
const DECIMAL_BASE: u32 = t3dd_base::DECIMAL_BASE as u32;

/// The value of one group: the base to the power of its digits.
const GROUP_SIZE: u32 = DECIMAL_BASE.pow(GROUP_DIGITS);

/// The width of a group after the first, its zeros of head kept.
const GROUP_WIDTH: usize = GROUP_DIGITS as usize;

/// A bound written as the docs write it: its digits in groups (`GROUP_DIGITS`), a separator
/// between them (`GROUP_SEPARATOR`).
struct Spaced(u32);

impl fmt::Display for Spaced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (high, low) = (self.0 / GROUP_SIZE, self.0 % GROUP_SIZE);
        if high == 0 {
            write!(f, "{low}")
        } else {
            write!(f, "{}{GROUP_SEPARATOR}{low:0GROUP_WIDTH$}", Spaced(high))
        }
    }
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str(
                "the slot of this graph is busy: a run of it is in flight, its body is read at this instant, or a signal of a milestone is still to be played; a graph runs once at a time and is replaced only between two runs — retry",
            ),
            Self::Cycle { node } => write!(f, "the constraints of order make a cycle through `{node}`"),
            Self::BandInversion { node, depends_on } => write!(
                f,
                "`{node}`, of a band of a frame, depends on `{depends_on}`, of service or background: a frame never waits for the background"
            ),
            Self::UnknownNode { node } => write!(
                f,
                "a constraint of order of `{node}` names a node the graph does not have"
            ),
            Self::TooLarge => write!(
                f,
                "more nodes than a reference of a task holds: at most {} per graph",
                Spaced(MOST_NODES)
            ),
            Self::UnknownGraph => f.write_str("the slot holds no graph, or no longer this one"),
            Self::TooManyGraphs => write!(
                f,
                "every slot of graph is taken (`{setting}`, which goes up to {} living graphs)",
                Spaced(MOST_GRAPHS),
                setting = GraphTableSettings::LIMIT_NAME,
            ),
            Self::UnknownPort => f.write_str("this port of end is not registered"),
            Self::InboxTooSmall => f.write_str(t3dd_base::joined_text!(
                "the inbox of an attached thread cannot hold the nodes bound to it (`",
                TaskSettings::ATTACHED_INBOX_SLOTS_NAME,
                "`): nothing is installed",
            )),
            Self::PortTableFull => f.write_str(t3dd_base::joined_text!(
                "every place of port of end is taken (`",
                TaskPortsSettings::MAX_NAME,
                "`)",
            )),
            Self::GpuVariantOnDeterministicNode { node } => write!(
                f,
                "`{node}` declares a GPU version and requires determinism: a simulation identical from one machine to another stays on the processor"
            ),
            Self::MilestoneWithPresence { node } => write!(
                f,
                "the milestone `{node}` declares the presence of a module: a milestone ends by its signal, never because a module is absent"
            ),
            Self::SystemNotSuspended => f.write_str("this system is not suspended"),
            Self::NodeNotASystem => f.write_str(
                "this node is posed by the engine or is a milestone, not a system a module declares: it is never switched off",
            ),
            Self::MilestoneRefused => f.write_str(
                "this milestone is signalled with no run of its graph in flight, or a second time in this step",
            ),
            Self::RetiredFull => f.write_str(t3dd_base::joined_text!(
                "too many bodies replaced are not freed yet (`",
                GraphTableSettings::LIMIT_NAME,
                "`): retry once the participants rested",
            )),
            Self::Task(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl std::error::Error for GraphError {}

impl From<TaskError> for GraphError {
    fn from(error: TaskError) -> Self {
        Self::Task(error)
    }
}

#[cfg(test)]
mod tests {
    use super::{GraphError, Spaced};

    /// A bound in a message is written as the docs write it.
    #[test]
    fn a_bound_is_written_in_groups_of_three() {
        for (value, written) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1 000"),
            (16_384, "16 384"),
            (65_534, "65 534"),
            (1_000_007, "1 000 007"),
            (u32::MAX, "4 294 967 295"),
        ] {
            assert_eq!(Spaced(value).to_string(), written);
        }
        assert!(
            GraphError::TooLarge
                .to_string()
                .contains("at most 65 534 per graph")
        );
        assert!(
            GraphError::TooManyGraphs
                .to_string()
                .contains("`task.graphs.limit`, which goes up to 16 384 living graphs")
        );
    }
}

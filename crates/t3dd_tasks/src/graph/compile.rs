//! Time 1 and time 2 of a graph (§3.7): compiled off the frame, without the world — edges from
//! the accesses, the barriers and the constraints, a cycle or a band inversion refused, a
//! GPU version refused on a node whose determinism is required, the transitive reduction,
//! the ranks, flat arrays — then bound in the lot of service, each node taking once what it
//! reaches. The body is put under its shared ownership here, at compile time: the binding
//! reaches the nodes by `Arc::get_mut`, the installation only moves it.

use core::any::Any;
use core::panic::AssertUnwindSafe;
use std::sync::Arc;

use t3dd_collections::{FastMap, OnCycle, Ones, WORD_BITS, bit_place, stable_order};

use super::body::{GraphBody, NodeBody, NodeTask};
use super::error::{GraphError, codes};
use super::spec::{BindError, Determinism, GraphSpec, NodeKind, NodeSpec, OrderConstraint};
use super::table::keep_names;
use crate::queue::Band;

/// Fixed (structure): the most nodes of a graph: what the bits of node of a reference of a
/// task hold, less the place of the virtual source of the roots (§9, constant of structure).
pub const MOST_NODES: u32 = (1 << crate::queue::NODE_BITS) - 2;

/// Fixed (structure): the starts of the lists of successors beyond one per node: the virtual
/// source of the roots, and the end of the last list.
const SUCCESSOR_STARTS_BEYOND: usize = 2;

/// A graph compiled, not yet bound: never installed (time 1).
pub struct CompiledGraph {
    pub(crate) body: Arc<GraphBody>,
}

/// A graph bound: the only thing `install_graph` takes (time 2).
pub struct BoundGraph {
    pub(crate) body: Arc<GraphBody>,
}

/// A binding refused: the graph comes back, for another try at the next service.
pub struct BindRefused {
    /// The node that refused, or the graph whose body was shared.
    pub node: &'static str,
    /// Why.
    pub error: BindError,
    /// The graph, unchanged but for the nodes bound before the refusal: the next try binds
    /// every node again, with the binding it is given.
    pub graph: CompiledGraph,
}

impl CompiledGraph {
    /// Time 2 (§3.7), in the lot of service, out of a step: each node, in the order of its
    /// rank, takes once what it reaches in `binding`. No allocation.
    ///
    /// # Errors
    ///
    /// `BindRefused`, with the node and the graph, when a node refuses or the body is shared
    /// (`task.bind_failed`, a fault named: the compilation made it alone).
    pub fn bind(mut self, binding: &mut dyn Any) -> Result<BoundGraph, BindRefused> {
        let Some(body) = Arc::get_mut(&mut self.body) else {
            return Err(BindRefused {
                node: "",
                error: BindError {
                    code: codes::BIND_FAILED,
                },
                graph: self,
            });
        };
        let mut refused = None;
        for node in body.nodes.iter_mut() {
            // A panic in a binding refuses the graph, which comes back.
            let bound = std::panic::catch_unwind(AssertUnwindSafe(|| match &mut node.task {
                NodeTask::Parallel(task) => task.bind(binding),
                NodeTask::Exclusive(task) => task.bind(binding),
                NodeTask::Milestone => Ok(()),
            }))
            .unwrap_or_else(|payload| {
                // Written to the journal with its message, then refused.
                // Its stack is not reported: let go here rather than kept until the next panic.
                drop(crate::diagnostics::take_panic_stack());
                t3dd_journal::journal!(
                    error,
                    crate::CHANNEL,
                    "the binding of the node `{}` panicked: {}",
                    node.name,
                    t3dd_base::panic_text(payload.as_ref())
                );
                Err(BindError {
                    code: codes::BIND_FAILED,
                })
            });
            if let Err(error) = bound {
                refused = Some((node.name, error));
                break;
            }
        }
        match refused {
            None => Ok(BoundGraph { body: self.body }),
            Some((node, error)) => {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the node `{}` refused its binding ({}): the graph waits for the next service",
                    node,
                    error.code.as_str()
                );
                Err(BindRefused {
                    node,
                    error,
                    graph: self,
                })
            }
        }
    }

    /// The nodes of the graph.
    pub fn node_count(&self) -> u32 {
        self.body.len()
    }
}

impl BoundGraph {
    /// Whether nothing else holds the graph: once out of its slot (`Scheduler::clear_graph`), the
    /// scheduler keeps it until no participant may read it. Dropped then, it gives back at once
    /// what its nodes hold of a world. One atomic read.
    pub fn is_sole_holder(&self) -> bool {
        Arc::strong_count(&self.body) == 1
    }

    /// The nodes of the graph.
    pub fn node_count(&self) -> u32 {
        self.body.len()
    }

    /// Keeps the names of its nodes in the table of names now, off the frame, on the thread that
    /// made the graph: `Scheduler::install_graph` then finds them kept, and neither locks that
    /// table nor allocates for them. A name the table refuses is left to the installation.
    pub fn keep_names(&self) {
        keep_names(&self.body);
    }
}

/// What each node reaches, as bits over the nodes: a row is made only for a node that has
/// successors, so that a graph of independent nodes costs nothing here.
struct Reach {
    words: usize,
    rows: Vec<Option<Box<[u64]>>>,
}

impl Reach {
    fn new(count: usize) -> Self {
        Self {
            words: count.div_ceil(WORD_BITS).max(1),
            rows: (0..count).map(|_| None).collect(),
        }
    }

    /// The row of `at`, empty for a node that reaches nothing.
    fn row(&self, at: usize) -> &[u64] {
        self.rows.get(at).and_then(Option::as_deref).unwrap_or(&[])
    }

    /// Row `into` gets row `from` and the bit `from` itself.
    fn absorb(&mut self, into: usize, from: usize) {
        let words = self.words;
        // Row `from` lent out for the time of the union, then put back: no copy per edge.
        let source = self.rows.get_mut(from).and_then(Option::take);
        if let Some(slot) = self.rows.get_mut(into) {
            let row = slot.get_or_insert_with(|| vec![0; words].into_boxed_slice());
            for (target, value) in row.iter_mut().zip(source.as_deref().unwrap_or(&[])) {
                *target |= value;
            }
            let (word, bit) = bit_place(from);
            if let Some(word) = row.get_mut(word) {
                *word |= bit;
            }
        }
        if let Some(slot) = self.rows.get_mut(from) {
            *slot = source;
        }
    }

    /// The bits of row `at`, in increasing order.
    fn each(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        Ones::over(self.row(at))
    }
}

/// Whether node `node` is an exclusive one.
fn is_exclusive(node: &NodeSpec) -> bool {
    matches!(node.kind, NodeKind::Exclusive(_))
}

/// The writer of a key since the last barrier, and its readers since that writer.
#[derive(Default)]
struct KeyUse {
    writer: Option<usize>,
    readers: Vec<usize>,
}

/// The edges, by place of declaration (§3.7, point 1): an exclusive node is a barrier — after
/// every node since the barrier before it, before every node until the next one; two
/// conflicting nodes run in their order of declaration, through the last writer of each key
/// and its readers since (the same order as every pair of conflicting nodes, in far fewer
/// edges); then the constraints of order.
fn edges_of(nodes: &[NodeSpec]) -> Result<Vec<Vec<usize>>, GraphError> {
    let count = nodes.len();
    let mut edges: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut barrier: Option<usize> = None;
    let mut since: Vec<usize> = Vec::new();
    let mut keys: FastMap<u32, KeyUse> = FastMap::default();
    for (at, node) in nodes.iter().enumerate() {
        if is_exclusive(node) {
            for &earlier in &since {
                edges[earlier].push(at);
            }
            if let Some(before) = barrier {
                edges[before].push(at);
            }
            since.clear();
            keys.clear();
            barrier = Some(at);
            continue;
        }
        if let Some(before) = barrier {
            edges[before].push(at);
        }
        since.push(at);
        for key in node.access.reads() {
            let used = keys.entry(key.0).or_default();
            if let Some(writer) = used.writer {
                edges[writer].push(at);
            }
            used.readers.push(at);
        }
        for key in node.access.writes() {
            let used = keys.entry(key.0).or_default();
            if let Some(writer) = used.writer
                && writer != at
            {
                edges[writer].push(at);
            }
            for &reader in &used.readers {
                if reader != at {
                    edges[reader].push(at);
                }
            }
            used.readers.clear();
            used.writer = Some(at);
        }
    }
    for (at, node) in nodes.iter().enumerate() {
        for constraint in &node.order {
            let (from, to) = match *constraint {
                OrderConstraint::After(other) => (other, at),
                OrderConstraint::Before(other) => (at, other),
            };
            if from >= count || to >= count {
                return Err(GraphError::UnknownNode { node: node.name });
            }
            if from == to {
                return Err(GraphError::Cycle { node: node.name });
            }
            edges[from].push(to);
        }
    }
    for next in &mut edges {
        next.sort_unstable();
        next.dedup();
    }
    Ok(edges)
}

/// Time 1 (§3.7): the same spec always gives the same graph. Off the frame: it allocates.
pub(crate) fn compile(spec: GraphSpec) -> Result<CompiledGraph, GraphError> {
    let GraphSpec { name, nodes } = spec;
    let count = nodes.len();
    if count > MOST_NODES as usize {
        return Err(GraphError::TooLarge);
    }
    for node in &nodes {
        if node.gpu_variant.is_some() && node.determinism == Determinism::Required {
            return Err(GraphError::GpuVariantOnDeterministicNode { node: node.name });
        }
        // A milestone ends by its signal: one whose module is absent would end on the spot and
        // release its successors without it.
        if node.presence.is_some() && matches!(node.kind, NodeKind::Milestone) {
            return Err(GraphError::MilestoneWithPresence { node: node.name });
        }
    }
    let edges = edges_of(&nodes)?;
    // The order of the ranks: each node after those it follows, its ties broken by the order
    // of declaration; a cycle refused, named by one of its nodes.
    let order = stable_order(&edges).map_err(|OnCycle { node }| GraphError::Cycle {
        node: nodes.get(node).map_or("", |node| node.name),
    })?;
    let mut rank = vec![0_usize; count];
    for (position, &node) in order.iter().enumerate() {
        rank[node] = position;
    }
    // What each node reaches, in reverse topological order; then the edges no other path
    // gives (the transitive reduction).
    let mut reach = Reach::new(count);
    let mut kept: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut through = vec![0_u64; reach.words];
    for &node in order.iter().rev() {
        let direct = &edges[node];
        if direct.is_empty() {
            continue;
        }
        for &next in direct {
            reach.absorb(node, next);
        }
        through.fill(0);
        for &next in direct {
            for (word, value) in reach.row(next).iter().enumerate() {
                if let Some(slot) = through.get_mut(word) {
                    *slot |= value;
                }
            }
        }
        kept[node] = direct
            .iter()
            .copied()
            .filter(|&next| {
                let (word, bit) = bit_place(next);
                through.get(word).is_none_or(|word| word & bit == 0)
            })
            .collect();
    }
    check_bands(&nodes, &reach)?;
    Ok(CompiledGraph {
        body: Arc::new(build(name, nodes, &order, &rank, &kept)),
    })
}

/// A node of a band of a frame never depends on a node of service or background.
fn check_bands(nodes: &[NodeSpec], reach: &Reach) -> Result<(), GraphError> {
    for (at, node) in nodes.iter().enumerate() {
        if node.band.is_frame() {
            continue;
        }
        if let Some(after) = reach.each(at).find(|next| nodes[*next].band.is_frame()) {
            return Err(GraphError::BandInversion {
                node: nodes[after].name,
                depends_on: node.name,
            });
        }
    }
    Ok(())
}

/// The body, in the order of the ranks.
fn build(
    name: &'static str,
    nodes: Vec<NodeSpec>,
    order: &[usize],
    rank: &[usize],
    kept: &[Vec<usize>],
) -> GraphBody {
    let count = nodes.len();
    let mut preds = vec![0_u32; count];
    for successors in kept {
        for &next in successors {
            preds[next] += 1;
        }
    }
    let roots: Vec<usize> = (0..count).filter(|node| preds[*node] == 0).collect();
    for &root in &roots {
        preds[root] = 1;
    }
    let mut by_declaration: Vec<Option<NodeSpec>> = nodes.into_iter().map(Some).collect();
    let mut bodies = Vec::with_capacity(count);
    let mut succ_start = Vec::with_capacity(count + SUCCESSOR_STARTS_BEYOND);
    let mut succs = Vec::new();
    let mut bound: Vec<(usize, Band, u32)> = Vec::new();
    let as_rank = |node: usize| t3dd_base::saturated_u32(rank[node]);
    for &node in order {
        let Some(spec) = by_declaration.get_mut(node).and_then(Option::take) else {
            continue;
        };
        succ_start.push(t3dd_base::saturated_u32(succs.len()));
        let mut next: Vec<u32> = kept[node].iter().map(|next| as_rank(*next)).collect();
        next.sort_unstable();
        succs.extend(next);
        let affinity = spec.affinity;
        if let Some(place) = affinity.map(|id| id.place) {
            match bound
                .iter_mut()
                .find(|(at, band, _)| *at == place && *band == spec.band)
            {
                Some(entry) => entry.2 += 1,
                None => bound.push((place, spec.band, 1)),
            }
        }
        bodies.push(NodeBody {
            name: spec.name,
            module: spec.module,
            band: spec.band,
            affinity,
            access: spec.access,
            task: match spec.kind {
                NodeKind::Parallel(task) => NodeTask::Parallel(task),
                NodeKind::Exclusive(task) => NodeTask::Exclusive(task),
                NodeKind::Milestone => NodeTask::Milestone,
            },
            presence: spec.presence,
            origin: spec.origin,
            determinism: spec.determinism,
            gpu_variant: spec.gpu_variant,
            preds: preds[node],
        });
    }
    // The virtual source: its successors are the roots.
    succ_start.push(t3dd_base::saturated_u32(succs.len()));
    let mut root_ranks: Vec<u32> = roots.iter().map(|root| as_rank(*root)).collect();
    root_ranks.sort_unstable();
    succs.extend(root_ranks);
    succ_start.push(t3dd_base::saturated_u32(succs.len()));
    let sinks: Vec<usize> = (0..count).filter(|node| kept[*node].is_empty()).collect();
    let final_node = match sinks[..] {
        [sink]
            if matches!(
                bodies.get(rank[sink]).map(|body| &body.task),
                Some(NodeTask::Exclusive(_))
            ) =>
        {
            Some(as_rank(sink))
        }
        _ => None,
    };
    GraphBody::new(name, bodies, succ_start, succs, final_node, bound)
}

#[cfg(test)]
mod tests {
    use super::compile;
    use crate::graph::spec::{GraphSpec, NodeKind, NodeSpec};
    use crate::job::panic_tests::stack_left_by;
    use crate::test_support::BindPanics;

    /// A binding that panics on a thread that captures the stacks of its panics, as the
    /// threads of the scheduler do, refuses its graph and lets the stack of its panic go.
    #[test]
    fn a_panicking_binding_lets_its_stack_go() {
        let Ok(compiled) = compile(GraphSpec::new(
            "test",
            vec![NodeSpec::new(
                "binds",
                t3dd_base::test_support::TEST_MODULE,
                NodeKind::Parallel(Box::new(BindPanics)),
            )],
        )) else {
            panic!("not compiled");
        };
        let (refused, left) = stack_left_by(|| compiled.bind(&mut ()));
        match refused {
            Err(refused) => {
                assert_eq!(refused.node, "binds");
                assert_eq!(refused.error.code, crate::graph::codes::BIND_FAILED);
            }
            Ok(_) => panic!("a binding that panicked was accepted"),
        }
        assert!(
            left.is_none(),
            "the stack of a binding that panicked outlives it"
        );
    }
}

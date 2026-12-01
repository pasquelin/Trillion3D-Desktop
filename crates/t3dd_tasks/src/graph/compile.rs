//! Time 1 and time 2 of a graph (§3.7): compiled off the frame, without the world — edges from
//! the accesses, the barriers and the constraints, a cycle or a band inversion refused, a
//! GPU version refused on a node whose determinism is required, the transitive reduction,
//! the ranks, flat arrays — then bound in the lot of service, each node taking once what it
//! reaches. The body is put under its shared ownership here, at compile time: the binding
//! reaches the nodes by `Arc::get_mut`, the installation only moves it.

use core::any::Any;
use core::panic::AssertUnwindSafe;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

use super::body::{GraphBody, NodeBody, NodeTask};
use super::error::{GraphError, codes};
use super::spec::{BindError, Determinism, GraphSpec, NodeKind, NodeSpec, OrderConstraint};
use crate::queue::Band;

/// Fixed (structure): the most nodes of a graph: what the bits of node of a reference of a
/// task hold, less the place of the virtual source of the roots (§9, constant of structure).
pub const MOST_NODES: u32 = (1 << crate::queue::NODE_BITS) - 2;

/// Fixed (structure): the bits of a word of the sets of reach, one per node.
const WORD_BITS: usize = u64::BITS as usize;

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
    /// The graph, unchanged but for the nodes bound before the refusal.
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
            // A panic in a binding refuses the graph, which comes back (amendment 14 point 2).
            let bound = std::panic::catch_unwind(AssertUnwindSafe(|| match &mut node.task {
                NodeTask::Parallel(task) => task.bind(binding),
                NodeTask::Exclusive(task) => task.bind(binding),
                NodeTask::Milestone => Ok(()),
            }))
            .unwrap_or_else(|payload| {
                // Written to the journal with its message, then refused (amendment 16 point 9).
                // Its stack is not reported: let go here rather than kept until the next panic.
                drop(crate::diagnostics::take_panic_stack());
                t3dd_journal::journal!(
                    error,
                    "task",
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
                    "task",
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
    /// The nodes of the graph.
    pub fn node_count(&self) -> u32 {
        self.body.len()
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
            if let Some(word) = row.get_mut(from / WORD_BITS) {
                *word |= 1 << (from % WORD_BITS);
            }
        }
        if let Some(slot) = self.rows.get_mut(from) {
            *slot = source;
        }
    }

    /// The bits of row `at`, in increasing order.
    fn each(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        self.row(at).iter().enumerate().flat_map(|(word, bits)| {
            let mut bits = *bits;
            core::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                Some(word * WORD_BITS + bit)
            })
        })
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
    let mut keys: std::collections::HashMap<u32, KeyUse> = std::collections::HashMap::new();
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
    }
    let edges = edges_of(&nodes)?;
    let order = topological_order(&nodes, &edges)?;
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
            .filter(|next| {
                through
                    .get(next / WORD_BITS)
                    .is_none_or(|word| word & (1 << (next % WORD_BITS)) == 0)
            })
            .collect();
    }
    check_bands(&nodes, &reach)?;
    Ok(CompiledGraph {
        body: Arc::new(build(name, nodes, &order, &rank, &kept)),
    })
}

/// The order of the ranks: topological, its ties broken by the order of declaration. A cycle
/// is named by one of its nodes: from a node left, the walk up its predecessors left comes
/// back to a node already seen, which is on a cycle.
fn topological_order(nodes: &[NodeSpec], edges: &[Vec<usize>]) -> Result<Vec<usize>, GraphError> {
    let count = nodes.len();
    let mut indegree = vec![0_u32; count];
    for next in edges.iter().flatten() {
        if let Some(degree) = indegree.get_mut(*next) {
            *degree += 1;
        }
    }
    let mut ready: BinaryHeap<Reverse<usize>> = (0..count)
        .filter(|node| indegree[*node] == 0)
        .map(Reverse)
        .collect();
    let mut order = Vec::with_capacity(count);
    while let Some(Reverse(node)) = ready.pop() {
        order.push(node);
        for &next in &edges[node] {
            if let Some(degree) = indegree.get_mut(next) {
                *degree -= 1;
                if *degree == 0 {
                    ready.push(Reverse(next));
                }
            }
        }
    }
    if order.len() < count {
        // A node left has a predecessor left: one retained per node, in one pass over the
        // edges, then the walk up those links comes back to a node already seen, which is on
        // a cycle — linear in the graph (amendment 16 point 9).
        let left = |node: usize| indegree.get(node).is_some_and(|degree| *degree > 0);
        let mut before = vec![usize::MAX; count];
        for (from, next) in edges.iter().enumerate() {
            if left(from) {
                for &to in next {
                    if let Some(slot) = before.get_mut(to) {
                        *slot = from;
                    }
                }
            }
        }
        let mut seen = vec![false; count];
        let mut at = (0..count).find(|node| left(*node)).unwrap_or(0);
        while let Some(mark) = seen.get_mut(at).filter(|mark| !**mark) {
            *mark = true;
            match before.get(at).copied() {
                Some(from) if from != usize::MAX => at = from,
                _ => break,
            }
        }
        return Err(GraphError::Cycle {
            node: nodes.get(at).map_or("", |node| node.name),
        });
    }
    Ok(order)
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
    let as_rank = |node: usize| u32::try_from(rank[node]).unwrap_or(u32::MAX);
    for &node in order {
        let Some(spec) = by_declaration.get_mut(node).and_then(Option::take) else {
            continue;
        };
        succ_start.push(u32::try_from(succs.len()).unwrap_or(u32::MAX));
        let mut next: Vec<u32> = kept[node].iter().map(|next| as_rank(*next)).collect();
        next.sort_unstable();
        succs.extend(next);
        let affinity = spec.affinity.map(|id| id.participant().0);
        if let Some(place) = affinity {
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
    succ_start.push(u32::try_from(succs.len()).unwrap_or(u32::MAX));
    let mut root_ranks: Vec<u32> = roots.iter().map(|root| as_rank(*root)).collect();
    root_ranks.sort_unstable();
    succs.extend(root_ranks);
    succ_start.push(u32::try_from(succs.len()).unwrap_or(u32::MAX));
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
    use core::any::Any;
    use core::ops::Range;

    use super::compile;
    use crate::graph::spec::{
        BindError, FrameTask, GraphSpec, NodeKind, NodeSpec, PlanInput, TaskFault, WorkPlan,
    };
    use crate::participant::TaskContext;

    /// A node whose binding panics.
    struct BindPanics;

    impl FrameTask for BindPanics {
        fn plan(&self, _: &PlanInput) -> WorkPlan {
            WorkPlan::default()
        }

        fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
            Ok(())
        }

        fn bind(&mut self, _: &mut dyn Any) -> Result<(), BindError> {
            panic!("a binding of the test panics");
        }
    }

    /// A binding that panics on a thread that captures the stacks of its panics, as the
    /// threads of the scheduler do, refuses its graph and lets the stack of its panic go.
    #[test]
    fn a_panicking_binding_lets_its_stack_go() {
        let Ok(compiled) = compile(GraphSpec::new(
            "test",
            vec![NodeSpec::new(
                "binds",
                t3dd_base::ModuleName("test"),
                NodeKind::Parallel(Box::new(BindPanics)),
            )],
        )) else {
            panic!("not compiled");
        };
        crate::diagnostics::install_panic_hook();
        let switch = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(true));
        crate::diagnostics::capture_for_this_thread(Some(&switch));
        let refused = compiled.bind(&mut ());
        let left = crate::diagnostics::take_panic_stack();
        crate::diagnostics::capture_for_this_thread(None);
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

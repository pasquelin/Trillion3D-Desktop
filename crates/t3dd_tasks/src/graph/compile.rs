//! Time 1 and time 2 of a graph (§3.7): compiled off the frame, without the world — edges from
//! the accesses, the barriers and the constraints, a cycle or a band inversion refused, a
//! GPU version refused on a node whose determinism is required, the transitive reduction,
//! the ranks, flat arrays — then bound in the lot of service, each node taking once what it
//! reaches. The body is put under its shared ownership here, at compile time: the binding
//! reaches the nodes by `Arc::get_mut`, the installation only moves it.

use core::any::Any;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

use super::body::{GraphBody, NodeBody, NodeTask};
use super::error::{GraphError, codes};
use super::spec::{BindError, Determinism, GraphSpec, NodeKind, NodeSpec, OrderConstraint};
use crate::queue::Band;

/// The most nodes of a graph: the 16 bits of node of a reference of a task, less the place of
/// the virtual source of the roots.
pub const MOST_NODES: usize = (1 << 16) - 1;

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
            let bound = match &mut node.task {
                NodeTask::Parallel(task) => task.bind(binding),
                NodeTask::Exclusive(task) => task.bind(binding),
                NodeTask::Milestone => Ok(()),
            };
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

/// A square of bits: row `i` is a set of nodes.
struct BitRows {
    words: usize,
    bits: Vec<u64>,
}

impl BitRows {
    fn new(rows: usize) -> Self {
        let words = rows.div_ceil(64).max(1);
        Self {
            words,
            bits: vec![0; words * rows],
        }
    }

    fn row(&self, at: usize) -> &[u64] {
        self.bits
            .get(at * self.words..(at + 1) * self.words)
            .unwrap_or(&[])
    }

    fn set(&mut self, at: usize, bit: usize) {
        if let Some(word) = self.bits.get_mut(at * self.words + bit / 64) {
            *word |= 1 << (bit % 64);
        }
    }

    fn has(&self, at: usize, bit: usize) -> bool {
        self.bits
            .get(at * self.words + bit / 64)
            .is_some_and(|word| word & (1 << (bit % 64)) != 0)
    }

    /// Row `into` gets row `from` and the bit `from` itself.
    fn absorb(&mut self, into: usize, from: usize) {
        for word in 0..self.words {
            let value = self
                .bits
                .get(from * self.words + word)
                .copied()
                .unwrap_or(0);
            if let Some(target) = self.bits.get_mut(into * self.words + word) {
                *target |= value;
            }
        }
        self.set(into, from);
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
                Some(word * 64 + bit)
            })
        })
    }
}

/// Whether node `node` is an exclusive one.
fn is_exclusive(node: &NodeSpec) -> bool {
    matches!(node.kind, NodeKind::Exclusive(_))
}

/// Time 1 (§3.7): the same spec always gives the same graph. Off the frame: it allocates.
pub(crate) fn compile(spec: GraphSpec) -> Result<CompiledGraph, GraphError> {
    let nodes = spec.nodes;
    let count = nodes.len();
    if count > MOST_NODES - 1 {
        return Err(GraphError::TooLarge);
    }
    for node in &nodes {
        if node.gpu_variant.is_some() && node.determinism == Determinism::Required {
            return Err(GraphError::GpuVariantOnDeterministicNode { node: node.name });
        }
    }
    // The edges, by place of declaration: a barrier after every node declared before it and
    // before every node declared after; two conflicting nodes in their order of declaration;
    // the constraints of order.
    let mut edges = BitRows::new(count);
    for later in 0..count {
        for earlier in 0..later {
            let (a, b) = (&nodes[earlier], &nodes[later]);
            if is_exclusive(a) || is_exclusive(b) || a.access.conflicts(&b.access) {
                edges.set(earlier, later);
            }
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
            edges.set(from, to);
        }
    }
    let order = topological_order(&nodes, &edges)?;
    let mut rank = vec![0_usize; count];
    for (position, &node) in order.iter().enumerate() {
        rank[node] = position;
    }
    // What each node reaches, in reverse topological order; then the edges no other path
    // gives (the transitive reduction).
    let mut reach = BitRows::new(count);
    let mut kept: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut direct: Vec<usize> = Vec::new();
    let mut through = vec![0_u64; reach.words];
    for &node in order.iter().rev() {
        direct.clear();
        direct.extend(edges.each(node));
        for &next in &direct {
            reach.absorb(node, next);
        }
        through.fill(0);
        for &next in &direct {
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
                    .get(next / 64)
                    .is_none_or(|word| word & (1 << (next % 64)) == 0)
            })
            .collect();
    }
    check_exclusive_order(&nodes, &reach)?;
    check_bands(&nodes, &reach)?;
    Ok(CompiledGraph {
        body: Arc::new(build(nodes, &order, &rank, &kept)),
    })
}

/// The order of the ranks: topological, its ties broken by the order of declaration.
fn topological_order(nodes: &[NodeSpec], edges: &BitRows) -> Result<Vec<usize>, GraphError> {
    let count = nodes.len();
    let mut indegree = vec![0_u32; count];
    for node in 0..count {
        for next in edges.each(node) {
            if let Some(degree) = indegree.get_mut(next) {
                *degree += 1;
            }
        }
    }
    let mut ready: BinaryHeap<Reverse<usize>> = (0..count)
        .filter(|node| indegree[*node] == 0)
        .map(Reverse)
        .collect();
    let mut order = Vec::with_capacity(count);
    while let Some(Reverse(node)) = ready.pop() {
        order.push(node);
        for next in edges.each(node) {
            if let Some(degree) = indegree.get_mut(next) {
                *degree -= 1;
                if *degree == 0 {
                    ready.push(Reverse(next));
                }
            }
        }
    }
    if order.len() < count {
        let on_cycle = (0..count).find(|node| indegree[*node] > 0).unwrap_or(0);
        return Err(GraphError::Cycle {
            node: nodes.get(on_cycle).map_or("", |node| node.name),
        });
    }
    Ok(order)
}

/// Two exclusive nodes are never concurrent.
fn check_exclusive_order(nodes: &[NodeSpec], reach: &BitRows) -> Result<(), GraphError> {
    let exclusive: Vec<usize> = (0..nodes.len())
        .filter(|at| is_exclusive(&nodes[*at]))
        .collect();
    for (at, &first) in exclusive.iter().enumerate() {
        for &second in &exclusive[at + 1..] {
            if !reach.has(first, second) && !reach.has(second, first) {
                return Err(GraphError::ExclusiveUnordered {
                    first: nodes[first].name,
                    second: nodes[second].name,
                });
            }
        }
    }
    Ok(())
}

/// A node of a band of a frame never depends on a node of service or background.
fn check_bands(nodes: &[NodeSpec], reach: &BitRows) -> Result<(), GraphError> {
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
fn build(nodes: Vec<NodeSpec>, order: &[usize], rank: &[usize], kept: &[Vec<usize>]) -> GraphBody {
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
    let mut succ_start = Vec::with_capacity(count + 2);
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
    GraphBody::new(bodies, succ_start, succs, final_node, bound)
}

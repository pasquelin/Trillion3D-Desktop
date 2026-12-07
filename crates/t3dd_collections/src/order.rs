//! The stable order of a graph of indices: each node after the nodes that lead to it, ties
//! broken by the smallest place first, so that the same graph always gives the same order;
//! a cycle refused and named by one of its nodes. The one writing of that order in the engine,
//! for the graphs of the scheduler and of the steps. Off the frame: it allocates.

use core::cmp::Reverse;
use std::collections::BinaryHeap;

/// A graph refused: `node` is on a cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnCycle {
    /// A node on the cycle.
    pub node: usize,
}

/// The order of the nodes `0..successors.len()`, where `successors[i]` holds the nodes that
/// come after `i`: each node after all those that lead to it, ties broken by the smallest
/// place first (an edge written twice counts twice, and is met twice; an edge to a node past
/// the graph is not one). The nodes ready wait in a file, smallest place first: each step
/// takes the smallest node whose predecessors are all placed, as a walk of every node would,
/// at the cost of the file and of one count per edge.
///
/// A cycle is named by one of its nodes: a predecessor not placed is kept for each node not
/// placed, in one pass over the edges; the walk up those links from the first node not placed
/// comes back to a node it met, which is on a cycle. Linear in the graph.
pub fn stable_order(successors: &[Vec<usize>]) -> Result<Vec<usize>, OnCycle> {
    let count = successors.len();
    let mut waiting = vec![0_usize; count];
    for &next in successors.iter().flatten() {
        if let Some(count) = waiting.get_mut(next) {
            *count += 1;
        }
    }
    let mut ready: BinaryHeap<Reverse<usize>> = (0..count)
        .filter(|&node| waiting[node] == 0)
        .map(Reverse)
        .collect();
    let mut order = Vec::with_capacity(count);
    while let Some(Reverse(node)) = ready.pop() {
        order.push(node);
        for &next in &successors[node] {
            if let Some(left) = waiting.get_mut(next) {
                *left -= 1;
                if *left == 0 {
                    ready.push(Reverse(next));
                }
            }
        }
    }
    if order.len() == count {
        return Ok(order);
    }
    // A node not placed still waits for a predecessor not placed.
    let unplaced = |node: usize| waiting.get(node).is_some_and(|left| *left > 0);
    let mut predecessor = vec![None; count];
    for (from, next) in successors.iter().enumerate() {
        if unplaced(from) {
            for &to in next {
                if let Some(slot) = predecessor.get_mut(to) {
                    *slot = Some(from);
                }
            }
        }
    }
    let mut met = vec![false; count];
    let mut node = (0..count).find(|&node| unplaced(node)).unwrap_or(0);
    while let Some(mark) = met.get_mut(node).filter(|mark| !**mark) {
        *mark = true;
        match predecessor.get(node).copied().flatten() {
            Some(from) => node = from,
            None => break,
        }
    }
    Err(OnCycle { node })
}

/// The edges of `edges` turned around: `reversed[j]` holds every `i` whose `edges[i]` holds
/// `j`, in the order of `i`; an edge written twice is kept twice, an edge to a node past the
/// graph is left out. The predecessors of a graph given by its successors, or the successors of
/// one given by its predecessors, in one pass. Off the frame: it allocates.
pub fn reversed(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut turned = vec![Vec::new(); edges.len()];
    for (from, to) in edges.iter().enumerate() {
        for &node in to {
            if let Some(then) = turned.get_mut(node) {
                then.push(from);
            }
        }
    }
    turned
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `node` leads back to itself.
    fn on_a_cycle(successors: &[Vec<usize>], node: usize) -> bool {
        let mut met = vec![false; successors.len()];
        let mut stack = successors[node].clone();
        while let Some(at) = stack.pop() {
            if at == node {
                return true;
            }
            if !met[at] {
                met[at] = true;
                stack.extend(&successors[at]);
            }
        }
        false
    }

    #[test]
    fn reversed_turns_every_edge_around() {
        // 0 -> 1 twice, 0 -> 2, 2 -> 1, and an edge past the graph, left out.
        let edges = [vec![1, 2, 1], vec![], vec![1, 7]];
        assert_eq!(reversed(&edges), vec![vec![], vec![0, 0, 2], vec![0]]);
        assert_eq!(
            reversed(&reversed(&[vec![1], vec![0]])),
            vec![vec![1], vec![0]]
        );
        assert!(reversed(&[]).is_empty());
    }

    #[test]
    fn stable_order_breaks_ties_by_place() {
        // No edge: the places in order.
        assert_eq!(stable_order(&[vec![], vec![], vec![]]), Ok(vec![0, 1, 2]));
        // 3 before 0, 2 before 1: of the nodes ready, the smallest first, each time.
        let successors = [vec![], vec![], vec![1], vec![0]];
        assert_eq!(stable_order(&successors), Ok(vec![2, 1, 3, 0]));
        // An edge written twice is met twice; an edge past the graph is none.
        let twice = [vec![], vec![0, 0, 9]];
        assert_eq!(stable_order(&twice), Ok(vec![1, 0]));
        assert_eq!(stable_order(&[]), Ok(vec![]));
    }

    #[test]
    fn stable_order_names_a_node_on_the_cycle() {
        // 0 leads to the cycle 1 -> 2 -> 3 -> 1; 4 hangs after it. Node 0 is placed: the
        // walk starts from a node not placed, and ends on the cycle, never on 0 or 4.
        let successors = [vec![1], vec![2], vec![3], vec![1, 4], vec![]];
        let Err(OnCycle { node }) = stable_order(&successors) else {
            panic!("the cycle is refused");
        };
        assert!(on_a_cycle(&successors, node), "{node}");
        // Node 0 waits for the cycle 1 -> 2 -> 1 without being on it, the first node not
        // placed: the walk starts from it and still ends on the cycle.
        let after = [vec![], vec![2], vec![1, 0]];
        let Err(OnCycle { node }) = stable_order(&after) else {
            panic!("the cycle is refused");
        };
        assert!(on_a_cycle(&after, node), "{node}");
        // A node before itself.
        assert_eq!(stable_order(&[vec![0]]), Err(OnCycle { node: 0 }));
    }

    /// The order of the items by the plainest rule, written apart from `stable_order`: at each
    /// step, a walk of every item takes the smallest one not placed whose items before are all
    /// placed; the items placed when none is left to take. What `stable_order` is compared with.
    fn reference_order(before: &[Vec<usize>]) -> Result<Vec<usize>, Vec<bool>> {
        let count = before.len();
        let mut placed = vec![false; count];
        let mut order = Vec::with_capacity(count);
        while order.len() < count {
            let next = (0..count).find(|&candidate| {
                !placed[candidate] && before[candidate].iter().all(|&first| placed[first])
            });
            let Some(next) = next else {
                return Err(placed);
            };
            placed[next] = true;
            order.push(next);
        }
        Ok(order)
    }

    /// A generator of numbers, the same on every machine.
    struct Draw(u64);

    impl Draw {
        /// A number below `bound`.
        fn below(&mut self, bound: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(self.0 >> 33).unwrap_or(0) % bound.max(1)
        }
    }

    /// The order `stable_order` gives, through its file of the items ready, is the order of the
    /// plainest rule, on graphs drawn with and without a cycle, the first of a thousand items;
    /// on a graph with a cycle, the item it names is on the cycle.
    #[test]
    fn stable_order_matches_the_reference_and_names_an_item_on_the_cycle() {
        let mut draw = Draw(0x5e7);
        for graph in 0..400 {
            let count = if graph == 0 { 1_000 } else { draw.below(80) };
            // Half of the graphs without a cycle: each item after items of an order drawn once.
            let acyclic = graph % 2 == 0;
            let mut rank: Vec<usize> = (0..count).collect();
            for at in (1..count).rev() {
                rank.swap(at, draw.below(at + 1));
            }
            let before: Vec<Vec<usize>> = (0..count)
                .map(|item| {
                    let edges = draw.below(4);
                    (0..edges)
                        .filter_map(|_| {
                            let first = draw.below(count);
                            (!acyclic || rank[first] < rank[item]).then_some(first)
                        })
                        .collect()
                })
                .collect();
            match (stable_order(&reversed(&before)), reference_order(&before)) {
                (Ok(order), Ok(reference)) => assert_eq!(order, reference, "graph {graph}"),
                // The item named is on a cycle, which the plainest rule never places.
                (Err(stuck), Err(placed)) => {
                    assert!(!placed[stuck.node], "graph {graph}");
                    assert!(on_a_cycle(&reversed(&before), stuck.node), "graph {graph}");
                }
                (order, reference) => panic!("graph {graph}: {order:?} against {reference:?}"),
            }
        }
    }
}

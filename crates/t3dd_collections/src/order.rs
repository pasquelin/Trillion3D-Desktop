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
}

//! Step 6 of the compilation (§3.8, Q-8, Q-13): the order of the passes, a list scheduling over
//! the passes ready (every pass they wait for placed).
//!
//! - `memory`: the pass that lowers the live memory most (frees the most, takes the least), then
//!   the one that asks the fewest cuts at its boundary, then the order of declaration;
//! - `declared`: the order of declaration, the anchors kept.
//!
//! Deterministic: one input, one order. A memory-aware schedule by dynamic programming finds the
//! optimal peak (SERENITY, arXiv 2003.02369, 2020), at a cost exponential in the width of the
//! graph: the greedy list here costs O(P² · U) for P passes and U uses at most, at the compilation
//! only. The peak of the order found is not the least over every order: the bench compares it to
//! exact orders (an integer program, arXiv 2308.13898; certified orders, arXiv 2610.23328) on its
//! graphs (`bench/graphe-rendu`).

use crate::compile::graph::{Graph, ResourceRole};
use crate::compile::memory::Sizes;
use crate::compile::{OrderMode, rank, to_index};
use crate::error::RenderGraphError;

/// The passes alive, in the order of submission.
pub(crate) type Order = Vec<u32>;

/// What a pass placed now changes in the live memory: the bytes it takes (transients it is the
/// first to touch) less the bytes it frees (transients it is the last to touch). `seen` is a
/// scratch list, reused from one call to the next.
fn memory_delta(
    graph: &Graph,
    sizes: &Sizes,
    pass: u32,
    users_left: &[u32],
    live: &[bool],
    seen: &mut Vec<u32>,
) -> i128 {
    seen.clear();
    let mut delta: i128 = 0;
    for used in graph.uses_of(pass) {
        if seen.contains(&used.resource) {
            continue;
        }
        seen.push(used.resource);
        let transient = graph
            .resource(used.resource)
            .is_some_and(|resource| resource.role == ResourceRole::Transient);
        if !transient {
            continue;
        }
        let index = to_index(used.resource);
        let bytes = i128::from(sizes.bytes(used.resource));
        if !live.get(index).copied().unwrap_or(false) {
            delta += bytes;
        }
        if users_left.get(index).copied() == Some(1) {
            delta -= bytes;
        }
    }
    delta
}

/// The cuts a pass placed now asks at its boundary: its uses of a resource whose last user
/// placed meets it with a write on either side.
fn cuts_asked(graph: &Graph, pass: u32, last_writes: &[Option<bool>]) -> u32 {
    let asked = graph
        .uses_of(pass)
        .iter()
        .filter(|used| {
            let index = to_index(used.resource);
            match last_writes.get(index).copied().flatten() {
                Some(wrote) => wrote || used.access.writes,
                None => false,
            }
        })
        .count();
    t3dd_base::noise::saturated_u32(asked)
}

/// The order of the passes alive of `graph`, by `mode`.
///
/// # Errors
///
/// `render_graph.cycle` when the anchors make a cycle with the edges of data.
pub(crate) fn order(
    graph: &Graph,
    sizes: &Sizes,
    mode: OrderMode,
) -> Result<Order, RenderGraphError> {
    let passes = graph.passes.len();
    let alive = |pass: usize| graph.passes.get(pass).is_some_and(|entry| entry.alive);
    let mut waits: Vec<u32> = (0..passes)
        .map(|pass| graph.before.get(pass).map_or(0, |list| rank(list.len())))
        .collect();
    // The passes that wait for each pass: the edges `before` turned around once.
    let mut after: Vec<Vec<u32>> = vec![Vec::new(); passes];
    for (later, list) in graph.before.iter().enumerate() {
        for &earlier in list {
            if let Some(next) = after.get_mut(to_index(earlier)) {
                next.push(rank(later));
            }
        }
    }
    // A scratch list of the resources a pass uses, each once.
    let mut seen: Vec<u32> = Vec::new();
    // The passes alive that use each resource, not placed yet.
    let mut users_left = vec![0u32; graph.resources.len()];
    for (pass, entry) in graph.passes.iter().enumerate() {
        if !entry.alive {
            continue;
        }
        seen.clear();
        for used in graph.uses_of(rank(pass)) {
            if !seen.contains(&used.resource) {
                seen.push(used.resource);
                if let Some(count) = users_left.get_mut(to_index(used.resource)) {
                    *count += 1;
                }
            }
        }
    }
    let mut live = vec![false; graph.resources.len()];
    let mut last_writes: Vec<Option<bool>> = vec![None; graph.resources.len()];
    let mut ready: Vec<u32> = (0..passes)
        .filter(|&pass| alive(pass) && waits.get(pass) == Some(&0))
        .map(rank)
        .collect();
    let total = (0..passes).filter(|&pass| alive(pass)).count();
    let mut order = Vec::with_capacity(total);
    while order.len() < total {
        let chosen = match mode {
            OrderMode::Declared => ready.iter().copied().min(),
            OrderMode::Memory => ready.iter().copied().min_by_key(|&pass| {
                (
                    memory_delta(graph, sizes, pass, &users_left, &live, &mut seen),
                    cuts_asked(graph, pass, &last_writes),
                    pass,
                )
            }),
        };
        let Some(pass) = chosen else {
            // Nothing ready while passes wait: the anchors closed a cycle. A pass alive not placed
            // is one still waiting.
            let stuck = (0..passes)
                .find(|&pass| alive(pass) && waits.get(pass).is_some_and(|&count| count != 0))
                .map_or(crate::UNKNOWN_NAME, |pass| graph.name_of(rank(pass)));
            return Err(RenderGraphError::Cycle { pass: stuck });
        };
        ready.retain(|&other| other != pass);
        order.push(pass);
        let uses = graph.uses_of(pass);
        seen.clear();
        for used in uses {
            if seen.contains(&used.resource) {
                continue;
            }
            seen.push(used.resource);
            let resource = to_index(used.resource);
            if let Some(slot) = last_writes.get_mut(resource) {
                *slot = Some(
                    uses.iter()
                        .any(|other| other.resource == used.resource && other.access.writes),
                );
            }
            let left = users_left.get_mut(resource).map_or(0, |count| {
                *count = count.saturating_sub(1);
                *count
            });
            if let Some(slot) = live.get_mut(resource) {
                *slot = left != 0;
            }
        }
        for &later in after.get(to_index(pass)).map_or(&[][..], Vec::as_slice) {
            let later = to_index(later);
            if let Some(count) = waits.get_mut(later) {
                *count = count.saturating_sub(1);
                if *count == 0 && alive(later) {
                    ready.push(rank(later));
                }
            }
        }
    }
    Ok(order)
}

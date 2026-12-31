//! Step 10 of the compilation (§3.11): the cuts at each boundary of pass, on the side of the pass
//! that waits, computed once for the API of the device. At the image, the recorder poses the list
//! of its boundary: no state is tracked per resource on the path of an image (T-GPU-9).
//!
//! - one `Stages` cut per boundary, the union of the stages and accesses the pass waits for, the
//!   stage that reads said by its use (`precise`), or one cut « everything before everything »
//!   at every boundary, the first one included (`coarse`): which one wins is the measured policy
//!   of the card (*Blade*, arXiv 2607.26506, 2026: a third of the time of the card won on two
//!   discrete cards, 42 % lost on an integrated one). A change of layout rewrites the texture:
//!   it waits for the uses before it as a write would, two reads included;
//! - `Layout` for each range of a texture whose layout changes, under Direct3D 12, Vulkan and a
//!   console only: under Metal and WebGPU none is made (EX-12);
//! - `Alias` at the first pass of each transient placed in the arena of the device, whose bytes
//!   every image in flight of every output shares (§3.10); in an arena per image in flight, which
//!   no other image touches, of each transient whose bytes another of the image shares; naming
//!   the one occupant before it that held all its bytes, or none (« everything before »);
//! - `Discard` at the entry of a texture whose first pass writes it in part and reads nothing of
//!   it, and at the exit of the last pass of a transient texture where the API draws something
//!   from it.
//!
//! The leave of an import, an export or a history: its last pass closes with the cuts towards
//! the use it leaves with, the writes made before it carried.
//!
//! An image may leave passes out (§3.13), and no image tracks a layout: the form is right whichever
//! passes run. For each resource, the passes an image runs or leaves out as one make a run of passes
//! (`Turn`). A run that may be left out gives each range back in the layout it found it in; the pass
//! before it that always runs lays the range out for it beforehand, so that what is given back is
//! what the run reads, and nothing is changed twice. The last pass that always runs closes with the
//! leave, and each run after it closes with it again. A wait goes back past the writes of a pass that
//! may be left out, to the last write that ran for sure.

use t3dd_gpu::{AccessMask, ApiFamily, Layout, StageMask, SubresourceRange};

use crate::compile::graph::{Graph, Interval, ResourceRole};
use crate::compile::memory::{Lives, Placed, Placement, spans};
use crate::compile::order::Order;
use crate::compile::skips::Skips;
use crate::compile::{BOUNDS, CompileInput, CutsMode, rank, to_index};
use crate::declare::{ResourceOrigin, Use, UseAccess};
use crate::error::RenderGraphError;
use crate::policy::ArenaScope;

/// A cut of a compiled form, its resources by their rank in the form: resolved to the handles of
/// the card at the point of service.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum FormCut {
    /// The writes of `before` visible to `after`.
    Stages {
        before: StageMask,
        after: StageMask,
        before_access: AccessMask,
        after_access: AccessMask,
    },
    /// A change of the layout of a range of a texture.
    Layout {
        resource: u32,
        range: SubresourceRange,
        from: Layout,
        to: Layout,
    },
    /// A range of the arena goes from `before` (none: everything before) to `after`.
    Alias { before: Option<u32>, after: u32 },
    /// The content of a texture no longer matters.
    Discard { resource: u32 },
}

/// The cuts of a form by position: those at the entry of each pass, those at its exit.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cuts {
    pub(crate) entry: Vec<Vec<FormCut>>,
    pub(crate) exit: Vec<Vec<FormCut>>,
}

/// Whether the API keeps layouts of images: Direct3D 12, Vulkan and the consoles do; Metal and
/// WebGPU do not, and no cut of layout is made for them (§3.11, EX-12).
pub(crate) const fn has_layouts(api: ApiFamily) -> bool {
    match api {
        ApiFamily::D3d12 | ApiFamily::Vulkan | ApiFamily::Console => true,
        ApiFamily::Metal | ApiFamily::WebGpu => false,
    }
}

/// Whether the API draws something from a discard at the end of a transient: a content dropped
/// under Direct3D 12, an undefined layout under Vulkan, a console alike.
const fn discards_at_exit(api: ApiFamily) -> bool {
    has_layouts(api)
}

/// The layouts of the ranges of one texture: disjoint parts of the levels and layers it has,
/// each with its layout.
#[derive(Clone, Debug)]
pub(crate) struct LayoutMap {
    parts: Vec<(Interval, Layout)>,
    /// The parts being rebuilt by `set`, swapped with `parts`: no list made per change.
    spare: Vec<(Interval, Layout)>,
    /// The levels and layers the texture has: no part ever lies past them.
    real: Interval,
}

impl LayoutMap {
    /// The whole texture of `levels` levels and layers in `layout`.
    pub(crate) fn new(layout: Layout, levels: (u32, u32)) -> Self {
        let real = Interval::real(levels.0, levels.1);
        Self {
            parts: vec![(real, layout)],
            spare: Vec::new(),
            real,
        }
    }

    /// Sets `interval` to `layout`; `taken`, emptied first, receives the parts it took, with
    /// their layout before.
    pub(crate) fn set(
        &mut self,
        interval: Interval,
        layout: Layout,
        taken: &mut Vec<(Interval, Layout)>,
    ) {
        taken.clear();
        let Some(interval) = interval.intersection(self.real) else {
            return;
        };
        self.spare.clear();
        for (part, before) in self.parts.drain(..) {
            let Some(shared) = part.intersection(interval) else {
                self.spare.push((part, before));
                continue;
            };
            taken.push((shared, before));
            // What is left of the part around the interval: below and above its levels, then
            // before and after its layers within its levels.
            let pieces = [
                Interval {
                    mips: [part.mips[0], shared.mips[0]],
                    layers: part.layers,
                },
                Interval {
                    mips: [shared.mips[1], part.mips[1]],
                    layers: part.layers,
                },
                Interval {
                    mips: shared.mips,
                    layers: [part.layers[0], shared.layers[0]],
                },
                Interval {
                    mips: shared.mips,
                    layers: [shared.layers[1], part.layers[1]],
                },
            ];
            self.spare.extend(
                pieces
                    .into_iter()
                    .filter(|piece| {
                        piece.mips[0] < piece.mips[1] && piece.layers[0] < piece.layers[1]
                    })
                    .map(|piece| (piece, before)),
            );
        }
        self.spare.push((interval, layout));
        core::mem::swap(&mut self.parts, &mut self.spare);
    }

    /// The parts that meet `interval`, with their layout.
    pub(crate) fn within(
        &self,
        interval: Interval,
    ) -> impl Iterator<Item = (Interval, Layout)> + '_ {
        self.parts.iter().filter_map(move |(part, layout)| {
            part.intersection(interval).map(|shared| (shared, *layout))
        })
    }
}

/// Fixed (format): the position of what a resource enters the image with, before any pass.
const ENTERING: u32 = u32::MAX;

/// A past access to a resource, as the cuts read it.
#[derive(Clone, Copy, Debug)]
struct Past {
    position: u32,
    interval: Interval,
    access: UseAccess,
    /// Whether its pass changed the layout of the range at its entry: the card rewrote it, and
    /// even a read after it waits.
    relaid: bool,
}

/// The levels and layers of a resource of origin `origin`, for the ranges of its cuts: those of
/// its description; one each for an import, whose description the graph does not hold.
pub(crate) fn origin_levels(origin: &ResourceOrigin) -> (u32, u32) {
    match origin {
        ResourceOrigin::Texture(desc)
        | ResourceOrigin::HistoryCurrent(desc, _)
        | ResourceOrigin::HistoryPrevious(desc, _) => (desc.mips.max(1), desc.layers.max(1)),
        _ => (1, 1),
    }
}

/// How a resource of role `role`, entering by `enter` and leaving by `leave`, enters each
/// image: what touched it last, before the image; `None` for a transient, which nothing touched.
pub(crate) fn entering_access(
    role: ResourceRole,
    enter: Use,
    leave: Option<Use>,
) -> Option<UseAccess> {
    Some(match role {
        // Made outside, by the use it enters with.
        ResourceRole::Imported => UseAccess {
            writes: true,
            ..enter.access()
        },
        // Written at the image before, then read by its leave.
        ResourceRole::HistoryPrevious => UseAccess {
            writes: true,
            ..leave.unwrap_or(enter).access()
        },
        // Read outside by its leave since the image before.
        ResourceRole::Kept | ResourceRole::HistoryCurrent => {
            leave.unwrap_or(Use::Undefined).access()
        }
        ResourceRole::Transient => return None,
    })
}

/// The last uses an image makes of a resource, which the image after waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LastUses {
    /// The stages that read it and that no write of its whole followed.
    read: StageMask,
    /// The stages of its last writes, back to the last one of its whole.
    write: StageMask,
    /// Their accesses.
    write_access: AccessMask,
}

impl LastUses {
    const NONE: Self = Self {
        read: StageMask::NONE,
        write: StageMask::NONE,
        write_access: AccessMask::NONE,
    };

    /// Those of the two layers of a history, together.
    fn with(self, twin: Self) -> Self {
        Self {
            read: self.read.with(twin.read),
            write: self.write.with(twin.write),
            write_access: self.write_access.with(twin.write_access),
        }
    }
}

/// Adds to `access`, how a resource of role `role` and rank `resource` enters each image, the last
/// uses the image before made of it (`last`, by resource): its use outside orders the writes before
/// it, never those uses. The first use of an image waits for the reads and for the writes: a read
/// recorded waited for the writes already, and the wait then costs nothing; but the pass that reads
/// may be skipped at an image, or read another level than the one written. The two layers of a
/// history change places at each image: each waits for the uses of both.
pub(crate) fn after_last_uses(
    access: UseAccess,
    role: ResourceRole,
    resource: u32,
    last: &[LastUses],
) -> UseAccess {
    let of = |resource: u32| last.get(to_index(resource)).copied();
    let twin = match role {
        ResourceRole::HistoryPrevious => resource.checked_add(1),
        ResourceRole::HistoryCurrent => resource.checked_sub(1),
        ResourceRole::Transient | ResourceRole::Kept | ResourceRole::Imported => None,
    };
    let last = of(resource)
        .unwrap_or(LastUses::NONE)
        .with(twin.and_then(of).unwrap_or(LastUses::NONE));
    UseAccess {
        stages: access.stages.with(last.read).with(last.write),
        accesses: access.accesses.with(last.write_access),
        reads: access.reads || !last.read.is_empty(),
        writes: access.writes || !last.write.is_empty(),
        ..access
    }
}

/// The last uses an image makes of each resource, the passes in their order: `passes` gives those of
/// one pass after the other, each with whether its pass runs at every image that touches the
/// resource, and `levels` the levels and layers of a resource. A write of a pass an image may skip
/// hides no use before it.
pub(crate) fn last_uses<'u>(
    resources: usize,
    passes: impl Iterator<Item = impl Iterator<Item = (u32, Interval, &'u UseAccess, bool)> + Clone>,
    levels: impl Fn(u32) -> (u32, u32),
) -> Vec<LastUses> {
    let mut last = vec![LastUses::NONE; resources];
    for uses in passes {
        for (resource, interval, ..) in uses
            .clone()
            .filter(|(_, _, access, always)| access.writes && *always)
        {
            let (mips, layers) = levels(resource);
            if interval.covers(Interval::real(mips, layers))
                && let Some(last) = last.get_mut(to_index(resource))
            {
                *last = LastUses::NONE;
            }
        }
        for (resource, _, access, _) in uses {
            let Some(last) = last.get_mut(to_index(resource)) else {
                continue;
            };
            if access.writes {
                last.write = last.write.with(access.stages);
                last.write_access = last.write_access.with(access.accesses);
            } else {
                last.read = last.read.with(access.stages);
            }
        }
    }
    last
}

/// How the resource `resource` of `graph` enters each image, its use outside alone read.
fn entering(graph: &Graph, resource: u32) -> UseAccess {
    graph
        .resource(resource)
        .and_then(|entry| entering_access(entry.role, entry.enter, entry.leave))
        .unwrap_or_else(|| Use::Undefined.access())
}

/// Sets the range `interval` of the texture `resource`, of `levels` levels and layers, to `to` in
/// `map`, and pushes on `out` a cut of layout for each part that was in another; `taken` is a
/// scratch list.
fn push_layout_cuts(
    map: &mut LayoutMap,
    resource: u32,
    levels: (u32, u32),
    interval: Interval,
    to: Layout,
    taken: &mut Vec<(Interval, Layout)>,
    out: &mut Vec<FormCut>,
) {
    map.set(interval, to, taken);
    out.extend(
        taken
            .iter()
            .filter(|&&(_, from)| from != to)
            .map(|&(part, from)| FormCut::Layout {
                resource,
                range: part.range(levels.0, levels.1),
                from,
                to,
            }),
    );
}

/// Which transients carry a cut of alias at their first pass, by resource, of the placements
/// `slots` in the order of the resources: every one placed in the arena of the device, whose bytes
/// every image in flight of every output of it shares; in an arena per image in flight, which no
/// other image touches, those whose bytes another transient of the image shares.
///
/// Those found by one sort by class and offset, then one sweep that keeps the highest end of
/// the run so far: a range that starts under it meets the range that holds it, both marked;
/// one that starts past it begins a new run (O(T log T) rather than every pair).
pub(crate) fn aliased(
    slots: impl ExactSizeIterator<Item = Option<Placed>>,
    scope: ArenaScope,
) -> Vec<bool> {
    if scope == ArenaScope::Device {
        return slots.map(|slot| slot.is_some()).collect();
    }
    let mut marks = vec![false; slots.len()];
    let mut placed: Vec<(Placed, usize)> = slots
        .enumerate()
        .filter_map(|(resource, slot)| slot.map(|at| (at, resource)))
        .collect();
    placed.sort_unstable_by_key(|&(at, resource)| (at.class, at.offset, resource));
    // The range of the run so far that ends the highest: its end, its resource, its class.
    let mut highest: Option<(u8, u64, usize)> = None;
    for &(at, resource) in &placed {
        match highest {
            Some((class, end, holder)) if class == at.class && at.offset < end => {
                for marked in [holder, resource] {
                    if let Some(mark) = marks.get_mut(marked) {
                        *mark = true;
                    }
                }
                if at.end() > end {
                    highest = Some((at.class, at.end(), resource));
                }
            }
            _ => highest = Some((at.class, at.end(), resource)),
        }
    }
    marks
}

/// The turn a pass takes on a resource among the passes that touch it: its place in a run of passes
/// an image runs or leaves out as one.
#[derive(Clone, Copy, Debug)]
struct Turn {
    /// The position of the pass.
    position: u32,
    /// Whether an image may leave the run out.
    skippable: bool,
    /// Whether it is the first pass of its run.
    begins: bool,
    /// The pass that touches the resource next, if any.
    next: Option<u32>,
    /// Whether it is the last pass of its run.
    ends: bool,
    /// Whether no pass after its run always runs: its run closes with the leave of the resource.
    leaves: bool,
    /// Whether no run before it closed with the leave.
    leaves_first: bool,
    /// Whether a pass of its run, itself or before it, writes the resource.
    wrote: bool,
    /// The stages and the accesses of the uses of the passes after it.
    later: (StageMask, AccessMask),
}

/// The turns of the passes of `order` on each resource of `graph`, in the order of the image.
fn turns(graph: &Graph, skips: &Skips, order: &Order) -> Vec<Vec<Turn>> {
    let mut turns: Vec<Vec<Turn>> = vec![Vec::new(); graph.resources.len()];
    for (position, &pass) in order.iter().enumerate() {
        let here = rank(position);
        for used in graph.uses_of(pass) {
            let Some(list) = turns.get_mut(to_index(used.resource)) else {
                continue;
            };
            if let Some(turn) = list.last_mut().filter(|turn| turn.position == here) {
                turn.wrote |= used.access.writes;
                continue;
            }
            let mut turn = Turn {
                position: here,
                skippable: skips.may_skip(pass, Some(used.resource)),
                begins: true,
                next: None,
                ends: true,
                leaves: true,
                leaves_first: true,
                wrote: used.access.writes,
                later: (StageMask::NONE, AccessMask::NONE),
            };
            if let Some(before) = list.last_mut() {
                before.next = Some(pass);
                let together = order
                    .get(to_index(before.position))
                    .is_some_and(|&before| skips.together(before, pass, used.resource));
                before.ends = !together;
                turn.begins = !together;
                // A run left out at some images follows another: what always runs before it, or a
                // run like it, closed with the leave already.
                turn.leaves_first = if together {
                    before.leaves_first
                } else {
                    !turn.skippable
                };
                turn.wrote |= together && before.wrote;
            }
            list.push(turn);
        }
    }
    for (resource, list) in turns.iter_mut().enumerate() {
        let (mut leaves, mut later) = (true, (StageMask::NONE, AccessMask::NONE));
        for turn in list.iter_mut().rev() {
            (turn.leaves, turn.later) = (leaves, later);
            leaves &= turn.skippable;
            let pass = order.get(to_index(turn.position)).copied();
            let uses = pass.map_or(&[][..], |pass| graph.uses_of(pass)).iter();
            later = uses
                .filter(|used| to_index(used.resource) == resource)
                .fold(later, |(stages, accesses), used| {
                    (
                        stages.with(used.access.stages),
                        accesses.with(used.access.accesses),
                    )
                });
        }
    }
    turns
}

/// The turn the pass at `position` takes on `resource`.
fn turn_of(turns: &[Vec<Turn>], resource: u32, position: u32) -> Option<Turn> {
    let list = turns.get(to_index(resource))?;
    let at = list
        .binary_search_by_key(&position, |turn| turn.position)
        .ok()?;
    list.get(at).copied()
}

/// Whether the pass `pass`, which uses `interval` of the texture `resource` by `access`, finds
/// nothing there at some image: a transient or an import that enters without content, written there
/// before only by passes an image may leave out while this one runs. The change of its layout then
/// leaves from an undefined one, whatever the image.
///
/// # Errors
///
/// `render_graph.optional_reaches_output` when the pass needs what they write.
fn enters_unwritten(
    graph: &Graph,
    skips: &Skips,
    order: &Order,
    pasts: &[Past],
    (pass, resource, interval, access): (u32, u32, Interval, UseAccess),
) -> Result<bool, RenderGraphError> {
    let empty = graph.resource(resource).is_some_and(|entry| {
        entry.origin.is_texture()
            && match entry.role {
                ResourceRole::Transient => true,
                ResourceRole::Imported => entry.enter == Use::Undefined,
                _ => false,
            }
    });
    if !empty {
        return Ok(false);
    }
    let written = pasts
        .iter()
        .filter(|past| past.access.writes && past.interval.overlaps(interval));
    let mut last = None;
    for &writer in written.filter_map(|past| order.get(to_index(past.position))) {
        if writer == pass || skips.runs_with(graph, writer, pass, resource) {
            return Ok(false);
        }
        last = Some(writer);
    }
    match last {
        Some(writer) if access.reads || !access.whole => {
            Err(RenderGraphError::OptionalReachesOutput {
                pass: graph.name_of(writer),
                resource: graph.resource_name(resource),
            })
        }
        last => Ok(last.is_some()),
    }
}

/// The layouts a run of passes that ends leaves the ranges of a texture in: `found` those the run
/// found when an image may leave it out, `leave` that of the use outside when the run closes with it,
/// `next` the ranges the pass after it uses and their layouts. A range found is given back as it
/// was; what held nothing before, and what a run that always runs leaves, goes to the leave, else to
/// what the next pass needs.
fn settled(
    found: Option<&LayoutMap>,
    leave: Option<Layout>,
    next: impl Iterator<Item = (Interval, Layout)>,
) -> Vec<(Interval, Layout)> {
    let mut settled = Vec::new();
    match leave {
        Some(leave) => settled.push((Interval::WHOLE, leave)),
        None => settled.extend(next),
    }
    if let Some(found) = found {
        settled.extend(
            found
                .within(Interval::WHOLE)
                .filter(|&(_, layout)| layout != Layout::Undefined),
        );
    }
    settled
}

/// Step 10: the cuts of `graph` in `order`, its transients placed by `placement`, under `input`.
///
/// # Errors
///
/// `render_graph.alias_without_cut` should a first occupant be left without its cut of alias: a
/// fault of the compilation itself, refused rather than run; `render_graph.optional_reaches_output`
/// for an import no layout keeps right when passes an image may leave out are not run: one that
/// enters without content and is drawn over, one that leaves in another layout than it entered.
pub(crate) fn cuts(
    graph: &Graph,
    order: &Order,
    skips: &Skips,
    placement: &Placement,
    input: &CompileInput,
) -> Result<Cuts, RenderGraphError> {
    let layouts = has_layouts(input.api);
    let mut cuts = Cuts {
        entry: vec![Vec::new(); order.len()],
        exit: vec![Vec::new(); order.len()],
    };
    let resources = graph.resources.len();
    let mut pasts: Vec<Vec<Past>> = Vec::with_capacity(resources);
    let mut maps: Vec<Option<LayoutMap>> = Vec::with_capacity(resources);
    let mut levels: Vec<(u32, u32)> = Vec::with_capacity(resources);
    let last = last_uses(
        resources,
        order.iter().map(|&pass| {
            let uses = graph.uses_of(pass).iter();
            uses.map(move |used| {
                let always = !skips.may_skip(pass, Some(used.resource));
                (used.resource, used.interval, &used.access, always)
            })
        }),
        |resource| {
            graph
                .resource(resource)
                .map_or((1, 1), |entry| origin_levels(&entry.origin))
        },
    );
    for (resource, entry) in graph.resources.iter().enumerate() {
        let access = entering(graph, rank(resource));
        let access = if entry.role == ResourceRole::Transient {
            access
        } else {
            after_last_uses(access, entry.role, rank(resource), &last)
        };
        pasts.push(if access.writes || access.reads {
            vec![Past {
                position: ENTERING,
                interval: Interval::WHOLE,
                access,
                relaid: false,
            }]
        } else {
            Vec::new()
        });
        let level = origin_levels(&entry.origin);
        maps.push(
            (layouts && entry.origin.is_texture()).then(|| LayoutMap::new(access.layout, level)),
        );
        levels.push(level);
    }
    // The first and the last position of every resource, once: what the cuts of alias and of
    // discard read at each use; the turns, what those of leave read.
    let spans = spans(graph, order, |_| true);
    let aliased = aliased(placement.slots.iter().copied(), input.arena);
    let span_of = |resource: u32| spans.get(to_index(resource)).copied().flatten();
    let placed = |resource: u32| placement.slots.get(to_index(resource)).copied().flatten();
    let turns = turns(graph, skips, order);
    // The layouts of each texture as the run of passes under way found them, when an image may
    // leave it out.
    let mut found: Vec<Option<LayoutMap>> = vec![None; resources];
    // Whether the pass at the position `past` ran at every image that runs `pass`.
    let ran = |past: u32, pass: u32, resource: u32| {
        past == ENTERING
            || order
                .get(to_index(past))
                .is_some_and(|&past| skips.runs_with(graph, past, pass, resource))
    };
    let mut relaid: Vec<bool> = Vec::new();
    let mut entry: Vec<FormCut> = Vec::new();
    let mut exit: Vec<FormCut> = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    let mut taken: Vec<(Interval, Layout)> = Vec::new();
    for (position, &pass) in order.iter().enumerate() {
        let here = rank(position);
        let mut stages = [StageMask::NONE; BOUNDS];
        let mut accesses = [AccessMask::NONE; BOUNDS];
        entry.clear();
        seen.clear();
        relaid.clear();
        let uses = graph.uses_of(pass);
        for used in uses {
            let index = to_index(used.resource);
            // The first pass of a transient, at every image or when those before are left out: its
            // range of the arena changes of occupant, and a texture it writes in part and does not
            // read is discarded first.
            let before = pasts.get(index).map_or(&[][..], Vec::as_slice);
            if placed(used.resource).is_some()
                && !seen.contains(&used.resource)
                && !before
                    .iter()
                    .any(|past| ran(past.position, pass, used.resource))
            {
                seen.push(used.resource);
                if aliased.get(index).copied().unwrap_or(false) {
                    entry.push(FormCut::Alias {
                        // In the arena of the device, other images and outputs held the bytes
                        // too: « everything before », never one occupant of the image.
                        before: (input.arena == ArenaScope::Image)
                            .then(|| occupant_before(&spans, placement, used.resource, here))
                            .flatten(),
                        after: used.resource,
                    });
                }
                let first_uses = uses.iter().filter(|other| other.resource == used.resource);
                let whole = first_uses.clone().any(|other| other.access.whole);
                let reads = first_uses.clone().any(|other| other.access.reads);
                let texture = graph
                    .resource(used.resource)
                    .is_some_and(|resource| resource.origin.is_texture());
                if texture && !whole && !reads {
                    entry.push(FormCut::Discard {
                        resource: used.resource,
                    });
                }
            }
            let map = maps.get(index).and_then(Option::as_ref);
            if turn_of(&turns, used.resource, here)
                .is_some_and(|turn| turn.begins && turn.skippable)
                && let Some(found @ None) = found.get_mut(index)
            {
                *found = map.cloned();
            }
            let unwritten = enters_unwritten(
                graph,
                skips,
                order,
                pasts.get(index).map_or(&[][..], Vec::as_slice),
                (pass, used.resource, used.interval, used.access),
            )?;
            // A change of layout rewrites the range: it waits as a write would.
            let relayout = map.is_some_and(|map| {
                unwritten
                    || map
                        .within(used.interval)
                        .any(|(_, layout)| layout != used.access.layout)
            });
            relaid.push(relayout);
            if relayout {
                // What the pass does with the range goes on after the change itself.
                stages[1] = stages[1].with(used.access.stages);
                accesses[1] = accesses[1].with(used.access.accesses);
            }
            if let Some(list) = pasts.get(index) {
                for past in list.iter().rev() {
                    if past.position == here || !past.interval.overlaps(used.interval) {
                        continue;
                    }
                    if past.access.writes {
                        stages[0] = stages[0].with(past.access.stages);
                        accesses[0] = accesses[0].with(past.access.accesses);
                        stages[1] = stages[1].with(used.access.stages);
                        accesses[1] = accesses[1].with(used.access.accesses);
                    } else if used.access.writes || relayout || past.relaid {
                        stages[0] = stages[0].with(past.access.stages);
                        stages[1] = stages[1].with(used.access.stages);
                        if relayout || past.relaid {
                            accesses[1] = accesses[1].with(used.access.accesses);
                        }
                    }
                    if past.access.writes
                        && past.interval.covers(used.interval)
                        && ran(past.position, pass, used.resource)
                    {
                        break;
                    }
                }
            }
            if let (Some(Some(map)), Some(&levels)) = (maps.get_mut(index), levels.get(index)) {
                if unwritten {
                    // Nothing to keep: it leaves from any layout.
                    map.set(used.interval, Layout::Undefined, &mut taken);
                }
                push_layout_cuts(
                    map,
                    used.resource,
                    levels,
                    used.interval,
                    used.access.layout,
                    &mut taken,
                    &mut entry,
                );
            }
        }
        for (used, &relaid) in uses.iter().zip(&relaid) {
            if let Some(list) = pasts.get_mut(to_index(used.resource)) {
                list.push(Past {
                    position: here,
                    interval: used.interval,
                    access: used.access,
                    relaid,
                });
            }
        }
        let stage_cut = match input.cuts {
            CutsMode::Precise => {
                (!stages[0].is_empty() && !stages[1].is_empty()).then_some(FormCut::Stages {
                    before: stages[0],
                    after: stages[1],
                    before_access: accesses[0],
                    after_access: accesses[1],
                })
            }
            // The first pass too: the arena and the imports come from the image before.
            CutsMode::Coarse => Some(FormCut::Stages {
                before: StageMask::ALL,
                after: StageMask::ALL,
                before_access: AccessMask::ALL,
                after_access: AccessMask::ALL,
            }),
        };
        // The cut of stages first, then the layouts and the aliases: one write of the group.
        if let Some(list) = cuts.entry.get_mut(position) {
            list.reserve_exact(usize::from(stage_cut.is_some()) + entry.len());
            list.extend(stage_cut);
            list.extend_from_slice(&entry);
        }
        // The exit of the resources whose run of passes ends here.
        exit.clear();
        seen.clear();
        let mut leave = [StageMask::NONE; BOUNDS];
        let mut leave_access = [AccessMask::NONE; BOUNDS];
        let mut relayout_at_exit = false;
        for used in uses {
            if seen.contains(&used.resource) {
                continue;
            }
            seen.push(used.resource);
            let (Some(resource), Some(turn)) = (
                graph.resource(used.resource),
                turn_of(&turns, used.resource, here),
            ) else {
                continue;
            };
            let index = to_index(used.resource);
            if resource.role == ResourceRole::Transient && turn.next.is_none() {
                if discards_at_exit(input.api) && resource.origin.is_texture() {
                    exit.push(FormCut::Discard {
                        resource: used.resource,
                    });
                }
                continue;
            }
            if !turn.ends {
                continue;
            }
            let to = resource
                .leave
                .filter(|_| turn.leaves)
                .map(|leaves| leaves.access());
            // An import that enters in one layout and leaves in another, touched by no pass that
            // always runs: the last of its passes takes it there, alone.
            let enters = resource.enter.access().layout;
            let moved = resource.role == ResourceRole::Imported
                && turn.skippable
                && turn.leaves_first
                && enters != Layout::Undefined
                && to.is_some_and(|to| to.layout != enters);
            if moved && turn.next.is_some() {
                return Err(RenderGraphError::OptionalReachesOutput {
                    pass: graph.name_of(pass),
                    resource: resource.name,
                });
            }
            let before = exit.len();
            if let (Some(Some(map)), Some(&levels)) = (maps.get_mut(index), levels.get(index)) {
                let found = found.get_mut(index).and_then(Option::take);
                let next = turn.next.map_or(&[][..], |next| graph.uses_of(next)).iter();
                let next = next
                    .filter(|other| other.resource == used.resource)
                    .map(|other| (other.interval, other.access.layout));
                let mut goal = map.clone();
                for (interval, layout) in settled(
                    found.as_ref().filter(|_| !moved),
                    to.map(|to| to.layout),
                    next,
                ) {
                    goal.set(interval, layout, &mut taken);
                }
                for (interval, layout) in goal.parts {
                    push_layout_cuts(
                        map,
                        used.resource,
                        levels,
                        interval,
                        layout,
                        &mut taken,
                        &mut exit,
                    );
                }
            }
            let relayout = exit.len() > before;
            relayout_at_exit |= relayout;
            // What the use after waits for, back to the last write that covers the whole
            // resource, as the entry of a pass does: the writes, which it must see, and when it
            // rewrites the resource (a write, a change of layout) every read since.
            let writes = to.is_some_and(|to| to.writes);
            let real = levels
                .get(index)
                .map_or(Interval::WHOLE, |&(mips, layers)| {
                    Interval::real(mips, layers)
                });
            let mut written = false;
            let mut waited = StageMask::NONE;
            let mut waited_access = AccessMask::NONE;
            for past in pasts.get(index).into_iter().flatten().rev() {
                if past.position == ENTERING {
                    continue;
                }
                if past.access.writes {
                    written = true;
                    waited = waited.with(past.access.stages);
                    waited_access = waited_access.with(past.access.accesses);
                    if past.interval.covers(real) && ran(past.position, pass, used.resource) {
                        break;
                    }
                } else if writes || relayout {
                    waited = waited.with(past.access.stages);
                }
            }
            // What stays in the graph, reads left in place for reads, and reads after a run that
            // closed with the leave: no cut.
            let seen_outside = to.is_some()
                && resource.exits
                && (writes || written && (turn.leaves_first || turn.wrote));
            if !relayout && !seen_outside {
                continue;
            }
            let own = uses
                .iter()
                .filter(|other| other.resource == used.resource)
                .fold(StageMask::NONE, |all, other| all.with(other.access.stages));
            leave[0] = leave[0].with(own).with(waited);
            leave_access[0] = leave_access[0].with(waited_access);
            if let Some(to) = to {
                leave[1] = leave[1].with(to.stages);
                if written || relayout {
                    leave_access[1] = leave_access[1].with(to.accesses);
                }
            }
            // The passes after, and the next image through the stages of this one, go on after the
            // change itself.
            if relayout && (turn.skippable || turn.next.is_some()) {
                leave[1] = leave[1].with(own).with(turn.later.0);
                leave_access[1] = leave_access[1].with(turn.later.1);
            }
        }
        if let Some(list) = cuts.exit.get_mut(position) {
            // A cut toward a use of no stage (the presentation) still orders the change of
            // layout after the pass.
            let stage_cut = (!leave[0].is_empty() && (!leave[1].is_empty() || relayout_at_exit))
                .then_some(FormCut::Stages {
                    before: leave[0],
                    after: leave[1],
                    before_access: leave_access[0],
                    after_access: leave_access[1],
                });
            list.reserve_exact(usize::from(stage_cut.is_some()) + exit.len());
            list.extend(stage_cut);
            list.extend_from_slice(&exit);
        }
    }
    // Every first occupant carries its cut of alias, by construction: checked, never assumed.
    for (resource, &needs) in aliased.iter().enumerate() {
        let resource = rank(resource);
        if !needs {
            continue;
        }
        let carried = span_of(resource)
            .and_then(|span| cuts.entry.get(to_index(span[0])))
            .is_some_and(|list| {
                list.iter()
                    .any(|cut| matches!(cut, FormCut::Alias { after, .. } if *after == resource))
            });
        if !carried {
            return Err(RenderGraphError::AliasWithoutCut {
                resource: graph.resource_name(resource),
            });
        }
    }
    Ok(cuts)
}

/// The transient that held the bytes of `resource` before the position `first`: the one other
/// transient whose bytes meet its own, when it ended before `first` and held all of them; none —
/// « everything before » — when no other, more than one, one of the image before, or one that
/// held a part only met them, the range coming from what precedes.
fn occupant_before(spans: &Lives, placement: &Placement, resource: u32, first: u32) -> Option<u32> {
    let mine = placement.slots.get(to_index(resource)).copied().flatten()?;
    let mut only: Option<u32> = None;
    for (other, (slot, span)) in placement.slots.iter().zip(spans).enumerate() {
        let other = rank(other);
        let Some(at) = slot else {
            continue;
        };
        if other == resource || !at.overlaps(mine) {
            continue;
        }
        let before = span.is_some_and(|span| span[1] < first);
        if only.is_some() || !before || !at.covers(mine) {
            return None;
        }
        only = Some(other);
    }
    only
}

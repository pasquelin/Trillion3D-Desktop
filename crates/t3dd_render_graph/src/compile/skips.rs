//! Which passes an image may leave out, and for which reasons (§3.13): what the cuts read to pose
//! a form right whichever passes an image runs. No image tracks a layout: a pass that may be left
//! out gives back what it changed, and what follows it waits for the passes before it too.

use crate::compile::cuts::origin_levels;
use crate::compile::graph::{Graph, Interval, ResourceRole};
use crate::compile::order::Order;
use crate::compile::{rank, to_index};
use crate::declare::{ResourceOrigin, UseAccess, UseKind};

/// A reason for which an image leaves a pass out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reason {
    /// The optional pass of this rank is switched off, or not due: its group goes with it.
    Group(u32),
    /// The pass of this rank keeps its output, and nothing it reads changed.
    AtRest(u32),
    /// The import of this rank has no texture, or its producer is gone.
    Gone(u32),
}

/// The reasons to leave one pass out.
#[derive(Clone, Debug, Default)]
struct PassReasons {
    /// Its own.
    own: Vec<Reason>,
    /// Those of the passes that read what it writes, when all of them may be left out.
    unread: Vec<Reason>,
    /// Those each of which is enough to leave it out.
    enough: Vec<Reason>,
}

impl PassReasons {
    /// Every reason that may leave it out.
    fn every(&self) -> impl Iterator<Item = Reason> + '_ {
        self.own.iter().chain(&self.unread).copied()
    }
}

/// The reasons to leave out each pass of a graph, by rank.
#[derive(Debug)]
pub(crate) struct Skips {
    passes: Vec<PassReasons>,
}

/// Adds `reason` to `list` when it is not there yet.
fn add(list: &mut Vec<Reason>, reason: Reason) {
    if !list.contains(&reason) {
        list.push(reason);
    }
}

impl Skips {
    /// Those of `graph` in `order`, `groups` the groups of its optional passes.
    pub(crate) fn of(graph: &Graph, groups: &[Vec<u32>], order: &Order) -> Self {
        let mut passes = vec![PassReasons::default(); graph.passes.len()];
        for (optional, group) in groups.iter().enumerate() {
            for &member in group {
                if let Some(entry) = passes.get_mut(to_index(member)) {
                    entry.own.push(Reason::Group(rank(optional)));
                }
            }
        }
        // For each transient, the imports whose loss leaves what was written of it so far absent.
        let mut absent: Vec<Vec<Reason>> = vec![Vec::new(); graph.resources.len()];
        for &pass in order {
            let mut entry = passes
                .get_mut(to_index(pass))
                .map(core::mem::take)
                .unwrap_or_default();
            if graph.pass(pass).is_some_and(|it| it.flags.keeps_output) {
                entry.own.push(Reason::AtRest(pass));
            }
            let uses = graph.uses_of(pass);
            let mut gone = Vec::new();
            for used in uses {
                let Some(resource) = graph.resource(used.resource) else {
                    continue;
                };
                let taken = used.access.writes || used.kind == UseKind::CopyFrom;
                if resource.origin.current().is_some()
                    || resource.role == ResourceRole::Imported && taken
                {
                    add(&mut gone, Reason::Gone(used.resource));
                }
                let missing = absent
                    .get(to_index(used.resource))
                    .filter(|_| used.access.reads);
                for &reason in missing.into_iter().flatten() {
                    add(&mut gone, reason);
                }
            }
            for used in uses.iter().filter(|used| used.access.writes) {
                let Some(resource) = graph.resource(used.resource) else {
                    continue;
                };
                if let Some(slot) = absent.get_mut(to_index(used.resource))
                    && resource.role == ResourceRole::Transient
                {
                    if rewrites(&used.access, used.interval, &resource.origin) {
                        slot.clear();
                    }
                    for &reason in &gone {
                        add(slot, reason);
                    }
                }
            }
            entry.own.extend(gone);
            entry.enough = entry.own.clone();
            if let Some(slot) = passes.get_mut(to_index(pass)) {
                *slot = entry;
            }
        }
        let mut skips = Self { passes };
        for &pass in order.iter().rev() {
            skips.note_unread(graph, pass);
        }
        skips
    }

    /// Adds to `pass`, when it writes nothing leaving `graph`, the reasons of its readers: it is
    /// left out once every one of them is.
    fn note_unread(&mut self, graph: &Graph, pass: u32) {
        let readers = graph
            .readers
            .get(to_index(pass))
            .map_or(&[][..], Vec::as_slice);
        let of = |reader: &u32| self.passes.get(to_index(*reader));
        let Some(first) = readers.first().and_then(of) else {
            return;
        };
        if graph.writes_root(pass) || !readers.iter().all(|reader| self.may_skip(*reader, None)) {
            return;
        }
        let mut unread = Vec::new();
        for reason in readers.iter().filter_map(of).flat_map(PassReasons::every) {
            add(&mut unread, reason);
        }
        let mut enough = first.enough.clone();
        enough.retain(|reason| {
            readers
                .iter()
                .filter_map(of)
                .all(|reader| reader.enough.contains(reason))
        });
        if let Some(entry) = self.passes.get_mut(to_index(pass)) {
            entry.unread = unread;
            for reason in enough {
                add(&mut entry.enough, reason);
            }
        }
    }

    /// The reasons of `pass`.
    fn reasons(&self, pass: u32) -> Option<&PassReasons> {
        self.passes.get(to_index(pass))
    }

    /// Whether an image may leave `pass` out while `resource`, given, is there: the loss of an
    /// import leaves nothing of it to keep right.
    pub(crate) fn may_skip(&self, pass: u32, resource: Option<u32>) -> bool {
        self.reasons(pass)
            .is_some_and(|entry| entry.every().any(|reason| matters(reason, resource)))
    }

    /// Whether `earlier` ran at every image that runs `later`, for the resource `resource` both
    /// touch.
    pub(crate) fn runs_with(&self, graph: &Graph, earlier: u32, later: u32, resource: u32) -> bool {
        let (Some(one), Some(other)) = (self.reasons(earlier), self.reasons(later)) else {
            return false;
        };
        // A pass one of its readers runs is never left out as unread.
        let read = graph
            .readers
            .get(to_index(earlier))
            .is_some_and(|readers| readers.contains(&later));
        let unread = one.unread.iter().filter(|_| !read);
        one.own
            .iter()
            .chain(unread)
            .filter(|reason| matters(**reason, Some(resource)))
            .all(|reason| other.enough.contains(reason))
    }

    /// Whether an image that touches `resource` runs both passes or neither.
    pub(crate) fn together(&self, one: u32, other: u32, resource: u32) -> bool {
        let within = |one: u32, other: u32| {
            self.reasons(one)
                .zip(self.reasons(other))
                .is_some_and(|(one, other)| {
                    one.every()
                        .filter(|reason| matters(*reason, Some(resource)))
                        .all(|reason| other.enough.contains(&reason))
                })
        };
        within(one, other) && within(other, one)
    }
}

/// Whether a write by `access` of `interval` leaves nothing of what a resource of origin `origin`
/// held: what a pass left out would have written there is then no longer missing.
pub(crate) fn rewrites(access: &UseAccess, interval: Interval, origin: &ResourceOrigin) -> bool {
    let (mips, layers) = origin_levels(origin);
    access.whole && interval.covers(Interval::real(mips, layers))
}

/// Whether `reason` may leave a pass out while `resource`, given, is there.
fn matters(reason: Reason, resource: Option<u32>) -> bool {
    resource.is_none_or(|resource| reason != Reason::Gone(resource))
}

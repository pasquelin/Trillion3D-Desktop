//! The facts the modules read (`docs/design/core.md` §3.7): for each fact or family a module
//! declared it reads, what the host last saw of it — a copy of the value of a fact, a
//! fingerprint of the names and values of the members of a family, taken on their sorted range
//! — and one buffer for the names changed, with as many places as the module that reads the
//! most. All of it is made at the declaration; a comparison of the generation of the facts is
//! what a lot pays while no fact changes.

use core::fmt::Write as _;

use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_settings::{FactSet, FactValue};

/// What the host last saw of one fact or family read.
#[derive(Clone, PartialEq, Debug)]
enum Seen {
    /// A fact, by its value.
    Fact(FactValue),
    /// A family, by the fingerprint of its members.
    Family(ContentHash),
}

/// One fact or family a module reads.
#[derive(Debug)]
struct Read {
    name: &'static str,
    seen: Seen,
}

/// The facts every module reads, and the buffer of the names changed.
#[derive(Debug)]
pub(crate) struct FactReads {
    /// The reads of every module, those of one module side by side, in the order of the start.
    reads: Vec<Read>,
    /// Where the reads of each module begin in `reads`, and where the last ends: the reads of
    /// one module are found without walking those of the others.
    starts: Vec<usize>,
    changed: Vec<&'static str>,
    /// The generation of the facts of the registry the host last compared to.
    generation: u64,
}

impl FactReads {
    /// The reads of the modules, in the order of the start, each giving what it reads.
    pub(crate) fn of<'a>(read: impl Iterator<Item = &'a [&'static str]>) -> Self {
        let none = FactSet::new();
        let mut reads = Vec::new();
        let mut starts = vec![0];
        let mut most = 0;
        for names in read {
            most = most.max(names.len());
            reads.extend(names.iter().map(|&name| Read {
                name,
                seen: seen_in(&none, name),
            }));
            starts.push(reads.len());
        }
        Self {
            reads,
            starts,
            changed: Vec::with_capacity(most),
            generation: 0,
        }
    }

    /// The reads of the module at `place`: none for a place no module holds.
    fn of_place<'r>(reads: &'r mut [Read], starts: &[usize], place: usize) -> &'r mut [Read] {
        let start = starts.get(place).copied().unwrap_or(0);
        let end = starts
            .get(place.saturating_add(1))
            .copied()
            .unwrap_or(start);
        reads.get_mut(start..end).unwrap_or_default()
    }

    /// Whether the facts of the registry moved since the last comparison, and a module reads
    /// one: two comparisons. Notes the generation as seen.
    pub(crate) fn moved(&mut self, generation: u64) -> bool {
        let moved = generation != self.generation && !self.reads.is_empty();
        self.generation = generation;
        moved
    }

    /// Takes what the module at `place` reads as seen in `facts`: what its preparation
    /// receives, posted now.
    pub(crate) fn note(&mut self, place: usize, facts: &FactSet) {
        for read in Self::of_place(&mut self.reads, &self.starts, place) {
            read.seen = seen_in(facts, read.name);
        }
    }

    /// The names the module at `place` reads whose value in `facts` differs from what was
    /// seen, now seen: in the buffer, without allocation.
    pub(crate) fn changed(&mut self, place: usize, facts: &FactSet) -> &[&'static str] {
        self.changed.clear();
        for read in Self::of_place(&mut self.reads, &self.starts, place) {
            let now = match &read.seen {
                // A fact is compared in place, and copied only when it changed.
                Seen::Fact(value) => {
                    let now = facts.get(read.name);
                    (now != value).then(|| Seen::Fact(now.clone()))
                }
                Seen::Family(hash) => {
                    let now = family_hash(facts, read.name);
                    (now != *hash).then_some(Seen::Family(now))
                }
            };
            if let Some(now) = now {
                read.seen = now;
                self.changed.push(read.name);
            }
        }
        &self.changed
    }
}

/// What `facts` holds of `name`: the value of a fact, the fingerprint of a family `prefix.*`.
fn seen_in(facts: &FactSet, name: &'static str) -> Seen {
    if name.ends_with(".*") {
        Seen::Family(family_hash(facts, name))
    } else {
        Seen::Fact(facts.get(name).clone())
    }
}

/// The fingerprint of the names and values of the members of the family `name` in `facts`:
/// a walk of their sorted range, nothing allocated.
fn family_hash(facts: &FactSet, name: &'static str) -> ContentHash {
    let mut hasher = Fingerprint(ContentHasher::new());
    for (member, value) in facts.members(name) {
        // Into the hasher, without a text made: a write that fails leaves the fingerprint as
        // it is, and the family is compared on what was written.
        let _ = write!(hasher, "{member}={value:?};");
    }
    hasher.0.finish()
}

/// A hasher written through the formatting of the standard library.
struct Fingerprint(ContentHasher);

impl core::fmt::Write for Fingerprint {
    fn write_str(&mut self, piece: &str) -> core::fmt::Result {
        self.0.update(piece.as_bytes());
        Ok(())
    }
}

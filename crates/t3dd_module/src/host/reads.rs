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
    place: usize,
    name: &'static str,
    seen: Seen,
}

/// The facts every module reads, and the buffer of the names changed.
#[derive(Debug)]
pub(crate) struct FactReads {
    reads: Vec<Read>,
    changed: Vec<&'static str>,
    /// The generation of the facts of the registry the host last compared to.
    generation: u64,
}

impl FactReads {
    /// The reads of the modules, in the order of the start, each giving what it reads.
    pub(crate) fn of<'a>(read: impl Iterator<Item = &'a [&'static str]>) -> Self {
        let mut reads = Vec::new();
        let mut most = 0;
        for (place, names) in read.enumerate() {
            most = most.max(names.len());
            reads.extend(names.iter().map(|&name| Read {
                place,
                name,
                seen: seen_in(&FactSet::new(), name),
            }));
        }
        Self {
            reads,
            changed: Vec::with_capacity(most),
            generation: 0,
        }
    }

    /// Whether the facts of the registry moved since the last comparison: one comparison of
    /// integers. Notes the generation as seen.
    pub(crate) fn moved(&mut self, generation: u64) -> bool {
        let moved = generation != self.generation;
        self.generation = generation;
        moved
    }

    /// Takes what the module at `place` reads as seen in `facts`: what its preparation
    /// receives, posted now.
    pub(crate) fn note(&mut self, place: usize, facts: &FactSet) {
        for read in self.reads.iter_mut().filter(|read| read.place == place) {
            read.seen = seen_in(facts, read.name);
        }
    }

    /// The names the module at `place` reads whose value in `facts` differs from what was
    /// seen, now seen: in the buffer, without allocation.
    pub(crate) fn changed(&mut self, place: usize, facts: &FactSet) -> &[&'static str] {
        self.changed.clear();
        for read in self.reads.iter_mut().filter(|read| read.place == place) {
            let same = match &read.seen {
                // A fact is compared in place, and copied only when it changed.
                Seen::Fact(value) => facts.get(read.name) == value,
                Seen::Family(hash) => family_hash(facts, read.name) == *hash,
            };
            if !same {
                read.seen = seen_in(facts, read.name);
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

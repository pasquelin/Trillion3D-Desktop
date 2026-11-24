//! Who refers to whom (docs/design/scene.md §6, §9, amendment 13 point 11): for each identity
//! a value of the document names, the values that name it — their object and their type.
//! Built by the reading, kept by each change of a value (set, taken away, copied, given
//! back): the references a removal leaves dangling are read here, without a walk of the
//! document. The links of the lists live in one pool, a free link used again.

use t3dd_base::StableId;
use t3dd_collections::FastMap;
use t3dd_ecs::ComponentKey;

use crate::document::store::{Column, Document, NONE, References, Work};
use crate::document::walk::each_handle_at;
use crate::format::syntax::value::to_u32;

/// One reference of a value to an identity: the identity, the object and the type of the
/// value, its neighbours in the list of the identity (both ways), and the next reference of
/// the same value.
#[derive(Clone, Copy, Debug)]
struct Referrer {
    target: StableId,
    owner: u32,
    key: ComponentKey,
    prev: u32,
    next: u32,
    /// The next reference of the same value; on a free link, the next free one.
    value_next: u32,
}

/// For each identity named, the list of the values that name it, once per reference, linked
/// both ways; for each value, the chain of its references: forgetting a value costs the count
/// of its references, never the length of a list nor a walk of the value.
#[derive(Debug)]
pub(crate) struct Referrers {
    heads: FastMap<StableId, u32>,
    /// The first reference of each value, by its object and the number of its type.
    values: FastMap<(u32, u16), u32>,
    links: Vec<Referrer>,
    /// The first free link; `NONE` when none.
    free: u32,
}

impl Default for Referrers {
    fn default() -> Self {
        Self {
            heads: FastMap::default(),
            values: FastMap::default(),
            links: Vec::new(),
            free: NONE,
        }
    }
}

impl Referrers {
    /// Forgets every reference, keeping the capacity.
    pub(crate) fn clear(&mut self) {
        self.heads.clear();
        self.values.clear();
        self.links.clear();
        self.free = NONE;
    }

    /// The count of identities some value names.
    pub(crate) fn named(&self) -> usize {
        self.heads.len()
    }

    /// The value of type `key` of the object `owner` names `target`, once more.
    pub(crate) fn add(&mut self, target: StableId, owner: u32, key: ComponentKey) {
        let head = self.heads.get(&target).copied().unwrap_or(NONE);
        let value = self
            .values
            .get(&(owner, key.raw()))
            .copied()
            .unwrap_or(NONE);
        let link = Referrer {
            target,
            owner,
            key,
            prev: NONE,
            next: head,
            value_next: value,
        };
        let at = match self.links.get_mut(self.free as usize) {
            Some(free) => {
                let at = self.free;
                self.free = free.value_next;
                *free = link;
                at
            }
            None => {
                self.links.push(link);
                to_u32(self.links.len() - 1)
            }
        };
        if let Some(next) = self.links.get_mut(head as usize) {
            next.prev = at;
        }
        self.heads.insert(target, at);
        self.values.insert((owner, key.raw()), at);
    }

    /// Forgets every reference of the value of type `key` of the object `owner`; the count of
    /// them, the steps of the walk.
    pub(crate) fn forget(&mut self, owner: u32, key: ComponentKey) -> u64 {
        let Some(mut at) = self.values.remove(&(owner, key.raw())) else {
            return 0;
        };
        let mut steps = 0;
        while let Some(link) = self.links.get(at as usize).copied() {
            steps += 1;
            match self.links.get_mut(link.prev as usize) {
                Some(prev) => prev.next = link.next,
                None => {
                    if link.next == NONE {
                        self.heads.remove(&link.target);
                    } else {
                        self.heads.insert(link.target, link.next);
                    }
                }
            }
            if let Some(next) = self.links.get_mut(link.next as usize) {
                next.prev = link.prev;
            }
            if let Some(freed) = self.links.get_mut(at as usize) {
                freed.value_next = self.free;
                freed.prev = NONE;
                freed.next = NONE;
            }
            self.free = at;
            at = link.value_next;
        }
        steps
    }

    /// Calls `each` with the object and the type of every value that names `target`.
    pub(crate) fn each(&self, target: StableId, each: &mut dyn FnMut(u32, ComponentKey)) {
        let mut at = self.heads.get(&target).copied().unwrap_or(NONE);
        while let Some(link) = self.links.get(at as usize) {
            each(link.owner, link.key);
            at = link.next;
        }
    }

    /// Whether some value names `target`.
    pub(crate) fn is_named(&self, target: StableId) -> bool {
        self.heads.contains_key(&target)
    }
}

impl Document {
    /// Counts in the references the value of type `key` at `row` of its column holds, as a
    /// value of the object `owner`. A type that holds none costs nothing.
    pub(crate) fn refer(&mut self, owner: u32, key: ComponentKey, row: u32) {
        let Self {
            columns,
            references,
            referrers,
            work,
            ..
        } = self;
        refer_in((columns, references, referrers), work, (owner, key, row));
    }

    /// Forgets the references of the value of type `key` of the object `owner`: its chain in
    /// the index, never a walk of the value.
    pub(crate) fn forget(&mut self, owner: u32, key: ComponentKey) {
        let steps = self.referrers.forget(owner, key);
        for _ in 0..steps {
            self.step();
        }
    }

    /// Builds the references again from every value of the document: after a reading.
    pub(crate) fn refer_all(&mut self) {
        self.referrers.clear();
        for index in 0..self.columns.len() {
            let Some((desc, rows)) = self
                .columns
                .get(index)
                .and_then(Option::as_ref)
                .map(|column| (column.values.desc(), column.owners.len()))
            else {
                continue;
            };
            if !self.work.holds_entities(index, desc) {
                continue;
            }
            for row in 0..rows {
                let owner = self
                    .columns
                    .get(index)
                    .and_then(Option::as_ref)
                    .and_then(|column| column.owners.get(row).copied())
                    .unwrap_or(NONE);
                let key = self
                    .records
                    .get(owner as usize)
                    .and_then(|record| {
                        self.links_of(record)
                            .iter()
                            .find(|link| usize::from(link.key.raw()) == index)
                    })
                    .map(|link| link.key);
                if let Some(key) = key {
                    self.refer(owner, key, to_u32(row));
                }
            }
        }
    }
}

/// Counts in the references of the value `(owner, key, row)` of `columns`, its identities read
/// in `references`, into `referrers`, with the buffers of `work`: what `Document::refer`
/// does, for a caller that holds its `Work` apart (a copy).
pub(crate) fn refer_in(
    (columns, references, referrers): (&[Option<Column>], &References, &mut Referrers),
    work: &mut Work,
    (owner, key, row): (u32, ComponentKey, u32),
) {
    let index = usize::from(key.raw());
    let Some(column) = columns.get(index).and_then(Option::as_ref) else {
        return;
    };
    if !work.holds_entities(index, column.values.desc()) {
        return;
    }
    let Some(value) = column.values.row(row) else {
        return;
    };
    let buffers = (&mut work.walk_path, &mut work.walk_depths);
    each_handle_at(value, buffers, &mut |handle, _| {
        if let Some(target) = references.id_of_handle(handle) {
            referrers.add(target, owner, key);
        }
    });
}

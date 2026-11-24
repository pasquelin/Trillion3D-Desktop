//! Who refers to whom (docs/design/scene.md §6, §9, amendment 13 point 11): for each identity
//! a value of the document names, the values that name it — their object and their type.
//! Built by the reading, kept by each change of a value (set, taken away, copied, given
//! back): the references a removal leaves dangling are read here, without a walk of the
//! document. The links of the lists live in one pool, a free link used again.

use t3dd_base::StableId;
use t3dd_collections::FastMap;
use t3dd_ecs::ComponentKey;

use crate::document::store::{Document, NONE};
use crate::document::walk::each_handle_at;
use crate::format::syntax::value::to_u32;

/// One value naming an identity: its object and its type, and the next one naming it.
#[derive(Clone, Copy, Debug)]
struct Referrer {
    owner: u32,
    key: ComponentKey,
    next: u32,
}

/// For each identity named, the list of the values that name it, once per reference.
#[derive(Debug)]
pub(crate) struct Referrers {
    heads: FastMap<StableId, u32>,
    links: Vec<Referrer>,
    /// The first free link; `NONE` when none.
    free: u32,
}

impl Default for Referrers {
    fn default() -> Self {
        Self {
            heads: FastMap::default(),
            links: Vec::new(),
            free: NONE,
        }
    }
}

impl Referrers {
    /// Forgets every reference, keeping the capacity.
    pub(crate) fn clear(&mut self) {
        self.heads.clear();
        self.links.clear();
        self.free = NONE;
    }

    /// The value of type `key` of the object `owner` names `target`, once more.
    pub(crate) fn add(&mut self, target: StableId, owner: u32, key: ComponentKey) {
        let next = self.heads.get(&target).copied().unwrap_or(NONE);
        let link = Referrer { owner, key, next };
        let at = match self.links.get_mut(self.free as usize) {
            Some(free) => {
                let at = self.free;
                self.free = free.next;
                *free = link;
                at
            }
            None => {
                self.links.push(link);
                to_u32(self.links.len() - 1)
            }
        };
        self.heads.insert(target, at);
    }

    /// The value of type `key` of the object `owner` names `target` once less; whether no
    /// value names it any more.
    pub(crate) fn remove(&mut self, target: StableId, owner: u32, key: ComponentKey) -> bool {
        let Some(&head) = self.heads.get(&target) else {
            return true;
        };
        let mut previous = NONE;
        let mut at = head;
        while let Some(&link) = self.links.get(at as usize) {
            if link.owner == owner && link.key == key {
                match self.links.get_mut(previous as usize) {
                    Some(before) => before.next = link.next,
                    None => {
                        if link.next == NONE {
                            self.heads.remove(&target);
                        } else {
                            self.heads.insert(target, link.next);
                        }
                    }
                }
                if let Some(freed) = self.links.get_mut(at as usize) {
                    freed.next = self.free;
                }
                self.free = at;
                break;
            }
            previous = at;
            at = link.next;
        }
        !self.heads.contains_key(&target)
    }

    /// Calls `each` with the object and the type of every value that names `target`.
    pub(crate) fn each(&self, target: StableId, each: &mut dyn FnMut(u32, ComponentKey)) {
        let mut at = self.heads.get(&target).copied().unwrap_or(NONE);
        while let Some(link) = self.links.get(at as usize) {
            each(link.owner, link.key);
            at = link.next;
        }
    }
}

impl Document {
    /// Counts in, or out (`add` false), the references the value of type `key` at `row` of its
    /// column holds, as values of the object `owner`. A type that holds none costs nothing.
    pub(crate) fn refer(&mut self, owner: u32, key: ComponentKey, row: u32, add: bool) {
        let index = usize::from(key.raw());
        let Some(desc) = self
            .columns
            .get(index)
            .and_then(Option::as_ref)
            .map(|column| column.values.desc())
        else {
            return;
        };
        if !self.work.holds_entities(index, desc) {
            return;
        }
        let Self {
            columns,
            references,
            referrers,
            waste,
            work,
            ..
        } = self;
        let Some(value) = columns
            .get(index)
            .and_then(Option::as_ref)
            .and_then(|column| column.values.row(row))
        else {
            return;
        };
        let buffers = (&mut work.walk_path, &mut work.walk_depths);
        each_handle_at(value, buffers, &mut |handle, _| {
            let Some(target) = references.id_of_handle(handle) else {
                return;
            };
            if add {
                referrers.add(target, owner, key);
            } else if referrers.remove(target, owner, key) {
                // Named by no value: its number is dead room of the references.
                waste.references += 1;
            }
        });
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
                    self.refer(owner, key, to_u32(row), true);
                }
            }
        }
    }
}

//! Who refers to whom (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md §6, §9, A13.11): for each identity
//! a value of the document names, the values that name it — their object and their type.
//! Built by the reading, kept by each change of a value (set, taken away, copied, given
//! back): the references a removal leaves dangling are read here, without a walk of the
//! document. The links of the lists live in one pool, a free link used again; the identities
//! named, in another, each link holding the number of its identity's case (`001-scene-sommaire-et-validation.md` A13.16 and 19).

use t3dd_base::StableId;
use t3dd_collections::FastMap;
use t3dd_ecs::{ComponentKey, ReferenceJudgments};

use crate::document::identity::rekey;
use crate::document::store::{Column, Document, NONE, References, Work};
use crate::document::walk::each_held_handle;
use crate::format::syntax::value::to_u32;

/// One reference of a value to an identity: the case of the identity, the object and the type
/// of the value, its neighbours in the list of the identity (both ways), and the next
/// reference of the same value. Twenty-four bytes at most: a reference costs no identity.
#[derive(Clone, Copy, Debug)]
struct Referrer {
    /// The case of its identity in `Referrers::cases`.
    case: u32,
    owner: u32,
    prev: u32,
    next: u32,
    /// The next reference of the same value; on a free link, the next free one.
    value_next: u32,
    key: ComponentKey,
}

/// Fixed (structure): the most bytes a link of the index of the references takes
/// (`001-scene-sommaire-et-validation.md` A13.19), proven at compile time.
const REFERRER_MOST_BYTES: usize = 24;

const _: () = assert!(core::mem::size_of::<Referrer>() <= REFERRER_MOST_BYTES);

/// An identity some value names, and the first link of its list; on a free case, `first` is
/// the next free one.
#[derive(Clone, Copy, Debug)]
struct NamedCase {
    target: StableId,
    first: u32,
}

/// For each identity named, the list of the values that name it, once per reference, linked
/// both ways; for each value, the chain of its references: forgetting a value costs the count
/// of its references, never the length of a list nor a walk of the value.
///
/// The first link of a value's chain lives here, by its object and its type, not in the
/// component link of the object: there it would lengthen the link of every value by half,
/// here it costs only the values that hold references.
#[derive(Debug)]
pub(crate) struct Referrers {
    /// The case of each identity named.
    cases_by_id: FastMap<StableId, u32>,
    cases: Vec<NamedCase>,
    /// The first free case; `NONE` when none.
    free_case: u32,
    /// The first reference of each value, by its object and the number of its type.
    values: FastMap<(u32, u16), u32>,
    links: Vec<Referrer>,
    /// The first free link; `NONE` when none.
    free: u32,
}

impl Default for Referrers {
    fn default() -> Self {
        Self {
            cases_by_id: FastMap::default(),
            cases: Vec::new(),
            free_case: NONE,
            values: FastMap::default(),
            links: Vec::new(),
            free: NONE,
        }
    }
}

impl Referrers {
    /// Names `to` each identity named `from` in `renamed` (from, to): the values that named
    /// the one now name the other (`Document::reidentify`).
    /// `staged` is a buffer, emptied.
    pub(crate) fn rename(
        &mut self,
        renamed: &FastMap<StableId, StableId>,
        staged: &mut Vec<(StableId, u32)>,
    ) {
        rekey(&mut self.cases_by_id, renamed, staged);
        for (to, case) in staged.iter() {
            if let Some(named) = self.cases.get_mut(*case as usize) {
                named.target = *to;
            }
        }
    }

    /// Forgets every reference, keeping the capacity.
    pub(crate) fn clear(&mut self) {
        self.cases_by_id.clear();
        self.cases.clear();
        self.free_case = NONE;
        self.values.clear();
        self.links.clear();
        self.free = NONE;
    }

    /// The count of identities some value names.
    pub(crate) fn named(&self) -> usize {
        self.cases_by_id.len()
    }

    /// The value of type `key` of the object `owner` names `target`, once more.
    pub(crate) fn add(&mut self, target: StableId, owner: u32, key: ComponentKey) {
        let Self {
            cases_by_id,
            cases,
            free_case,
            values,
            links,
            free,
        } = self;
        // One lookup in each table: the case of the identity, opened when new, and the first
        // link of the value.
        let case = *cases_by_id
            .entry(target)
            .or_insert_with(|| open_case(cases, free_case, target));
        let value = values.entry((owner, key.raw())).or_insert(NONE);
        let next = cases.get(case as usize).map_or(NONE, |named| named.first);
        let link = Referrer {
            case,
            owner,
            prev: NONE,
            next,
            value_next: *value,
            key,
        };
        let at = match links.get_mut(*free as usize) {
            Some(freed) => {
                let at = *free;
                *free = freed.value_next;
                *freed = link;
                at
            }
            None => {
                links.push(link);
                to_u32(links.len() - 1)
            }
        };
        if let Some(next) = links.get_mut(next as usize) {
            next.prev = at;
        }
        if let Some(named) = cases.get_mut(case as usize) {
            named.first = at;
        }
        *value = at;
    }

    /// Forgets every reference of the value of type `key` of the object `owner`; the count of
    /// them, the steps of the walk.
    pub(crate) fn forget(&mut self, owner: u32, key: ComponentKey) -> usize {
        let Some(mut at) = self.values.remove(&(owner, key.raw())) else {
            return 0;
        };
        let mut steps = 0;
        while let Some(link) = self.links.get(at as usize).copied() {
            steps += 1;
            match self.links.get_mut(link.prev as usize) {
                Some(prev) => prev.next = link.next,
                None if link.next == NONE => self.close_case(link.case),
                None => {
                    if let Some(named) = self.cases.get_mut(link.case as usize) {
                        named.first = link.next;
                    }
                }
            }
            if let Some(next) = self.links.get_mut(link.next as usize) {
                next.prev = link.prev;
            }
            // A free link is reached by the free list only; `add` writes it whole.
            if let Some(freed) = self.links.get_mut(at as usize) {
                freed.value_next = self.free;
            }
            self.free = at;
            at = link.value_next;
        }
        steps
    }

    /// The list of the identity of `case` emptied: its case given back.
    fn close_case(&mut self, case: u32) {
        let Some(named) = self.cases.get_mut(case as usize) else {
            return;
        };
        self.cases_by_id.remove(&named.target);
        named.first = self.free_case;
        self.free_case = case;
    }

    /// Whether a value names `target`: the first one found is enough.
    pub(crate) fn names(&self, target: StableId) -> bool {
        self.cases_by_id
            .get(&target)
            .and_then(|&case| self.cases.get(case as usize))
            .is_some_and(|named| self.links.get(named.first as usize).is_some())
    }

    /// Calls `each` with the object and the type of every value that names `target`.
    pub(crate) fn each(&self, target: StableId, each: &mut dyn FnMut(u32, ComponentKey)) {
        let mut at = self
            .cases_by_id
            .get(&target)
            .and_then(|&case| self.cases.get(case as usize))
            .map_or(NONE, |named| named.first);
        while let Some(link) = self.links.get(at as usize) {
            each(link.owner, link.key);
            at = link.next;
        }
    }
}

/// A case for `target`, a free one taken again first.
fn open_case(cases: &mut Vec<NamedCase>, free_case: &mut u32, target: StableId) -> u32 {
    let named = NamedCase {
        target,
        first: NONE,
    };
    match cases.get_mut(*free_case as usize) {
        Some(freed) => {
            let case = *free_case;
            *free_case = freed.first;
            *freed = named;
            case
        }
        None => {
            cases.push(named);
            to_u32(cases.len() - 1)
        }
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
        let judgments = &mut ReferenceJudgments::new();
        refer_in(
            (columns, references, referrers),
            (work, judgments),
            (owner, key, row),
        );
    }

    /// Forgets the references of the value of type `key` of the object `owner`: its chain in
    /// the index, never a walk of the value.
    pub(crate) fn forget(&mut self, owner: u32, key: ComponentKey) {
        let steps = self.referrers.forget(owner, key);
        self.steps_of(steps);
    }

    /// Builds the references again from every value of the document: after a reading.
    pub(crate) fn refer_all(&mut self) {
        self.referrers.clear();
        for index in 0..self.columns.len() {
            let Some(rows) = self
                .columns
                .get(index)
                .and_then(Option::as_ref)
                .filter(|column| column.holds_references)
                .map(|column| column.owners.len())
            else {
                continue;
            };
            // The verdicts of the walk kept for the whole column.
            let mut judgments = ReferenceJudgments::new();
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
                    refer_in(
                        (&self.columns, &self.references, &mut self.referrers),
                        (&mut self.work, &mut judgments),
                        (owner, key, to_u32(row)),
                    );
                }
            }
        }
    }
}

/// Counts in the references of the value `(owner, key, row)` of `columns`, its identities read
/// in `references`, into `referrers`, with the buffers of `work` and the verdicts `judgments`
/// (kept by the caller for the rows of a column): what `Document::refer`
/// does, for a caller that holds its `Work` apart (a copy).
pub(crate) fn refer_in(
    (columns, references, referrers): (&[Option<Column>], &References, &mut Referrers),
    (work, judgments): (&mut Work, &mut ReferenceJudgments),
    (owner, key, row): (u32, ComponentKey, u32),
) {
    let Some(column) = columns.get(usize::from(key.raw())).and_then(Option::as_ref) else {
        return;
    };
    if !column.holds_references {
        return;
    }
    let Some(value) = column.values.row(row) else {
        return;
    };
    each_held_handle(value, (judgments, &mut work.walk_path), &mut |handle, _| {
        if let Some(target) = references.id_of_handle(handle) {
            referrers.add(target, owner, key);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(referrers: &Referrers, target: StableId) -> Vec<(u32, u16)> {
        let mut out = Vec::new();
        referrers.each(target, &mut |owner, key| out.push((owner, key.raw())));
        out.sort_unstable();
        out
    }

    #[test]
    fn forgotten_values_give_their_links_and_cases_back() -> Result<(), t3dd_ecs::EcsError> {
        let types = crate::document::change::tests::things()?;
        let (first, second) = (
            types.type_by_name("test.thing")?,
            types.type_by_name("test.pointer")?,
        );
        let (one, two) = (StableId::from_parts(1, 1), StableId::from_parts(1, 2));
        let (a, b) = (first.raw(), second.raw());
        let mut referrers = Referrers::default();
        // A value naming both identities, one of them twice; another naming the first.
        referrers.add(one, 10, first);
        referrers.add(two, 10, first);
        referrers.add(one, 10, first);
        referrers.add(one, 11, second);
        assert_eq!(referrers.named(), 2);
        assert_eq!(listed(&referrers, one), [(10, a), (10, a), (11, b)]);
        assert_eq!(listed(&referrers, two), [(10, a)]);
        assert_eq!(referrers.forget(10, first), 3);
        assert_eq!(
            referrers.named(),
            1,
            "the case of the second identity given back"
        );
        assert_eq!(listed(&referrers, one), [(11, b)]);
        assert!(listed(&referrers, two).is_empty());
        // Named again: the free links and the free case serve, nothing grows.
        let (links, cases) = (referrers.links.len(), referrers.cases.len());
        referrers.add(two, 12, first);
        referrers.add(two, 12, first);
        assert_eq!(listed(&referrers, two), [(12, a), (12, a)]);
        assert_eq!(
            (referrers.links.len(), referrers.cases.len()),
            (links, cases)
        );
        assert_eq!(referrers.forget(11, second), 1);
        assert_eq!(referrers.forget(12, first), 2);
        assert_eq!(referrers.named(), 0);
        assert_eq!(referrers.forget(12, first), 0, "forgotten once");
        Ok(())
    }
}

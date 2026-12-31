//! What is chosen in the scene: entities, in the order they were chosen. The last one leads: the
//! handles stand on it, the properties show it. It changes by the commands alone
//! ([`crate::session::Kept`]).

use t3dd_ecs::EntityHandle;

use crate::pose::Solid;
use crate::swarm::Swarm;

/// The entities chosen, each once, the one that leads last.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Selection {
    entities: Vec<EntityHandle>,
    /// How many times it changed: what shows it compares this, not the entities.
    changes: u64,
}

impl Selection {
    /// The entity that leads: the last one chosen.
    pub(crate) fn lead(&self) -> Option<EntityHandle> {
        self.entities.last().copied()
    }

    /// Every entity chosen, the one that leads last.
    pub(crate) fn all(&self) -> &[EntityHandle] {
        &self.entities
    }

    /// Those chosen with the one that leads.
    pub(crate) fn others(&self) -> &[EntityHandle] {
        self.entities.split_last().map_or(&[], |(_, others)| others)
    }

    /// How many times it changed.
    pub(crate) fn changes(&self) -> u64 {
        self.changes
    }

    /// Counts its changes past those of `before`, the choice shown until now: what compares the count
    /// reads this one anew.
    pub(crate) fn shown_after(&mut self, before: &Self) {
        self.changes = self.changes.max(before.changes) + 1;
    }

    /// Whether `entity` is chosen.
    pub(crate) fn holds(&self, entity: EntityHandle) -> bool {
        self.entities.contains(&entity)
    }

    /// `entity` chosen, alone.
    pub(crate) fn choose(&mut self, entity: EntityHandle) {
        if self.entities != [entity] {
            self.entities.clear();
            self.entities.push(entity);
            self.changes += 1;
        }
    }

    /// `entities` chosen, each once, in place of what was.
    pub(crate) fn choose_all(&mut self, entities: Vec<EntityHandle>) {
        if self.entities != entities {
            self.entities = entities;
            self.changes += 1;
        }
    }

    /// `entity` chosen too: it leads.
    pub(crate) fn add(&mut self, entity: EntityHandle) {
        if self.lead() != Some(entity) {
            self.entities.retain(|held| *held != entity);
            self.entities.push(entity);
            self.changes += 1;
        }
    }

    /// `entity` chosen no more.
    pub(crate) fn take_out(&mut self, entity: EntityHandle) {
        let before = self.entities.len();
        self.entities.retain(|held| *held != entity);
        self.changes += u64::from(self.entities.len() != before);
    }

    /// Nothing chosen.
    pub(crate) fn clear(&mut self) {
        self.choose_all(Vec::new());
    }

    /// The entities under their new handles (`renamed`), those no longer there chosen no more.
    pub(crate) fn carry(&mut self, renamed: impl Fn(EntityHandle) -> Option<EntityHandle>) {
        self.choose_all(self.entities.iter().copied().filter_map(renamed).collect());
    }
}

/// The boxes of the entities chosen beside the one that leads, their centre and half size, as the
/// view outlines them: read again only when the choice or the world changed. Their room is kept.
#[derive(Debug, Default)]
pub(crate) struct OthersSeen {
    boxes: Vec<Solid>,
    /// The changes of the choice and of the world as last read; none while the world moves.
    read: Option<(u64, u64)>,
}

impl OthersSeen {
    /// The boxes, as last read.
    pub(crate) fn boxes(&self) -> &[Solid] {
        &self.boxes
    }

    /// Follows `selection` in `swarm`; whether they were read again.
    pub(crate) fn follow(&mut self, selection: &Selection, swarm: &Swarm) -> bool {
        let now = (!swarm.moving()).then(|| (selection.changes(), swarm.changes()));
        if now.is_some() && self.read == now {
            return false;
        }
        self.read = now;
        self.boxes.clear();
        let others = selection.others().iter();
        self.boxes
            .extend(others.filter_map(|other| swarm.look(*other)?.solid()));
        true
    }
}

#[cfg(test)]
mod tests {
    use t3dd_math::Vec3;

    use super::*;

    /// The boxes of the others are read again when one of them moves or the choice changes, and
    /// not at an image where nothing did. Fault posed: read at every image.
    #[test]
    fn the_boxes_of_the_others_are_read_again_only_after_a_change() {
        let (mut host, mut session) = crate::test_kit::opened(0);
        let [a, b] = [0, 1].map(|_| crate::test_kit::box_made(&mut host, &mut session));
        let (mut chosen, mut seen) = (Selection::default(), OthersSeen::default());
        chosen.choose(a);
        chosen.add(b);
        assert!(seen.follow(&chosen, &session.swarm));
        assert!(!seen.follow(&chosen, &session.swarm), "nothing changed");
        assert!(session.swarm.place(a, Vec3::X));
        assert!(seen.follow(&chosen, &session.swarm), "it moved");
        assert_eq!(
            seen.boxes()
                .iter()
                .map(|solid| solid.at)
                .collect::<Vec<_>>(),
            [Vec3::X]
        );
        chosen.take_out(a);
        assert!(seen.follow(&chosen, &session.swarm), "it is chosen no more");
        assert!(seen.boxes().is_empty());
    }

    fn entity(index: u32) -> EntityHandle {
        EntityHandle::from_raw(t3dd_base::RawHandle::new(index, std::num::NonZeroU32::MIN))
    }

    /// The last one chosen leads; one chosen again is held once; one taken out gives the lead to
    /// the one before; what changes nothing counts no change.
    #[test]
    fn the_last_one_chosen_leads_and_each_is_held_once() {
        let [a, b, c] = [1, 2, 3].map(entity);
        let mut chosen = Selection::default();
        chosen.choose(a);
        chosen.add(b);
        chosen.add(c);
        assert_eq!((chosen.lead(), chosen.others()), (Some(c), &[a, b][..]));
        chosen.add(a);
        assert_eq!(chosen.all(), [b, c, a], "held once");
        chosen.take_out(a);
        assert_eq!(chosen.lead(), Some(c));
        let changes = chosen.changes();
        chosen.take_out(a);
        chosen.add(c);
        assert_eq!(chosen.changes(), changes, "nothing changed");
        chosen.carry(|held| (held != b).then_some(held));
        assert_eq!(chosen.all(), [c]);
        chosen.clear();
        assert_eq!((chosen.lead(), chosen.others()), (None, &[][..]));
    }
}

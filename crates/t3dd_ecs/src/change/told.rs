//! The events of the structure of a world, one list per boundary (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
//! amendment 52 point 3): `World::tell_structure`, called by the loop of the frame at each
//! boundary, says what changed since it last said, in eight topics, one event per topic and
//! per boundary at most (`component.changed`: one per type that changed). Nothing is read when
//! nothing moved (three reads), nothing of a topic without a reader (one atomic read), and
//! nothing is allocated but the heads of the names of the types, made once per freeze of the
//! types; on a track paused that changed parents, also the set of the entities counted, for the
//! time of the telling.
//!
//! An event carries fixed words, never a list: the list itself is read by a command
//! (`world.change.list`, `entity.list {changed_since}`), from the first version the event
//! names. A window whose records the log lost says it (`gap` at 1), once: never a silence.
//!
//! A boundary may write again at the version it said already (a track paused, whose commands
//! are applied at the version of its last step; the end of a lot of service): the write is
//! noted where every write passes (`Stores::note_written`), type by type, the next telling says
//! it, and its window opens one version earlier so that the lists find it; a type is said again
//! only when it was written again; the records of the log are counted from the exact position
//! said last, never twice, a log borrowed at a telling keeping that position, and so are the
//! links to a parent written again at the version said. The first telling
//! says what the version 0 holds too: the records from the making of the world, the types
//! written at the version 0 (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md amendment 79 point 2).

use core::sync::atomic::Ordering;

use t3dd_base::{TickIndex, TrackId};
use t3dd_collections::BitSet;
use t3dd_command::{EventPayload, InvocationId, Registry, TopicDecl, TopicId};

use crate::change::WorldVersion;
use crate::change::log::LogMark;
use crate::commands::{
    COMPONENT_CHANGED, ENTITY_CREATED, ENTITY_DESTROYED, ENTITY_RELATED, ENTITY_REPARENTED,
    ENTITY_UNRELATED, IDENTITY_REFUSED, TYPES_RELOADED,
};
use crate::entity::EntityHandle;
use crate::entity::observer::{StructureKind, StructureRecord};
use crate::entity::world::World;
use crate::registry::ComponentKey;
use crate::registry::error::EcsError;
use crate::spatial::ParentLink;

/// The topics of the structure, in the order of `Told::topics`.
const TOPIC_DECLS: [&TopicDecl; TOPICS] = [
    &ENTITY_CREATED,
    &ENTITY_DESTROYED,
    &ENTITY_RELATED,
    &ENTITY_UNRELATED,
    &ENTITY_REPARENTED,
    &COMPONENT_CHANGED,
    &IDENTITY_REFUSED,
    &TYPES_RELOADED,
];

/// Fixed (format): the number of the topics of the structure.
const TOPICS: usize = 8;
/// Fixed (format): the topics said from the records of the log, the first four.
const LOG_TOPICS: usize = 4;
/// Fixed (format): the rank of `entity.created`.
const RANK_CREATED: usize = 0;
/// Fixed (format): the rank of `entity.destroyed`.
const RANK_DESTROYED: usize = 1;
/// Fixed (format): the rank of `entity.related`.
const RANK_RELATED: usize = 2;
/// Fixed (format): the rank of `entity.unrelated`.
const RANK_UNRELATED: usize = 3;
/// Fixed (format): the rank of `entity.reparented`.
const RANK_REPARENTED: usize = 4;
/// Fixed (format): the rank of `component.changed`.
const RANK_COMPONENT_CHANGED: usize = 5;
/// Fixed (format): the rank of `world.identity_refused`.
const RANK_IDENTITY_REFUSED: usize = 6;
/// Fixed (format): the rank of `world.types_reloaded`.
const RANK_TYPES_RELOADED: usize = 7;

/// The topics found in one registry: its number and its generation say it, so that a world
/// told to another registry looks them up again.
#[derive(Clone, Copy, Debug)]
struct FoundTopics {
    registry: u64,
    generation: u64,
    topics: [Option<TopicId>; TOPICS],
}

/// How far a world said its structure (`World::tell_structure`): its version and its news
/// said, the reloads of its types said, the topics found, and the heads of the names of its
/// types.
#[derive(Debug, Default)]
pub(crate) struct Told {
    /// The version of the world said last (`told_version`), `None` before the first call: the
    /// changes made at the version 0 of a world just made (a loader before its first step) are
    /// said too.
    version: Option<u64>,
    /// The mark in the log past the last record said: the records a boundary adds later at the
    /// version said are counted from it, never twice, and a loss is said once.
    position: LogMark,
    /// The news of its tally said last (`told_news`).
    news: u64,
    /// The outcomes of the reloads of its types said.
    reloads: u64,
    /// The topics of the last registry told to.
    found: Option<FoundTopics>,
    /// The freeze of the types whose heads `heads` holds.
    heads_of: Option<u64>,
    /// The head of the stable name of each type, by key: what `component.changed` names it by.
    heads: Box<[u64]>,
    /// The key of `spatial.parent` in that freeze, if it holds it.
    parent: Option<ComponentKey>,
    /// The walks of the log and of the marks of the parents, for the tests of their cost.
    #[cfg(test)]
    walks: Walks,
}

/// The walks a telling made, for the tests of their cost.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Walks {
    log: u32,
    parents: u32,
}

/// What the records of one kind said in a window: how many, the first and the last entity.
#[derive(Clone, Copy, Default)]
struct KindTally {
    count: u64,
    first: u64,
    last: u64,
}

impl KindTally {
    /// Counts the record of `entity`.
    fn note(&mut self, entity: EntityHandle) {
        let word = entity.raw().to_word();
        if self.count == 0 {
            self.first = word;
        }
        self.last = word;
        self.count = self.count.saturating_add(1);
    }

    /// The words of its event, for the window `from`..`to`, `gap` at 1 when records were lost.
    fn words(self, from: u64, to: u64, gap: u64) -> EventPayload {
        [from, to, self.count, self.first, self.last, gap]
    }
}

/// The rank among the topics of the log of a record of kind `kind`, if one says it.
fn log_topic(kind: StructureKind) -> Option<usize> {
    match kind {
        StructureKind::Create => Some(RANK_CREATED),
        StructureKind::Destroy => Some(RANK_DESTROYED),
        StructureKind::Relate => Some(RANK_RELATED),
        StructureKind::Unrelate => Some(RANK_UNRELATED),
        StructureKind::Add
        | StructureKind::Remove
        | StructureKind::LinkTarget
        | StructureKind::Replace => None,
    }
}

impl Told {
    /// The topics of `registry`: those found already when it is the registry told to last.
    fn topics(&mut self, registry: &Registry) -> [Option<TopicId>; TOPICS] {
        let number = registry.number();
        let generation = registry.generation();
        match self.found {
            Some(found) if found.registry == number && found.generation == generation => {
                found.topics
            }
            _ => {
                let topics = TOPIC_DECLS.map(|decl| registry.topic(decl.name));
                self.found = Some(FoundTopics {
                    registry: number,
                    generation,
                    topics,
                });
                topics
            }
        }
    }
}

impl World {
    /// Says what changed in the structure of the world since it last said, one event per topic
    /// that has readers (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md amendment 52 point 3), and returns the number of
    /// events emitted. Called at the end of node 1 of each step, after the commands of the
    /// boundary, whose version the step opened has passed, so that the window ends past them;
    /// for a track that plays no step, at the end of its lot of service. Three reads when
    /// neither the version of the world, nor the news of its tally moved, nor anything was
    /// written at the version said since it was said; one atomic read per topic without a
    /// reader; with readers, the records of the window once, the marks of the rows of
    /// `spatial.parent` when its version moved, one version per type. Nothing allocated but
    /// the heads of the names of the types, made at the first call after a freeze, and the set
    /// of the entities counted when parents were written again at the version said.
    pub fn tell_structure(&mut self, registry: &Registry, track: TrackId, tick: TickIndex) -> u32 {
        let version = self.version;
        let news = self.cells.tally.news.load(Ordering::Relaxed);
        let again = self.cells.stores.written_again();
        if self.told.version == Some(version) && news == self.told.news && !again {
            return 0;
        }
        // Written again at the version said, after it was said: the window opens one version
        // earlier, so that a list or a version compared finds what came after.
        let said = self.told.version.unwrap_or(0);
        let from = if again { said.saturating_sub(1) } else { said };
        let topics = self.told.topics(registry);
        let read = topics.map(|topic| topic.filter(|&topic| registry.subscribers(topic) > 0));
        let mut emitted = 0_u32;
        let mut emit = |topic: Option<TopicId>, words: EventPayload| {
            if let Some(topic) = topic
                && registry.emit(topic, track, tick, InvocationId::NONE, words)
            {
                emitted = emitted.saturating_add(1);
            }
        };
        if self.told.version != Some(version) || again {
            let at = self.told.position;
            self.tell_log(&read, (from, at), version, &mut emit);
            self.tell_reparented(
                read[RANK_REPARENTED],
                (from, said, again),
                (at, version),
                &mut emit,
            );
            self.tell_components(
                read[RANK_COMPONENT_CHANGED],
                (from, said, again),
                version,
                &mut emit,
            );
        }
        self.tell_refusals(read[RANK_IDENTITY_REFUSED], from, version, &mut emit);
        self.tell_reload(read[RANK_TYPES_RELOADED], &mut emit);
        self.told.version = Some(version);
        self.told.news = news;
        // A log read elsewhere, which the boundary never meets: the position said before is
        // kept, its records said at the next telling rather than lost.
        if let Ok(mark) = self.cells.log_mark() {
            self.told.position = mark;
        }
        self.cells.stores.mark_told(version);
        emitted
    }

    /// `entity.created`, `entity.destroyed`, `entity.related`, `entity.unrelated`: the records
    /// of the window, read once when one of them has a reader. A log read elsewhere, which the
    /// boundary never meets, says nothing.
    fn tell_log(
        &mut self,
        read: &[Option<TopicId>; TOPICS],
        (from, at): (u64, LogMark),
        to: u64,
        emit: &mut impl FnMut(Option<TopicId>, EventPayload),
    ) {
        let Some(wanted) = read.first_chunk::<LOG_TOPICS>() else {
            return;
        };
        if wanted.iter().all(Option::is_none) {
            return;
        }
        #[cfg(test)]
        {
            self.told.walks.log += 1;
        }
        let mut kinds = [KindTally::default(); LOG_TOPICS];
        // From the record past the last said; the first call from the version 0, the making
        // of the world included.
        let walked = self.cells.log_past(at, &mut |_, record: &StructureRecord| {
            if let Some(rank) = log_topic(record.kind())
                && let Some(kind) = kinds.get_mut(rank)
                && wanted.get(rank).is_some_and(Option::is_some)
            {
                kind.note(record.entity());
            }
            true
        });
        let Ok(lost) = walked else {
            return;
        };
        let gap = u64::from(lost);
        for (kind, &topic) in kinds.iter().zip(wanted) {
            if kind.count > 0 || gap > 0 {
                emit(topic, kind.words(from, to, gap));
            }
        }
    }

    /// `entity.reparented`: the rows whose link to their parent changed since it was last said,
    /// each once: those past the version `said` by their marks; those written again at that
    /// version, whose marks do not tell them from the rows said already, by the records of the
    /// log past `at`. Nothing read when the version of `spatial.parent` did not pass `said` and
    /// the type was not written again since it was said.
    fn tell_reparented(
        &mut self,
        topic: Option<TopicId>,
        (from, said, again): (u64, u64, bool),
        (at, to): (LogMark, u64),
        emit: &mut impl FnMut(Option<TopicId>, EventPayload),
    ) {
        if topic.is_none() {
            return;
        }
        self.know_types();
        let Some(parent) = self.told.parent else {
            return;
        };
        if !self.type_to_tell(parent, said, again) {
            return;
        }
        #[cfg(test)]
        {
            self.told.walks.parents += 1;
        }
        let mut rows = KindTally::default();
        let mut gap = 0;
        if again && self.cells.stores.type_written_again(parent) {
            // A log read elsewhere, which the boundary never meets, is a gap: never a silence.
            gap = self
                .note_reparented_again(parent, (said, at), &mut rows)
                .unwrap_or(1);
        }
        let walked = self
            .cells
            .changed_rows(parent, WorldVersion(said))
            .for_each(&mut |entity, _| rows.note(entity));
        if walked.is_ok() && (rows.count > 0 || gap > 0) {
            emit(topic, rows.words(from, to, gap));
        }
    }

    /// Counts in `rows` the rows whose link to their parent, of the key `parent`, was written
    /// at the version `said` by a record of the log from `at` on, each once, but those written
    /// after it too, which their marks give. 1 when the log lost records given since.
    fn note_reparented_again(
        &self,
        parent: ComponentKey,
        (said, at): (u64, LogMark),
        rows: &mut KindTally,
    ) -> Result<u64, EcsError> {
        let cells = &self.cells;
        let store = cells.stores.borrow_store(parent)?;
        let layouts = cells.stores.read_layouts()?;
        let entities = cells.entities()?;
        let holds_at_most_said = |entity: EntityHandle| -> Result<bool, EcsError> {
            let place = entities.locate(entity)?;
            let (block, offset) = layouts.block_of(place.archetype, place.row)?;
            let meta = store.chunk_meta(place.archetype, block)?;
            let row = usize::try_from(offset).map_err(|_| EcsError::NoSuchRow)?;
            Ok(meta.marks().row_version(row) <= said)
        };
        // Made on a track paused only, and for the time of this walk.
        let mut counted = BitSet::new();
        let lost = cells.log_past(at, &mut |version, record: &StructureRecord| {
            let links = match record.kind() {
                StructureKind::Create => true,
                StructureKind::Add | StructureKind::Replace => record.key() == Some(parent),
                _ => false,
            };
            let entity = record.entity();
            if links
                && version.0 == said
                // An entity gone since, or without a parent, has no link to say.
                && holds_at_most_said(entity).unwrap_or(false)
                && usize::try_from(entity.raw().index()).is_ok_and(|index| counted.insert(index))
            {
                rows.note(entity);
            }
            version.0 <= said
        })?;
        Ok(u64::from(lost))
    }

    /// `component.changed`: one event per type written since the version `said` was said, named
    /// by the head of its stable name: its version past `said`, or written again at or before
    /// it since (the first telling: at the version 0).
    fn tell_components(
        &mut self,
        topic: Option<TopicId>,
        (from, said, again): (u64, u64, bool),
        to: u64,
        emit: &mut impl FnMut(Option<TopicId>, EventPayload),
    ) {
        if topic.is_none() {
            return;
        }
        self.know_types();
        for (key, &head) in self.cells.types.keys().zip(self.told.heads.iter()) {
            if self.type_to_tell(key, said, again) {
                emit(topic, [head, from, to, 0, 0, 0]);
            }
        }
    }

    /// Whether the type of `key` was written since the version `said` was said: its version
    /// past it (one read), or its mark of a write again (`Stores::type_written_again`), read
    /// only when something was written again (`again`, read once per telling).
    fn type_to_tell(&self, key: ComponentKey, said: u64, again: bool) -> bool {
        let stores = &self.cells.stores;
        stores.type_version(key).is_ok_and(|version| version > said)
            || (again && stores.type_written_again(key))
    }

    /// `world.identity_refused`: the identities refused since the last event, with the first
    /// of them; the count said is kept whether a reader reads it or not, so that the first
    /// refusal kept is always one of the window.
    fn tell_refusals(
        &self,
        topic: Option<TopicId>,
        from: u64,
        to: u64,
        emit: &mut impl FnMut(Option<TopicId>, EventPayload),
    ) {
        let tally = &self.cells.tally;
        let refused = tally.identities_refused.load(Ordering::Relaxed);
        let told = tally.identity_told.load(Ordering::Relaxed);
        if refused == told {
            return;
        }
        let [entity, holder, system] = &tally.identity_first;
        emit(
            topic,
            [
                refused.saturating_sub(told),
                entity.load(Ordering::Relaxed),
                holder.load(Ordering::Relaxed),
                system.load(Ordering::Relaxed),
                from,
                to,
            ],
        );
        tally.identity_told.store(refused, Ordering::Relaxed);
    }

    /// `world.types_reloaded`: the outcome of the last reload of the types, once.
    fn tell_reload(
        &mut self,
        topic: Option<TopicId>,
        emit: &mut impl FnMut(Option<TopicId>, EventPayload),
    ) {
        let Ok(state) = self.cells.tally.types_reload.try_borrow() else {
            return;
        };
        if state.outcomes == self.told.reloads {
            return;
        }
        self.told.reloads = state.outcomes;
        if let Some(outcome) = state.last {
            emit(topic, outcome.words());
        }
    }

    /// The heads of the names of the types of the world and the key of `spatial.parent`, made
    /// again when the types are frozen again.
    fn know_types(&mut self) {
        let types = &self.cells.types;
        if self.told.heads_of == Some(types.stamp()) {
            return;
        }
        self.told.heads = types
            .keys()
            .map(|key| t3dd_collections::name_head(types.name_of(key)))
            .collect();
        self.told.parent = types.key_of::<ParentLink>();
        self.told.heads_of = Some(types.stamp());
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{TickIndex, TrackId};
    use t3dd_command::{Registry, SourceId};
    use t3dd_reflect::Reflect;

    use super::{RANK_COMPONENT_CHANGED, RANK_CREATED, RANK_REPARENTED, TOPIC_DECLS, Walks};
    use crate::change::step::next_test_time;
    use crate::change::{NodeSet, VersionRange};
    use crate::entity::world::World;
    use crate::registry::frozen::TypeRegistry;
    use crate::spatial::{GlobalPlacement, ParentLink, Placement, SPATIAL_TYPES};
    use crate::{Component, EntityHandle, ReflectedValues};

    /// A count of the tests.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "told.count")]
    struct Count(u32);

    /// The module of the tests.
    static TOLD: crate::ComponentSet = crate::component_set!(told: Count);

    /// A world of the spatial types and of the count, and a registry of the commands of the
    /// world.
    fn bench() -> Outcome<(World, Registry)> {
        let mut types = TypeRegistry::new();
        types.declare(&SPATIAL_TYPES);
        types.declare(&TOLD);
        let world = crate::test_support::test_world(types)?;
        let registry = t3dd_command::test_support::test_registry(
            &[&t3dd_command::CORE_SET, &crate::commands::SET],
            Vec::new(),
        )?;
        Ok((world, registry))
    }

    /// One step of the world, no node in it: its version moves.
    fn step(world: &mut World) -> Outcome {
        let step = VersionRange::after(world.version(), 1);
        world.open_step(step, next_test_time(world))?;
        world.written_in(step, &NodeSet::with_capacity(0));
        Ok(())
    }

    /// An entity placed at the root or under `parent`.
    fn spawn(world: &mut World, parent: Option<EntityHandle>) -> Outcome<EntityHandle> {
        let local = Placement::default();
        let global = GlobalPlacement::of_root(&local);
        Ok(match parent {
            Some(parent) => world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &local),
                (GlobalPlacement::DECL, &global),
                (ParentLink::DECL, &ParentLink { parent }),
            ]))?,
            None => world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &local),
                (GlobalPlacement::DECL, &global),
            ]))?,
        })
    }

    /// Says the structure of `world` to `registry` where the loop of the frame does: at the end
    /// of node 1 of a step, past the commands of the boundary.
    fn tell(world: &mut World, registry: &Registry) -> Outcome<u32> {
        let step = VersionRange::after(world.version(), 1);
        world.open_step(step, next_test_time(world))?;
        let emitted = world.tell_structure(registry, TrackId::MAIN, TickIndex(0));
        world.written_in(step, &NodeSet::with_capacity(0));
        Ok(emitted)
    }

    /// A reader of the topic of rank `rank` of `registry`, and its sorter.
    fn reader(
        registry: &Registry,
        rank: usize,
    ) -> Outcome<(t3dd_command::TopicId, t3dd_command::EventSorter)> {
        let decl = TOPIC_DECLS.get(rank).ok_or("a topic")?;
        let topic = registry.topic(decl.name).ok_or("the topic")?;
        registry
            .subscribe(SourceId::live(9), &[topic])
            .ok_or("a subscription")?;
        Ok((topic, registry.event_sorter().ok_or("the sorter")?))
    }

    /// The words of the events of `topic` sorted since `after`, and the last number read.
    fn said(
        registry: &Registry,
        sorter: &mut t3dd_command::EventSorter,
        topic: t3dd_command::TopicId,
        after: u64,
    ) -> (Vec<t3dd_command::EventPayload>, u64) {
        registry.sort_events(sorter);
        let read = registry.read_events(&[topic], after, 64);
        (
            read.events.iter().map(|event| event.payload).collect(),
            read.last,
        )
    }

    /// Written again at the version said (a track paused), only the type written again is
    /// said again, never every type of the version. Fault caught: `component.changed` said
    /// once more for each type of the version said.
    #[test]
    fn a_write_again_says_only_its_type_again() -> Outcome {
        let (mut world, registry) = bench()?;
        let (topic, mut sorter) = reader(&registry, RANK_COMPONENT_CHANGED)?;
        step(&mut world)?;
        spawn(&mut world, None)?;
        world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(1))]))?;
        world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        let (first, last) = said(&registry, &mut sorter, topic, 0);
        assert!(first.len() > 1, "every type written said: {first:?}");
        // The boundary writes `Count` again, at the version said.
        world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(2))]))?;
        assert_eq!(
            world.tell_structure(&registry, TrackId::MAIN, TickIndex(0)),
            1
        );
        let (again, _) = said(&registry, &mut sorter, topic, last);
        let head = t3dd_collections::name_head("told.count");
        assert_eq!(
            again.iter().map(|words| words[0]).collect::<Vec<_>>(),
            vec![head]
        );
        // Nothing more: the mark of the type cleared.
        assert_eq!(
            world.tell_structure(&registry, TrackId::MAIN, TickIndex(0)),
            0
        );
        Ok(())
    }

    /// A registry made where another one was, of the same generation, is another registry: its
    /// topics are looked up again. Fault caught: the ranks of the first told in the second.
    #[test]
    fn a_registry_made_in_the_place_of_another_is_looked_up_again() -> Outcome {
        let (world, first) = bench()?;
        // The topics of the world in another order than in the first.
        let second = t3dd_command::test_support::test_registry(
            &[&crate::commands::SET, &t3dd_command::CORE_SET],
            Vec::new(),
        )?;
        let of = |registry: &Registry| TOPIC_DECLS.map(|decl| registry.topic(decl.name));
        let (before, after) = (of(&first), of(&second));
        assert_ne!(
            before, after,
            "the two registries must number the topics otherwise"
        );
        assert_eq!(first.generation(), second.generation());
        let mut told = world.told;
        let mut place = first;
        let at = core::ptr::from_ref(&place).addr();
        assert_eq!(told.topics(&place), before);
        place = second;
        assert_eq!(core::ptr::from_ref(&place).addr(), at);
        assert_eq!(told.topics(&place), after);
        Ok(())
    }

    /// A track paused reparents again and again at one version: each event counts the rows
    /// changed since the one before, once each, whether they are born under a parent, given one,
    /// or given another twice; and the list read from its window holds them.
    #[test]
    fn reparented_counts_each_change_once() -> Outcome {
        let (mut world, registry) = bench()?;
        let (topic, mut sorter) = reader(&registry, RANK_REPARENTED)?;
        step(&mut world)?;
        let root = spawn(&mut world, None)?;
        let other = spawn(&mut world, None)?;
        world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        let key = world
            .types()
            .key_of_decl(ParentLink::DECL)
            .ok_or("the link")?;
        let mut last = 0;
        for round in 0..3 {
            let changed = match round {
                0 => vec![spawn(&mut world, Some(root))?],
                1 => {
                    world.insert_now(other, ParentLink { parent: root })?;
                    vec![other, spawn(&mut world, Some(root))?]
                }
                _ => {
                    let third = spawn(&mut world, None)?;
                    world.insert_now(other, ParentLink { parent: third })?;
                    world.insert_now(other, ParentLink { parent: root })?;
                    vec![other]
                }
            };
            world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
            let (events, read) = said(&registry, &mut sorter, topic, last);
            last = read;
            let [[from, to, rows, first, last_row, gap]] = events[..] else {
                return Err("one event per telling".into());
            };
            let words = |at: Option<&EntityHandle>| at.map(|entity| entity.raw().to_word());
            assert_eq!(rows, u64::try_from(changed.len())?, "round {round}");
            assert_eq!((to, gap), (world.version().0, 0));
            assert_eq!(Some(first), words(changed.first()));
            assert_eq!(Some(last_row), words(changed.last()));
            let mut listed = Vec::new();
            world
                .changed_rows(key, crate::change::WorldVersion(from))
                .for_each(&mut |entity, _| listed.push(entity))?;
            assert!(changed.iter().all(|entity| listed.contains(entity)));
        }
        // The track plays again: what the pause said is not said once more, a row written again
        // at the version said and one of the step are.
        let parent = spawn(&mut world, None)?;
        world.insert_now(other, ParentLink { parent })?;
        step(&mut world)?;
        spawn(&mut world, Some(root))?;
        world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        let (events, _) = said(&registry, &mut sorter, topic, last);
        assert_eq!(events.iter().map(|words| words[2]).collect::<Vec<_>>(), [2]);
        Ok(())
    }

    /// On a track paused, what the log could not take, read elsewhere, is a gap of the topic of
    /// rank `rank`, said once: the change after it is counted without one, and a second loss at
    /// the same version is said again.
    fn a_loss_is_a_gap_said_once(rank: usize) -> Outcome {
        let (mut world, registry) = bench()?;
        let (topic, mut sorter) = reader(&registry, rank)?;
        step(&mut world)?;
        let root = spawn(&mut world, None)?;
        world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        let (_, mut last) = said(&registry, &mut sorter, topic, 0);
        for lost in [true, false, false, true, false] {
            let cells = std::sync::Arc::clone(&world.cells);
            let held = lost.then(|| cells.log.try_borrow().map_err(|_| "the log"));
            let held = held.transpose()?;
            spawn(&mut world, Some(root))?;
            drop(held);
            world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
            let (events, read) = said(&registry, &mut sorter, topic, last);
            last = read;
            let counted: Vec<_> = events.iter().map(|words| (words[2], words[5])).collect();
            assert_eq!(counted, [(u64::from(!lost), u64::from(lost))]);
        }
        Ok(())
    }

    /// Fault caught: `entity.created` silent about creations lost, or saying their gap again at
    /// each change until the next step.
    #[test]
    fn creations_the_log_could_not_take_are_a_gap_said_once() -> Outcome {
        a_loss_is_a_gap_said_once(RANK_CREATED)
    }

    /// Fault caught: `entity.reparented` silent about parents lost, or saying their gap again at
    /// each change until the next step.
    #[test]
    fn parents_the_log_could_not_take_are_a_gap_said_once() -> Outcome {
        a_loss_is_a_gap_said_once(RANK_REPARENTED)
    }

    /// The first telling says what the version 0 holds: a type written by a loader before the
    /// first step. Fault caught: the window of the types opened past the version 0.
    #[test]
    fn the_first_telling_says_the_version_zero() -> Outcome {
        let (mut world, registry) = bench()?;
        let (topic, mut sorter) = reader(&registry, RANK_COMPONENT_CHANGED)?;
        assert_eq!(world.version(), crate::change::WorldVersion(0));
        world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(1))]))?;
        world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        let (first, _) = said(&registry, &mut sorter, topic, 0);
        let head = t3dd_collections::name_head("told.count");
        assert!(
            first.iter().any(|words| words[0] == head),
            "`told.count` said: {first:?}"
        );
        Ok(())
    }

    /// A telling that meets the log borrowed keeps the position said before: the records it
    /// could not read are said at the next telling. Fault caught: the position moved to the
    /// version of the telling, the records before it lost.
    #[test]
    fn a_log_borrowed_at_a_telling_loses_nothing() -> Outcome {
        let (mut world, registry) = bench()?;
        let (topic, mut sorter) = reader(&registry, RANK_CREATED)?;
        step(&mut world)?;
        world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        let (_, last) = said(&registry, &mut sorter, topic, 0);
        world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(1))]))?;
        step(&mut world)?;
        let cells = std::sync::Arc::clone(&world.cells);
        let held = cells.log.try_borrow().map_err(|_| "the log")?;
        world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        drop(held);
        drop(cells);
        step(&mut world)?;
        world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        let (created, _) = said(&registry, &mut sorter, topic, last);
        let counts: Vec<u64> = created.iter().map(|words| words[2]).collect();
        assert_eq!(counts, vec![1], "the creation said once");
        Ok(())
    }

    #[test]
    fn no_reader_no_work() -> Outcome {
        let (mut world, registry) = bench()?;
        step(&mut world)?;
        world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(1))]))?;
        let parent = spawn(&mut world, None)?;
        spawn(&mut world, Some(parent))?;
        step(&mut world)?;
        assert_eq!(tell(&mut world, &registry)?, 0);
        assert_eq!(
            world.told.walks,
            Walks::default(),
            "neither the log nor a mark read"
        );
        // Again: no reader, nothing read.
        assert_eq!(tell(&mut world, &registry)?, 0);
        assert_eq!(world.told.walks, Walks::default());
        Ok(())
    }

    #[test]
    fn reparented_reads_nothing_when_no_parent_changed() -> Outcome {
        let (mut world, registry) = bench()?;
        let (topic, mut sorter) = reader(&registry, RANK_REPARENTED)?;
        step(&mut world)?;
        let parent = spawn(&mut world, None)?;
        let child = spawn(&mut world, Some(parent))?;
        step(&mut world)?;
        assert_eq!(tell(&mut world, &registry)?, 1);
        let (first, last) = said(&registry, &mut sorter, topic, 0);
        let words = first.first().ok_or("an event")?;
        assert_eq!(first.len(), 1);
        assert_eq!((words[2], words[3]), (1, child.raw().to_word()));
        assert_eq!(world.told.walks.parents, 1);
        // Another type changed: the version of the parents did not move, nothing read.
        world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(2))]))?;
        step(&mut world)?;
        assert_eq!(tell(&mut world, &registry)?, 0);
        assert_eq!(world.told.walks.parents, 1, "no mark of the parents read");
        assert!(said(&registry, &mut sorter, topic, last).0.is_empty());
        // A parent changed again: its rows read by their marks, the event emitted, nothing
        // allocated.
        spawn(&mut world, Some(parent))?;
        let step = VersionRange::after(world.version(), 1);
        world.open_step(step, next_test_time(&world))?;
        let mut emitted = 0;
        let allocations = allocation_counter::measure(|| {
            emitted = world.tell_structure(&registry, TrackId::MAIN, TickIndex(0));
        })
        .count_total;
        world.written_in(step, &NodeSet::with_capacity(0));
        assert_eq!((emitted, allocations), (1, 0));
        Ok(())
    }
}

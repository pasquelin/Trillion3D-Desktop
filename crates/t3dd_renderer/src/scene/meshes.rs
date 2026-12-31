//! The meshes a scene names: each source once, whatever the instances that share it, its place in
//! the table of the card, its state, its users
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.7).
//! A source met for the first time is listed to be built in the background; until then its record
//! on the card holds no meshlet, so its instances draw nothing, and are counted.

use t3dd_base::{ErrorCode, HasErrorCode, NameKey};
use t3dd_collections::FastMap;
use t3dd_ecs::SameBits as _;

use crate::component::MeshShape;
use crate::scene::at;
use crate::scene::delta::{MeshKey, NONE, SourceKind};
use crate::scene::named::NamedMeshes;
use crate::scene::slots::SlotAllocator;
use crate::shaders::generated::MeshRecord;

/// Fixed (structure): how often a mesh is listed to be sent, most of the time: when it enters, then
/// when it is built.
const LISTINGS: usize = 2;

/// Where a mesh is on its way to the card.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MeshState {
    /// A mesh asset, which the assets do not give yet.
    NotLoaded,
    /// A name no command registered.
    Unregistered,
    /// A shape to build, in the background.
    Wanted(MeshShape),
    /// This shape is being built, or its geometry is on its way to the card.
    Building(MeshShape),
    /// On the card.
    Ready,
    /// Not built, and why.
    Failed(ErrorCode),
}

/// What the card has of a mesh once its geometry is there.
#[derive(Clone, Copy, Debug, Default)]
pub struct MeshOnCard {
    /// What the shaders read of it.
    pub record: MeshRecord,
    /// The triangles of its finest level.
    pub triangles: u32,
    /// The bytes of its geometry.
    pub bytes: u64,
}

/// One mesh of the table.
#[derive(Clone, Copy, Debug)]
pub struct MeshEntry {
    /// The source it comes from.
    pub key: MeshKey,
    /// Its state.
    pub state: MeshState,
    /// What the card reads of it.
    pub record: MeshRecord,
    /// The triangles of its finest level; zero before it is on the card.
    pub triangles: u32,
    /// The bytes of its geometry on the card; zero before it is there.
    pub bytes: u64,
    /// The instances that name it, one more for a name registered.
    pub users: u32,
    /// The name it is registered under, the shape registered, and the revision of the names that asked it.
    registered: Option<(NameKey, MeshShape, u64)>,
    /// Whether it is listed among those nobody uses.
    idle: bool,
}

impl MeshEntry {
    /// The name it is registered under.
    pub fn name(&self) -> Option<NameKey> {
        self.registered.map(|(name, ..)| name)
    }

    /// The instances that name it.
    pub fn instances(&self) -> u32 {
        self.users
            .saturating_sub(u32::from(self.registered.is_some()))
    }

    /// Whether the build of `work` is the one it waits for: a name may have been given another
    /// shape since.
    pub fn is_built_from(&self, work: &MeshWork) -> bool {
        // By their bits: a shape that is not a number is refused like any other, and its place given
        // back.
        matches!(&self.state, MeshState::Building(shape) if shape.same_bits(&work.shape))
    }

    /// Whether nobody uses it any more and it is not listed as such yet: it is from now on.
    fn becomes_idle(&mut self) -> bool {
        let becomes = self.users == 0 && !self.idle;
        self.idle |= becomes;
        becomes
    }
}

/// Why a name was not registered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegisterRefused {
    /// The table is full until the next point of service: asked again there.
    Full,
    /// Another name has the same fingerprint: the instances of both would show one mesh.
    SameFingerprint {
        /// That name.
        held: NameKey,
    },
}

impl HasErrorCode for RegisterRefused {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Full => crate::codes::MESH_TABLE_FULL,
            Self::SameFingerprint { .. } => crate::codes::MESH_NAME_FINGERPRINT,
        }
    }
}

/// A mesh handed to the background: its place, and the shape to build.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MeshWork {
    /// Its place in the table.
    pub mesh: u32,
    /// What to build.
    pub shape: MeshShape,
}

/// The table of the meshes of a scene. No allocation while an image is made: a source past its
/// room waits for the next point of service.
#[derive(Debug, Default)]
pub struct MeshTable {
    ranks: FastMap<MeshKey, u32>,
    entries: Vec<Option<MeshEntry>>,
    places: SlotAllocator,
    /// The places that ask a build.
    wanted: Vec<u32>,
    /// The places nobody uses any more.
    idle: Vec<u32>,
    /// The places whose record the card does not have yet.
    changed: Vec<u32>,
    /// How many of them the image under way carries, the first ones.
    written: usize,
    /// The sources that found no place since the last point of service.
    refused: u32,
    /// The searches of a source among the keys, all together.
    searches: u64,
    /// Raised each time a mesh enters, leaves or changes its state.
    revision: u64,
    /// Raised each time a record is to be sent.
    records_revision: u64,
}

impl MeshTable {
    /// The meshes there is room for.
    pub fn capacity(&self) -> u32 {
        self.places.capacity()
    }

    /// The meshes held.
    pub fn len(&self) -> u32 {
        self.places.held()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The sources refused for want of room since the last growth.
    pub fn refused(&self) -> u32 {
        self.refused
    }

    /// The searches of a source among the keys, since the start.
    pub fn searches(&self) -> u64 {
        self.searches
    }

    /// Raised each time a mesh enters, leaves or changes its state.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Raised each time a record is to be sent: a build asked, or refused, tells the card nothing.
    pub fn records_revision(&self) -> u64 {
        self.records_revision
    }

    /// The mesh at `mesh`.
    pub fn get(&self, mesh: u32) -> Option<&MeshEntry> {
        self.entries.get(at(mesh))?.as_ref()
    }

    /// Every mesh held, with its place.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &MeshEntry)> {
        (0_u32..)
            .zip(&self.entries)
            .filter_map(|(mesh, entry)| Some((mesh, entry.as_ref()?)))
    }

    /// Grows to `capacity` meshes, the room of every list with them. Off the image.
    pub fn grow(&mut self, capacity: u32) {
        self.places.grow(capacity);
        let room = at(self.places.capacity());
        self.ranks.reserve(room.saturating_sub(self.ranks.len()));
        self.entries
            .reserve_exact(room.saturating_sub(self.entries.len()));
        self.entries.resize(room, None);
        for list in [&mut self.wanted, &mut self.idle] {
            list.reserve_exact(room.saturating_sub(list.len()));
        }
        let sends = room.saturating_mul(LISTINGS);
        self.changed
            .reserve_exact(sends.saturating_sub(self.changed.len()));
        self.refused = 0;
    }

    /// The place of the mesh of `key`, one more instance naming it: found, or entered and listed
    /// to be built. `NONE` when the table is full: counted, and asked again after the growth.
    pub fn acquire(&mut self, key: MeshKey) -> u32 {
        self.searches = self.searches.wrapping_add(1);
        let mesh = match self.ranks.get(&key) {
            Some(mesh) => *mesh,
            None => match self.enter(key) {
                Some(mesh) => mesh,
                None => {
                    self.refused = self.refused.saturating_add(1);
                    return NONE;
                }
            },
        };
        if let Some(Some(entry)) = self.entries.get_mut(at(mesh)) {
            entry.users = entry.users.saturating_add(1);
        }
        mesh
    }

    /// One instance fewer names `mesh`: nobody left, it is listed to leave at the next point of
    /// service, unless one names it again by then.
    pub fn release(&mut self, mesh: u32) {
        let Some(Some(entry)) = self.entries.get_mut(at(mesh)) else {
            return;
        };
        entry.users = entry.users.saturating_sub(1);
        if entry.becomes_idle() {
            self.idle.push(mesh);
        }
    }

    /// Enters `key`, used by nobody yet.
    fn enter(&mut self, key: MeshKey) -> Option<u32> {
        let mesh = self.places.take()?;
        let state = match key.kind {
            SourceKind::Asset => MeshState::NotLoaded,
            SourceKind::Named => MeshState::Unregistered,
            SourceKind::Shape => key
                .shape()
                .map_or(MeshState::Unregistered, MeshState::Wanted),
        };
        if let Some(entry) = self.entries.get_mut(at(mesh)) {
            *entry = Some(MeshEntry {
                key,
                state,
                record: MeshRecord::default(),
                triangles: 0,
                bytes: 0,
                users: 0,
                registered: None,
                idle: false,
            });
        }
        self.ranks.insert(key, mesh);
        if matches!(state, MeshState::Wanted(_)) {
            self.wanted.push(mesh);
        }
        self.changed.push(mesh);
        self.revision = self.revision.wrapping_add(1);
        self.records_revision = self.records_revision.wrapping_add(1);
        Some(mesh)
    }

    /// Registers `shape` under `name`, or gives the name another shape. The same shape whose build
    /// failed is built again when `asked`, the revision of the names that asked it, is another one. Its
    /// place. Off the image.
    ///
    /// # Errors
    ///
    /// The table full; another name of the same fingerprint, nothing changed.
    pub fn register(
        &mut self,
        name: NameKey,
        shape: MeshShape,
        asked: u64,
    ) -> Result<u32, RegisterRefused> {
        self.register_at(MeshKey::of_name(name), name, (shape, asked))
    }

    /// The same, the fingerprint of the name being `key`.
    fn register_at(
        &mut self,
        key: MeshKey,
        name: NameKey,
        (shape, asked): (MeshShape, u64),
    ) -> Result<u32, RegisterRefused> {
        let held = self.ranks.get(&key).copied();
        let mesh = match held {
            Some(mesh) => mesh,
            None => match self.enter(key) {
                Some(mesh) => mesh,
                None => {
                    self.refused = self.refused.saturating_add(1);
                    return Err(RegisterRefused::Full);
                }
            },
        };
        let entry = self
            .entries
            .get_mut(at(mesh))
            .and_then(Option::as_mut)
            .ok_or(RegisterRefused::Full)?;
        match entry.registered {
            Some((held, ..)) if held != name => {
                return Err(RegisterRefused::SameFingerprint { held });
            }
            Some((_, held, before))
                if held.same_bits(&shape)
                    && (before == asked || !matches!(entry.state, MeshState::Failed(_))) =>
            {
                entry.registered = Some((name, shape, asked));
                return Ok(mesh);
            }
            Some(_) => {}
            None => entry.users = entry.users.saturating_add(1),
        }
        // Wanted already, it is listed. One listed twice, its name forgotten then given again, is
        // handed once: being built then, it is no longer wanted.
        let listed = matches!(entry.state, MeshState::Wanted(_));
        entry.registered = Some((name, shape, asked));
        entry.state = MeshState::Wanted(shape);
        self.revision = self.revision.wrapping_add(1);
        if !listed {
            self.wanted.push(mesh);
        }
        Ok(mesh)
    }

    /// Registers the names of `names`, and forgets those it holds no more, `gone` told the place of
    /// each: the instances that name one draw nothing from then on. Whether every name has its
    /// place. Off the image.
    pub fn follow_names(&mut self, names: &NamedMeshes, mut gone: impl FnMut(u32)) -> bool {
        for mesh in 0..self.places.reached() {
            let Some(Some(entry)) = self.entries.get_mut(at(mesh)) else {
                continue;
            };
            if entry
                .registered
                .is_none_or(|(name, ..)| names.get(name).is_some())
            {
                continue;
            }
            entry.registered = None;
            entry.state = MeshState::Unregistered;
            entry.record = MeshRecord::default();
            (entry.triangles, entry.bytes) = (0, 0);
            self.changed.push(mesh);
            self.revision = self.revision.wrapping_add(1);
            self.records_revision = self.records_revision.wrapping_add(1);
            gone(mesh);
            self.release(mesh);
        }
        let before = self.refused;
        for (name, shape, asked) in names.iter() {
            // Two names of one fingerprint are refused where they are registered.
            let _ = self.register(name, shape, asked);
        }
        // The same names, asked again until they have a place, ask no more room each time.
        let unplaced = self.refused.saturating_sub(before);
        self.refused = before.max(unplaced);
        unplaced == 0
    }

    /// Hands the meshes to build to `f`, each now being built. Off the image.
    pub fn take_wanted(&mut self, mut f: impl FnMut(MeshWork)) {
        for mesh in self.wanted.drain(..) {
            if let Some(Some(entry)) = self.entries.get_mut(at(mesh))
                && let MeshState::Wanted(shape) = entry.state
            {
                entry.state = MeshState::Building(shape);
                self.revision = self.revision.wrapping_add(1);
                f(MeshWork { mesh, shape });
            }
        }
    }

    /// The build of `mesh` ended: its record once its geometry is on the card, or why it was not
    /// built. Whether the place still waits for it. Off the image.
    pub fn built(&mut self, mesh: u32, end: Result<MeshOnCard, ErrorCode>) -> bool {
        let Some(Some(entry)) = self.entries.get_mut(at(mesh)) else {
            return false;
        };
        if !matches!(entry.state, MeshState::Building(_)) {
            return false;
        }
        match end {
            Ok(there) => {
                entry.state = MeshState::Ready;
                entry.record = there.record;
                entry.triangles = there.triangles;
                entry.bytes = there.bytes;
                self.changed.push(mesh);
                self.records_revision = self.records_revision.wrapping_add(1);
            }
            Err(code) => entry.state = MeshState::Failed(code),
        }
        self.revision = self.revision.wrapping_add(1);
        // Nobody named it while it was built: it leaves at the next point of service.
        if entry.becomes_idle() {
            self.idle.push(mesh);
        }
        true
    }

    /// The meshes nobody named again leave: their places rest until the card is done with
    /// `image`, and `f` is told each, to give its geometry back. Off the image.
    pub fn retire_idle(&mut self, image: u64, mut f: impl FnMut(u32, &MeshEntry)) {
        for mesh in self.idle.drain(..) {
            let Some(place) = self.entries.get_mut(at(mesh)) else {
                continue;
            };
            let Some(entry) = place else { continue };
            entry.idle = false;
            // A build under way ends in its place: it leaves at a later point of service.
            if entry.users > 0 || matches!(entry.state, MeshState::Building(_)) {
                continue;
            }
            f(mesh, entry);
            self.ranks.remove(&entry.key);
            *place = None;
            self.revision = self.revision.wrapping_add(1);
            self.places.give_back(mesh, image);
        }
    }

    /// The card is done with the images up to `image`, included.
    pub fn release_through(&mut self, image: u64) {
        self.places.release_through(image);
    }

    /// The records to send, each with its place.
    pub fn changed(&self) -> impl Iterator<Item = (u32, MeshRecord)> + '_ {
        self.changed.iter().map(|mesh| {
            let record = self.get(*mesh).map(|entry| entry.record);
            (*mesh, record.unwrap_or_default())
        })
    }

    /// The records marked are with the card.
    pub fn sent(&mut self) {
        let written = core::mem::take(&mut self.written).min(self.changed.len());
        self.changed.drain(..written);
    }

    /// The image under way carries the records to send as they are now.
    pub fn note_written(&mut self) {
        self.written = self.changed.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::MeshSource;

    fn key(radius: f32) -> MeshKey {
        MeshKey::of(&MeshSource::Shape(MeshShape::sphere(radius)))
    }

    fn table(capacity: u32) -> MeshTable {
        let mut table = MeshTable::default();
        table.grow(capacity);
        table
    }

    /// Two instances of one shape share one mesh, built once. Fault to see failing: a source
    /// entered without a search of its key.
    #[test]
    fn two_instances_share_one_mesh() {
        let mut meshes = table(8);
        let first = meshes.acquire(key(1.0));
        assert_eq!(meshes.acquire(key(1.0)), first);
        assert_ne!(meshes.acquire(key(2.0)), first);
        let mut works = Vec::new();
        meshes.take_wanted(|work| works.push(work.mesh));
        assert_eq!(works.len(), 2);
        assert_eq!(meshes.get(first).map(|entry| entry.users), Some(2));
    }

    /// A mesh being built has no meshlet on the card; built, its record goes there. Fault to see
    /// failing: the record not listed at the end of the build.
    #[test]
    fn a_mesh_reaches_the_card_once_built() {
        let mut meshes = table(8);
        let mesh = meshes.acquire(key(1.0));
        assert_eq!(
            meshes.changed().collect::<Vec<_>>(),
            [(mesh, MeshRecord::default())]
        );
        meshes.note_written();
        meshes.sent();
        meshes.take_wanted(|_| ());
        let record = MeshRecord {
            meshlet_count: 3,
            ..MeshRecord::default()
        };
        let there = MeshOnCard {
            record,
            triangles: 40,
            bytes: 0,
        };
        assert!(meshes.built(mesh, Ok(there)));
        assert_eq!(meshes.get(mesh).map(|entry| entry.triangles), Some(40));
        assert_eq!(meshes.changed().collect::<Vec<_>>(), [(mesh, record)]);
        // The end of a build nobody waits for changes nothing.
        assert!(!meshes.built(mesh, Ok(MeshOnCard::default())));
    }

    /// A shape whose size is not a number is refused as any other, not awaited for ever. Fault to see
    /// failing: the shapes compared as numbers.
    #[test]
    fn the_build_of_a_shape_that_is_not_a_number_ends() {
        let mut meshes = table(8);
        let mesh = meshes.acquire(key(f32::NAN));
        let mut works = Vec::new();
        meshes.take_wanted(|work| works.push(work));
        assert_eq!(works.len(), 1);
        let entry = meshes.get(mesh);
        assert!(entry.is_some_and(|entry| entry.is_built_from(&works[0])));
    }

    /// A build asked, then refused, tells the card nothing: the steps kept for it are let go. Fault to
    /// see failing: one number for the states and for the records.
    #[test]
    fn a_build_under_way_tells_the_card_nothing() {
        let mut meshes = table(8);
        let mesh = meshes.acquire(key(1.0));
        let (states, records) = (meshes.revision(), meshes.records_revision());
        meshes.take_wanted(|_| ());
        assert!(meshes.built(mesh, Err(crate::codes::MESH_BUILD_LOST)));
        assert_ne!(meshes.revision(), states);
        assert_eq!(meshes.records_revision(), records);
    }

    /// A mesh nobody names leaves, unless one names it again before the point of service. Fault
    /// to see failing: the users not read again when the idle ones leave.
    #[test]
    fn a_mesh_leaves_with_its_last_user() {
        let mut meshes = table(1);
        let mesh = meshes.acquire(key(1.0));
        meshes.take_wanted(|_| ());
        assert!(meshes.built(mesh, Ok(MeshOnCard::default())));
        meshes.release(mesh);
        assert_eq!(meshes.acquire(key(1.0)), mesh);
        meshes.retire_idle(1, |_, _| ());
        assert_eq!(meshes.len(), 1);
        meshes.release(mesh);
        meshes.retire_idle(1, |_, _| ());
        assert!(meshes.is_empty());
        // Its place rests: another source finds none, and is counted.
        assert_eq!(meshes.acquire(key(2.0)), NONE);
        assert_eq!(meshes.refused(), 1);
        meshes.release_through(1);
        assert_eq!(meshes.acquire(key(2.0)), mesh);
    }

    /// Two names of one fingerprint never share a mesh; one name takes another shape. Fault to see
    /// failing: the name not compared, the second one replacing the shape of the first.
    #[test]
    fn a_name_of_the_same_fingerprint_is_refused() {
        let (Ok(first), Ok(second)) = (NameKey::new("rock"), NameKey::new("tree")) else {
            panic!("two names");
        };
        let mut table = MeshTable::default();
        table.grow(4);
        let key = MeshKey::of_name(first);
        let shape = MeshShape::sphere(1.0);
        let Ok(mesh) = table.register(first, shape, 0) else {
            panic!("a name in an empty table");
        };
        assert_eq!(
            table.register_at(key, second, (MeshShape::sphere(2.0), 0)),
            Err(RegisterRefused::SameFingerprint { held: first })
        );
        assert_eq!(
            table.get(mesh).map(|entry| entry.state),
            Some(MeshState::Wanted(shape))
        );
        assert_eq!(table.register(first, MeshShape::sphere(3.0), 0), Ok(mesh));
        assert_eq!(table.get(mesh).map(|entry| entry.users), Some(1));
    }

    /// A scene takes the names there are, once each whatever the points of service, and lets go one
    /// taken away: an instance that names it draws nothing, and its place stays while one does.
    /// Faults to see failing: the mesh built again at each point of service; the record of the card
    /// left as it was; a name without a place counted once more at each point of service.
    #[test]
    fn a_scene_follows_the_names_registered() {
        let Ok(name) = NameKey::new("rock") else {
            panic!("a name");
        };
        let mut names = NamedMeshes::default();
        assert_eq!(names.set(name, MeshShape::sphere(1.0)), Ok(()));
        let mut full = MeshTable::default();
        for _ in 0..3 {
            assert!(!full.follow_names(&names, |_| ()), "no room yet");
            assert_eq!(full.refused(), 1, "one name asks one place");
        }
        let mut meshes = table(4);
        assert!(meshes.follow_names(&names, |_| ()));
        let mesh = meshes.acquire(MeshKey::of_name(name));
        meshes.take_wanted(|_| ());
        let there = MeshOnCard {
            record: MeshRecord {
                meshlet_count: 3,
                ..MeshRecord::default()
            },
            triangles: 40,
            bytes: 64,
        };
        assert!(meshes.built(mesh, Ok(there)));
        assert!(meshes.follow_names(&names, |_| ()));
        assert_eq!(
            meshes.get(mesh).map(|entry| (entry.state, entry.users)),
            Some((MeshState::Ready, 2))
        );
        // The name is not one of the instances. Fault to see failing: counted as one.
        assert_eq!(meshes.get(mesh).map(MeshEntry::instances), Some(1));
        meshes.note_written();
        meshes.sent();
        assert_eq!(names.remove(name), Some(MeshShape::sphere(1.0)));
        let mut gone = Vec::new();
        assert!(meshes.follow_names(&names, |mesh| gone.push(mesh)));
        assert_eq!(gone, [mesh]);
        assert_eq!(
            meshes.changed().collect::<Vec<_>>(),
            [(mesh, MeshRecord::default())]
        );
        assert_eq!(
            meshes.get(mesh).map(|entry| (entry.state, entry.users)),
            Some((MeshState::Unregistered, 1))
        );
        meshes.release(mesh);
        meshes.retire_idle(1, |_, _| ());
        assert!(meshes.is_empty());
    }

    /// A shape whose build failed is built again when it is asked again, and then alone: another name
    /// that comes tries nothing. So is one whose name is taken away then given again before the scene
    /// looks. Faults to see failing: the state left failed; the build tried again at each change of the
    /// names; the number that asks counted by name, which starts again with it.
    #[test]
    fn a_failed_mesh_is_built_again_once_asked_again() {
        let (Ok(rock), Ok(tree)) = (NameKey::new("rock"), NameKey::new("tree")) else {
            panic!("two names");
        };
        let mut names = NamedMeshes::default();
        assert_eq!(names.set(rock, MeshShape::sphere(1.0)), Ok(()));
        let mut meshes = table(4);
        assert!(meshes.follow_names(&names, |_| ()));
        let mesh = meshes.acquire(MeshKey::of_name(rock));
        let works = |meshes: &mut MeshTable| {
            let mut works = Vec::new();
            meshes.take_wanted(|work| works.push(work.mesh));
            works
        };
        assert_eq!(works(&mut meshes), [mesh]);
        assert!(meshes.built(mesh, Err(crate::codes::MESH_INVALID)));
        assert_eq!(names.set(tree, MeshShape::sphere(2.0)), Ok(()));
        assert!(meshes.follow_names(&names, |_| ()));
        assert!(!works(&mut meshes).contains(&mesh));
        assert!(names.remove(rock).is_some());
        assert_eq!(names.set(rock, MeshShape::sphere(1.0)), Ok(()));
        assert!(meshes.follow_names(&names, |_| ()));
        assert_eq!(works(&mut meshes), [mesh]);
        assert!(meshes.built(mesh, Err(crate::codes::MESH_INVALID)));
        assert_eq!(names.ask(rock, MeshShape::sphere(1.0)), Ok(()));
        assert!(meshes.follow_names(&names, |_| ()));
        assert_eq!(works(&mut meshes), [mesh]);
    }
}

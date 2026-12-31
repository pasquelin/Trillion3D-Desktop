//! The scene as the card holds it: its table, the places of the entities, the meshes, the blocks of
//! slots, the waiting places, the geometry
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.5,
//! §3.7).
//!
//! The arrays are named together by a **generation**. A growth makes the next one, off the image:
//! the blocks and the geometry are shared, only what grew is new, its whole content written by the
//! processor from the model. The contributions declared again send it; once the card has all of it,
//! the next generation becomes the current one and the scene takes its new room. Until then the
//! scene keeps its room: nothing is written where the card has nothing.

use std::sync::Arc;

use t3dd_alloc::MemoryAccount;
use t3dd_base::Nanos;
use t3dd_collections::NameId;
use t3dd_frame::publish::TransformRecord;
use t3dd_geometry::BuiltMesh;
use t3dd_gpu::{GpuDevice, GpuError};

use crate::scene::array::{ArrayTag, ArrayWriter, CardArray, Cut, Lost, Taken};
use crate::scene::meshes::MeshOnCard;
use crate::scene::model::{
    Growth, POSITION_BYTES, ROTATION_SCALE_BYTES, SceneModel, SceneRoom, WORD_BYTES,
};
use crate::scene::retry::{Retry, RetryWaits};
use crate::scene::{at, headroom};
use crate::shaders::generated::{InstanceRecord, MeshRecord, SceneTable};

/// The bytes of a shared structure.
pub(crate) fn bytes_of<T>() -> u64 {
    t3dd_base::saturated_u64(size_of::<T>())
}

/// What names the arrays, and how large the fixed ones are.
#[derive(Clone, Copy, Debug)]
pub struct CardSetup {
    /// The account of the arrays, `render.scene.card`.
    pub scene: MemoryAccount,
    /// The account of the geometry, `render.scene.geometry`.
    pub geometry: MemoryAccount,
    /// The names of the arrays, in the order of [`ArrayName`].
    pub names: [NameId; ArrayName::ALL.len()],
    /// `render.scene.block_slots`.
    pub block_slots: u32,
    /// `render.scene.waiting_capacity`.
    pub waiting_capacity: u32,
    /// `render.scene.headroom_permille`.
    pub headroom_permille: u32,
    /// When a growth refused is tried again.
    pub waits: RetryWaits,
}

/// The arrays of the scene, by what they hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArrayName {
    /// The table of the scene.
    Table,
    /// The meshes.
    Meshes,
    /// The places of the entities.
    Entities,
    /// The waiting places.
    Waiting,
    /// A block of slots.
    Block,
    /// Some geometry.
    Geometry,
}

impl ArrayName {
    /// Fixed (structure): every array.
    pub const ALL: [Self; 6] = [
        Self::Table,
        Self::Meshes,
        Self::Entities,
        Self::Waiting,
        Self::Block,
        Self::Geometry,
    ];

    /// What the tools of the card show.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Table => "render.scene.table",
            Self::Meshes => "render.scene.meshes",
            Self::Entities => "render.scene.entities",
            Self::Waiting => "render.scene.waiting",
            Self::Block => "render.scene.block",
            Self::Geometry => "render.scene.geometry",
        }
    }
}

impl CardSetup {
    fn tag(&self, name: ArrayName) -> ArrayTag {
        ArrayTag {
            account: if name == ArrayName::Geometry {
                self.geometry
            } else {
                self.scene
            },
            // The names are made in the order of the list, which is that of the variants.
            name: self.names[name as usize],
        }
    }

    /// The bytes of a block: the records, the positions, the rotations and scales, the ranks.
    fn block_bytes(&self) -> u64 {
        u64::from(self.block_slots.max(1))
            * (bytes_of::<InstanceRecord>() + POSITION_BYTES + ROTATION_SCALE_BYTES + WORD_BYTES)
    }

    /// The bytes of a block the processor writes: its records, first.
    fn record_bytes(&self) -> u64 {
        u64::from(self.block_slots.max(1)) * bytes_of::<InstanceRecord>()
    }
}

/// The arrays a contribution declares and a table names.
#[derive(Debug)]
pub struct Generation {
    /// Its number, one more than the one it replaces.
    pub serial: u64,
    /// What it holds.
    pub room: SceneRoom,
    /// The slots of a block.
    pub block_slots: u32,
    /// The table.
    pub table: Arc<CardArray>,
    /// The meshes.
    pub meshes: Arc<CardArray>,
    /// The places of the entities.
    pub entities: Arc<CardArray>,
    /// The waiting places.
    pub waiting: Arc<CardArray>,
    /// The blocks of slots.
    pub blocks: Vec<Arc<CardArray>>,
    /// The geometry.
    pub geometry: Vec<Arc<CardArray>>,
}

impl Generation {
    /// The arrays the processor writes, those a pass sends one after the other: the small ones
    /// first, the geometry, which nothing names before it is there, last.
    pub fn written(&self) -> impl Iterator<Item = &Arc<CardArray>> {
        self.scene().chain(&self.geometry)
    }

    /// Those of them the steps and the elimination read.
    fn scene(&self) -> impl Iterator<Item = &Arc<CardArray>> {
        [&self.table, &self.meshes, &self.entities]
            .into_iter()
            .chain(&self.blocks)
    }

    /// Every array.
    pub fn all(&self) -> impl Iterator<Item = &Arc<CardArray>> {
        core::iter::once(&self.waiting).chain(self.written())
    }

    /// Whether the card had the first content of every array.
    fn landed(&self) -> bool {
        self.written().all(|array| array.landed())
    }

    /// Whether the card had the first content of every array the steps or the elimination read.
    pub(crate) fn is_readable(&self) -> bool {
        self.scene().all(|array| array.landed())
    }

    /// Whether an array the steps or the elimination read waits to be sent.
    pub fn waits(&self) -> bool {
        self.scene().any(|array| array.waits())
    }

    /// Whether `array` is its table, its meshes or its entities.
    fn names_small(&self, array: &Arc<CardArray>) -> bool {
        [&self.table, &self.meshes, &self.entities]
            .into_iter()
            .any(|held| Arc::ptr_eq(held, array))
    }

    /// Whether it holds the array `array`.
    fn names(&self, array: &Arc<CardArray>) -> bool {
        self.all().any(|held| Arc::ptr_eq(held, array))
    }
}

/// A mesh whose geometry has its place on the card, or waits for one.
#[derive(Debug)]
struct MeshPlace {
    mesh: u32,
    /// Kept until the card has it: an image lost takes its bytes with it.
    built: Option<Arc<BuiltMesh>>,
    held: Option<MeshRange>,
}

/// The range that holds the geometry of a mesh.
#[derive(Debug)]
struct MeshRange {
    array: Arc<CardArray>,
    rank: usize,
    /// Its first byte in the array.
    first: u64,
}

/// Geometry nobody names any more, read by the images up to `image`.
#[derive(Debug)]
struct Leaving {
    image: u64,
    held: MeshRange,
}

/// The scene of a device as the card holds it.
#[derive(Debug)]
pub struct CardScene {
    setup: CardSetup,
    current: Option<Arc<Generation>>,
    next: Option<Arc<Generation>>,
    /// Whether the table of the next generation is written: its arrays all have a view.
    next_named: bool,
    places: Vec<MeshPlace>,
    leaving: Vec<Leaving>,
    /// The arrays no generation names any more, given back once no contribution holds them.
    retired: Vec<Arc<CardArray>>,
    /// Why the card refused the last growth.
    refused: Option<GpuError>,
    /// The last growth tried.
    tries: Tries,
}

/// A growth asked, and the memory the card allowed itself then.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Asked {
    room: SceneRoom,
    /// The bytes of the meshes without a place.
    homeless: u64,
    budget_bytes: u64,
}

/// When a growth refused is tried again: arrays made then given back at each point of service would
/// cost more than the scene.
#[derive(Clone, Copy, Debug, Default)]
struct Tries {
    last: Asked,
    again: Retry,
}

impl Tries {
    /// Whether the growth `asked` is tried now: at once when it is another one, or when the last one
    /// was not refused; else after twice as long as the last time.
    fn is_due(&mut self, asked: &Asked, refused: bool, (now, waits): (Nanos, &RetryWaits)) -> bool {
        if !refused || self.last != *asked {
            *self = Self {
                last: *asked,
                again: Retry::default(),
            };
        } else if !self.again.is_due(now) {
            return false;
        }
        self.again.put_off(now, waits);
        true
    }
}

/// The meshes a search of places left without one.
#[derive(Clone, Copy, Debug, Default)]
struct Homeless {
    /// The bytes of those no array has room for.
    homeless: u64,
    /// Whether one waits for an array being sent.
    busy: bool,
}

/// Fixed (format): the base of the step of the grid of a mesh, written by its exponent.
const GRID_BASE: f32 = 2.0;
/// Fixed (structure): the parts of a built mesh: its headers, its vertices, its triangles.
const MESH_PARTS: usize = 3;

/// The bytes a built mesh takes on the card, part by part.
fn mesh_parts(built: &BuiltMesh) -> [&[u8]; MESH_PARTS] {
    [
        bytemuck::cast_slice(built.headers()),
        bytemuck::cast_slice(built.vertices()),
        bytemuck::cast_slice(built.triangles()),
    ]
}

/// Those bytes, all together.
fn mesh_bytes(built: &BuiltMesh) -> u64 {
    mesh_parts(built)
        .iter()
        .map(|part| t3dd_base::saturated_u64(part.len()))
        .sum()
}

/// What the card reads of `built`, its parts one after the other from the byte `first` of the
/// buffer `buffer`, and its triangles. Its finest level: the choice of a level comes with the
/// levels of detail.
fn mesh_on_card(built: &BuiltMesh, buffer: u32, first: u64) -> MeshOnCard {
    let sphere = built.bounding_sphere();
    let [headers, vertices, _] = mesh_parts(built).map(|part| t3dd_base::saturated_u64(part.len()));
    let word = |byte: u64| t3dd_base::saturated_u32_of(byte / WORD_BYTES);
    let (meshlet_count, triangles) = built
        .levels()
        .first()
        .map_or((0, 0), |level| (level.meshlet_count, level.triangle_count));
    let record = MeshRecord {
        sphere_center: sphere.center.to_array(),
        sphere_radius: sphere.radius,
        grid_step: GRID_BASE.powi(built.grid_exponent()),
        meshlet_count,
        headers_buffer: buffer,
        headers_word: word(first),
        vertices_buffer: buffer,
        vertices_word: word(first + headers),
        triangles_buffer: buffer,
        triangles_word: word(first + headers + vertices),
        vertex_words: built.attributes().layout().words,
        ..MeshRecord::default()
    };
    MeshOnCard {
        record,
        triangles,
        bytes: mesh_bytes(built),
    }
}

/// Writes `built` in the range `rank`.
fn write_mesh(writer: &mut ArrayWriter<'_>, rank: usize, built: &BuiltMesh) {
    let mut offset = 0;
    for part in mesh_parts(built) {
        writer.write_in(rank, offset, part);
        offset += t3dd_base::saturated_u64(part.len());
    }
}

/// The elements of `size` bytes that lie between the byte `first` and the byte `end`.
fn elements(first: u64, bytes: u64, size: u64) -> core::ops::Range<u32> {
    t3dd_base::saturated_u32_of(first / size)
        ..t3dd_base::saturated_u32_of((first + bytes).div_ceil(size))
}

impl CardScene {
    /// A scene the card holds nothing of yet.
    pub fn new(setup: CardSetup) -> Self {
        Self {
            setup,
            current: None,
            next: None,
            next_named: false,
            places: Vec::new(),
            leaving: Vec::new(),
            retired: Vec::new(),
            refused: None,
            tries: Tries::default(),
        }
    }

    /// Takes new values of `render.scene.headroom_permille` and of the waits after a refusal.
    pub fn set_rules(&mut self, headroom_permille: u32, waits: RetryWaits) {
        self.setup.headroom_permille = headroom_permille;
        self.setup.waits = waits;
    }

    /// The arrays the scene is written for; `None` before the first ones are on the card.
    pub fn current(&self) -> Option<&Arc<Generation>> {
        self.current.as_ref()
    }

    /// The generations there are: the current one, then the next one.
    fn generations(&self) -> impl Iterator<Item = &Arc<Generation>> {
        [&self.current, &self.next].into_iter().flatten()
    }

    /// The arrays a contribution is to declare: the next ones as soon as they may be read.
    pub fn declared(&self) -> Option<&Arc<Generation>> {
        self.next
            .as_ref()
            .filter(|_| self.next_named)
            .or(self.current.as_ref())
    }

    /// Why the card refused the last growth asked.
    pub fn refused(&self) -> Option<&GpuError> {
        self.refused.as_ref()
    }

    /// When the growth refused is tried again, for a scene at rest.
    pub fn due(&self) -> Option<Nanos> {
        let growth = self.refused.is_some() && self.next.is_none();
        growth.then(|| self.tries.again.due())
    }

    /// The bytes of the geometry on the card.
    pub fn geometry_bytes(&self) -> u64 {
        self.declared().map_or(0, |held| {
            held.geometry.iter().map(|page| page.bytes()).sum()
        })
    }

    /// The room of the arrays the scene is written for.
    fn room(&self) -> SceneRoom {
        self.current
            .as_ref()
            .map(|current| current.room)
            .unwrap_or_default()
    }

    /// What the card says of the room `wanted`: there already, or on its way, its arrays made at
    /// the next call of [`Self::serve`].
    pub fn growth(&self, wanted: &SceneRoom) -> Growth {
        match &self.current {
            Some(current) if current.room.holds(wanted) => Growth::Granted,
            _ if self.refused.is_some() => Growth::Refused(self.room()),
            _ => Growth::Later(self.room()),
        }
    }

    /// Takes the geometry of the mesh `mesh`, built in the background: sent by the next images.
    /// Off the image.
    pub fn add_mesh(&mut self, mesh: u32, built: Arc<BuiltMesh>) {
        self.places.push(MeshPlace {
            mesh,
            built: Some(built),
            held: None,
        });
    }

    /// The geometry of `mesh` still on its way is of no use any more: another shape is built.
    pub fn forget_unready(&mut self, mesh: u32, image: u64) {
        self.drop_places(mesh, image, true);
    }

    /// The mesh `mesh` leaves the table: its geometry is given back once the card is done with
    /// `image`.
    pub fn drop_mesh(&mut self, mesh: u32, image: u64) {
        self.drop_places(mesh, image, false);
    }

    /// Lets go the geometry of `mesh`, or what of it no instance reads yet when `unready`.
    fn drop_places(&mut self, mesh: u32, image: u64, unready: bool) {
        let leaving = &mut self.leaving;
        self.places.retain_mut(|place| {
            if place.mesh != mesh || (unready && place.built.is_none()) {
                return true;
            }
            if let Some(held) = place.held.take() {
                leaving.push(Leaving { image, held });
            }
            false
        });
    }

    /// The meshes whose geometry the card has now and did not have before, each told to `ready`
    /// with its record: an older geometry of the same mesh leaves. One it refuses, another build of
    /// the mesh being there already, leaves itself: no record names it. Off the image.
    pub fn take_ready(&mut self, image: u64, ready: &mut dyn FnMut(u32, MeshOnCard) -> bool) {
        for rank in 0..self.places.len() {
            let Some(place) = self.places.get_mut(rank) else {
                break;
            };
            let (Some(built), Some(held)) = (&place.built, &place.held) else {
                continue;
            };
            if !held.array.has(held.rank) {
                continue;
            }
            let mesh = place.mesh;
            let taken = ready(mesh, mesh_on_card(built, held.array.bind().0, held.first));
            place.built = None;
            if !taken {
                if let Some(held) = place.held.take() {
                    self.leaving.push(Leaving { image, held });
                }
                continue;
            }
            // The one of before, in an earlier place of the list: its instances read the new one
            // from the image that takes the record.
            for older in self.places.iter_mut().take(rank) {
                if older.mesh == mesh
                    && let Some(held) = older.held.take()
                {
                    self.leaving.push(Leaving {
                        // The record leaves with the next image.
                        image: image.saturating_add(1),
                        held,
                    });
                }
            }
        }
        self.places
            .retain(|place| place.built.is_some() || place.held.is_some());
    }

    /// The point of service, at `now`, the card done with the images up to `done`: the geometry gets its
    /// place, the next generation is made when something does not fit, its table written once the
    /// arrays may be read. Off the image. Whether something still waits for a later point of
    /// service.
    pub fn serve(
        &mut self,
        device: &GpuDevice,
        (done, now): (u64, Nanos),
        model: &SceneModel,
    ) -> bool {
        self.leaving.retain(|gone| {
            if gone.image > done {
                return true;
            }
            // Being sent at this instant: given at a later point of service.
            !gone.held.array.give(gone.held.rank)
        });
        let left = self.give_retired(device, false);
        let mut found = self.place_meshes();
        if self.next.is_none() {
            let asked = Asked {
                room: model.room_wanted(),
                homeless: found.homeless,
                budget_bytes: device.memory_status().budget_bytes,
            };
            let fits = self
                .current
                .as_ref()
                .is_some_and(|current| current.room.holds(&asked.room));
            if fits && asked.homeless == 0 {
                self.refused = None;
            } else if self
                .tries
                .is_due(&asked, self.refused.is_some(), (now, &self.setup.waits))
            {
                self.refused = self.grow(device, &asked.room, asked.homeless, model).err();
                found = self.place_meshes();
            }
        }
        self.name_next(device);
        found.busy
            || left == Left::Refused
            || !self.leaving.is_empty()
            || (self.next.is_some() && !self.next_named)
    }

    /// Gives a range to each mesh without one, in the arrays there are, and writes it there. What
    /// found none.
    fn place_meshes(&mut self) -> Homeless {
        let mut left = Homeless::default();
        let newest = self.next.as_ref().or(self.current.as_ref());
        for place in &mut self.places {
            let Some(built) = place.built.as_ref().filter(|_| place.held.is_none()) else {
                continue;
            };
            let bytes = mesh_bytes(built);
            let mut busy = false;
            for array in newest.into_iter().flat_map(|newest| &newest.geometry) {
                match array.take(bytes, |writer, rank| write_mesh(writer, rank, built)) {
                    Taken::Range { rank, first } => {
                        place.held = Some(MeshRange {
                            array: Arc::clone(array),
                            rank,
                            first,
                        });
                        break;
                    }
                    Taken::Full => {}
                    Taken::Busy => busy = true,
                }
            }
            if place.held.is_none() {
                // A pass sends an array at this instant, which may have the room: asked again.
                if busy {
                    left.busy = true;
                } else {
                    left.homeless += bytes;
                }
            }
        }
        left
    }

    /// Makes the next generation, an array of geometry added for `homeless` bytes.
    fn grow(
        &mut self,
        device: &GpuDevice,
        wanted: &SceneRoom,
        homeless: u64,
        model: &SceneModel,
    ) -> Result<(), GpuError> {
        let mut maker = Maker {
            device,
            setup: self.setup,
            made: Vec::new(),
        };
        match maker.next(self.current.as_deref(), wanted, homeless, model) {
            Ok(next) => {
                self.next = Some(Arc::new(next));
                self.next_named = false;
                // Its adoption, in the head of an image, allocates nothing.
                self.retired.reserve(ArrayName::ALL.len());
                Ok(())
            }
            Err(error) => {
                // What was made before the refusal goes back.
                self.retired.append(&mut maker.made);
                Err(error)
            }
        }
    }

    /// Writes the table of the next generation once every array it names has a view.
    fn name_next(&mut self, device: &GpuDevice) {
        let Some(next) = self.next.as_ref().filter(|_| !self.next_named) else {
            return;
        };
        let mut resident = true;
        for array in next.all() {
            match array.reside(device) {
                Ok(there) => resident &= there,
                Err(error) => {
                    self.refused = Some(error);
                    resident = false;
                }
            }
        }
        if resident {
            next.table
                .write(|writer| write_table(writer, next, self.setup.waiting_capacity));
            self.next_named = true;
        }
    }

    /// Writes what the scene changed: its records, the places of its entities, its meshes. In the
    /// head of an image: what it costs follows what changed; nothing is allocated. Whether all of it
    /// is written: a pass of the image before may send an array at this instant.
    #[must_use]
    pub fn write_changes(&self, model: &SceneModel) -> bool {
        let mut whole = true;
        for held in self.generations() {
            // The next generation often shares them with the current one.
            let shared = |a: &Arc<CardArray>, b: fn(&Generation) -> &Arc<CardArray>| {
                self.current.as_ref().is_some_and(|current| {
                    !Arc::ptr_eq(current, held) && Arc::ptr_eq(a, b(current))
                })
            };
            if model.entities_to_send().len() != 0 && !shared(&held.entities, |held| &held.entities)
            {
                let written = held.entities.write(|writer| {
                    for (index, word) in model.entities_to_send() {
                        writer.write(u64::from(index) * WORD_BYTES, bytemuck::bytes_of(&word));
                    }
                });
                whole &= written.is_some();
            }
            if model.meshes().changed().next().is_some()
                && !shared(&held.meshes, |held| &held.meshes)
            {
                let written = held.meshes.write(|writer| {
                    for (mesh, record) in model.meshes().changed() {
                        writer.write(
                            u64::from(mesh) * bytes_of::<MeshRecord>(),
                            bytemuck::bytes_of(&record),
                        );
                    }
                });
                whole &= written.is_some();
            }
        }
        // The blocks of the next generation begin with those of the current one.
        let Some(current) = &self.current else {
            return whole;
        };
        let block_slots = self.setup.block_slots.max(1);
        let mut records = model.records_to_send().peekable();
        while let Some((slot, _)) = records.peek() {
            let rank = slot / block_slots;
            let Some(block) = current.blocks.get(at(rank)) else {
                // Past the blocks: the model never goes past the room of the current arrays.
                break;
            };
            let written = block.write(|writer| {
                while let Some((slot, record)) =
                    records.next_if(|(slot, _)| slot / block_slots == rank)
                {
                    writer.write(
                        u64::from(slot % block_slots) * bytes_of::<InstanceRecord>(),
                        bytemuck::bytes_of(&record),
                    );
                }
            });
            if written.is_none() {
                whole = false;
                break;
            }
        }
        whole
    }

    /// The image that carried the arrays ended, `arrived` or lost: a loss writes again, from the
    /// model, every range the card may not have. A next generation the card has whole becomes the
    /// current one.
    pub fn settle(&mut self, arrived: bool, model: &SceneModel) {
        let newest = self.next.as_ref().or(self.current.as_ref());
        let Some(newest) = newest else { return };
        let block_slots = self.setup.block_slots.max(1);
        let small = [
            self.current.as_ref(),
            self.next.as_ref().filter(|_| self.next_named),
        ];
        for held in small.into_iter().flatten() {
            held.table.settle(arrived, &mut |_, writer| {
                write_table(writer, held, self.setup.waiting_capacity);
            });
            held.entities.settle(arrived, &mut |lost: Lost, writer| {
                write_entities(writer, model, elements(lost.first, lost.bytes, WORD_BYTES));
            });
            held.meshes.settle(arrived, &mut |lost: Lost, writer| {
                let meshes = elements(lost.first, lost.bytes, bytes_of::<MeshRecord>());
                write_meshes(writer, model, meshes);
            });
        }
        for (block, array) in (0_u32..).zip(&newest.blocks) {
            array.settle(arrived, &mut |lost: Lost, writer| {
                for row in elements(lost.first, lost.bytes, bytes_of::<InstanceRecord>()) {
                    let slot = block.saturating_mul(block_slots).saturating_add(row);
                    let record = model.card_record(slot);
                    writer.write(
                        u64::from(row) * bytes_of::<InstanceRecord>(),
                        bytemuck::bytes_of(&record),
                    );
                }
            });
        }
        for array in &newest.geometry {
            array.settle(arrived, &mut |lost: Lost, writer| {
                let place = self.places.iter().find(|place| {
                    place.held.as_ref().is_some_and(|held| {
                        Arc::ptr_eq(&held.array, array) && held.rank == lost.rank
                    })
                });
                if let Some(built) = place.and_then(|place| place.built.as_ref()) {
                    write_mesh(writer, lost.rank, built);
                }
            });
        }
        if self.next_named && self.next.as_ref().is_some_and(|next| next.landed()) {
            self.adopt();
        }
    }

    /// The next generation becomes the current one; what it does not name leaves.
    fn adopt(&mut self) {
        let Some(next) = self.next.take() else { return };
        self.next_named = false;
        if let Some(before) = self.current.replace(Arc::clone(&next)) {
            // Three arrays at most: a table, the entities, the meshes, the blocks being shared.
            for array in before.all() {
                if !next.names(array) {
                    self.retired.push(Arc::clone(array));
                }
            }
        }
    }

    /// The bytes that wait to be sent of the arrays the steps and the elimination read, the geometry
    /// apart: what an image sends first.
    pub fn waiting_bytes(&self) -> u64 {
        let shared = self.current.as_ref().map_or(0, |held| held.blocks.len());
        let current = self.current.iter().flat_map(|held| held.scene());
        let next = self.next.iter().flat_map(|held| {
            let small = [&held.table, &held.meshes, &held.entities];
            let known = self.current.as_ref();
            small
                .into_iter()
                .filter(move |array| known.is_none_or(|known| !known.names_small(array)))
                .chain(held.blocks.iter().skip(shared))
        });
        current.chain(next).map(|array| array.waiting_bytes()).sum()
    }

    /// Whether an array waits to be sent, the geometry included.
    pub fn waits(&self) -> bool {
        self.generations()
            .any(|held| held.written().any(|array| array.waits()))
    }

    /// Gives everything back to the device: what a contribution still holds once it lets it go, or
    /// at once when the module stops, `at_once`; an image recorded meanwhile is then given up.
    /// What is left.
    pub fn give_back(&mut self, device: &GpuDevice, at_once: bool) -> Left {
        self.places.clear();
        self.leaving.clear();
        for held in [self.current.take(), self.next.take()]
            .into_iter()
            .flatten()
        {
            for array in held.all() {
                if !self.retired.iter().any(|gone| Arc::ptr_eq(gone, array)) {
                    self.retired.push(Arc::clone(array));
                }
            }
        }
        self.give_retired(device, at_once)
    }

    /// Gives the arrays retired back to the device, `at_once` or those nothing holds. What is left.
    fn give_retired(&mut self, device: &GpuDevice, at_once: bool) -> Left {
        let mut left = Left::Nothing;
        self.retired.retain(|array| {
            let here = if !at_once && Arc::strong_count(array) > 1 {
                Left::Held
            } else if array.destroy(device) {
                Left::Nothing
            } else {
                Left::Refused
            };
            left = left.max(here);
            here != Left::Nothing
        });
        left
    }
}

/// What is left of what was to be given back to the device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Left {
    /// Nothing.
    #[default]
    Nothing,
    /// A contribution holds it: the graph asks the point of service once it lets it go
    /// (`PassSet::ask_at_end`), nobody looks meanwhile.
    Held,
    /// The device had no place for it, or a pass reads it at this instant: the next point of service
    /// asks again.
    Refused,
}

/// Makes the arrays of a generation, and holds them until it is whole.
struct Maker<'d> {
    device: &'d GpuDevice,
    setup: CardSetup,
    made: Vec<Arc<CardArray>>,
}

impl Maker<'_> {
    fn array(&mut self, name: ArrayName, bytes: u64, cut: Cut) -> Result<Arc<CardArray>, GpuError> {
        let array = CardArray::new(self.device, &self.setup.tag(name), bytes, cut)?;
        let array = Arc::new(array);
        self.made.push(Arc::clone(&array));
        Ok(array)
    }

    /// A block of empty slots.
    fn block(&mut self) -> Result<Arc<CardArray>, GpuError> {
        let cut = Cut::Even {
            bytes: self.setup.record_bytes(),
        };
        let block = self.array(ArrayName::Block, self.setup.block_bytes(), cut)?;
        block.write(|writer| {
            for slot in 0..self.setup.block_slots.max(1) {
                writer.write(
                    u64::from(slot) * bytes_of::<InstanceRecord>(),
                    bytemuck::bytes_of(&InstanceRecord::EMPTY),
                );
            }
        });
        Ok(block)
    }

    /// The generation after `current` that holds `wanted`: what is large enough is shared, what is
    /// not is made anew, its whole content written from the model.
    fn next(
        &mut self,
        current: Option<&Generation>,
        wanted: &SceneRoom,
        homeless: u64,
        model: &SceneModel,
    ) -> Result<Generation, GpuError> {
        let block_slots = self.setup.block_slots.max(1);
        let has = current.map(|held| held.room).unwrap_or_default();
        let room = SceneRoom {
            slots: wanted.slots.max(has.slots),
            entities: wanted.entities.max(has.entities),
            meshes: wanted.meshes.max(has.meshes),
        };
        let mut blocks = current.map_or_else(Vec::new, |held| held.blocks.clone());
        while blocks.len() < at(room.slots.div_ceil(block_slots)) {
            blocks.push(self.block()?);
        }
        let mut geometry = current.map_or_else(Vec::new, |held| held.geometry.clone());
        if homeless > 0 {
            // As much again as there is, so that few arrays are ever made.
            let there: u64 = geometry.iter().map(|array| array.bytes()).sum();
            let margin = headroom(homeless, self.setup.headroom_permille);
            // As many meshes as a block has slots: past them, another array is made.
            let cut = Cut::Free { most: block_slots };
            let least = homeless + margin;
            let most = there.min(self.device.capabilities().profile().limits.max_buffer_bytes);
            let array = match self.array(ArrayName::Geometry, least.max(most), cut) {
                // No room for as much again: what is asked alone.
                Err(_) if most > least => self.array(ArrayName::Geometry, least, cut)?,
                made => made?,
            };
            geometry.push(array);
        }
        let bytes = bytes_of::<SceneTable>() + t3dd_base::saturated_u64(blocks.len()) * WORD_BYTES;
        let table = self.array(ArrayName::Table, bytes, Cut::Even { bytes })?;
        let entities = match current {
            Some(held) if has.entities == room.entities => Arc::clone(&held.entities),
            _ => {
                let bytes = u64::from(room.entities) * WORD_BYTES;
                let entities = self.array(ArrayName::Entities, bytes, Cut::Even { bytes })?;
                entities.write(|writer| write_entities(writer, model, 0..room.entities));
                entities
            }
        };
        let meshes = match current {
            Some(held) if has.meshes == room.meshes => Arc::clone(&held.meshes),
            _ => {
                let bytes = u64::from(room.meshes) * bytes_of::<MeshRecord>();
                let meshes = self.array(ArrayName::Meshes, bytes, Cut::Even { bytes })?;
                meshes.write(|writer| write_meshes(writer, model, 0..room.meshes));
                meshes
            }
        };
        let waiting = match current {
            Some(held) => Arc::clone(&held.waiting),
            None => {
                // A waiting placement is a record of placement whole.
                let bytes =
                    u64::from(self.setup.waiting_capacity.max(1)) * bytes_of::<TransformRecord>();
                self.array(ArrayName::Waiting, bytes, Cut::Card)?
            }
        };
        Ok(Generation {
            serial: current.map_or(0, |held| held.serial) + 1,
            room,
            block_slots,
            table,
            meshes,
            entities,
            waiting,
            blocks,
            geometry,
        })
    }
}

/// Writes the table of `held`: its head, then the place of each block.
fn write_table(writer: &mut ArrayWriter<'_>, held: &Generation, waiting_count: u32) {
    let head = SceneTable {
        block_slots: held.block_slots,
        block_count: t3dd_base::saturated_u32(held.blocks.len()),
        entities_buffer: held.entities.bind().0,
        entity_count: held.room.entities,
        waiting_buffer: held.waiting.bind().0,
        waiting_count,
        meshes_buffer: held.meshes.bind().0,
        mesh_count: held.room.meshes,
    };
    writer.write(0, bytemuck::bytes_of(&head));
    for (rank, block) in (0_u64..).zip(&held.blocks) {
        writer.write(
            bytes_of::<SceneTable>() + rank * WORD_BYTES,
            bytemuck::bytes_of(&block.bind().0),
        );
    }
}

/// Writes the places of the entities `entities`.
fn write_entities(
    writer: &mut ArrayWriter<'_>,
    model: &SceneModel,
    entities: core::ops::Range<u32>,
) {
    for index in entities {
        writer.write(
            u64::from(index) * WORD_BYTES,
            bytemuck::bytes_of(&model.entity_word(index)),
        );
    }
}

/// Writes the records of the meshes `meshes`.
fn write_meshes(writer: &mut ArrayWriter<'_>, model: &SceneModel, meshes: core::ops::Range<u32>) {
    for mesh in meshes {
        let record = model
            .meshes()
            .get(mesh)
            .map(|entry| entry.record)
            .unwrap_or_default();
        writer.write(
            u64::from(mesh) * bytes_of::<MeshRecord>(),
            bytemuck::bytes_of(&record),
        );
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::NanoDuration;

    use super::*;

    /// A growth refused is tried again further and further apart; another one, or one after a
    /// success, at once. Fault to see failing: the same growth tried at each point of service.
    #[test]
    fn a_refused_growth_is_tried_further_and_further_apart() {
        let asked = |homeless| Asked {
            homeless,
            ..Asked::default()
        };
        let at = |tenths: u64| Nanos(0).saturating_add(NanoDuration::from_millis(tenths * 100));
        let waits = RetryWaits::new(100, 4_000);
        let mut tries = Tries::default();
        let tried: Vec<u64> = (0..16)
            .filter(|tenths| tries.is_due(&asked(8), true, (at(*tenths), &waits)))
            .collect();
        assert_eq!(tried, [0, 1, 3, 7, 15]);
        assert!(tries.is_due(&asked(9), true, (at(15), &waits)));
        assert!(tries.is_due(&asked(9), false, (at(15), &waits)));
    }
}

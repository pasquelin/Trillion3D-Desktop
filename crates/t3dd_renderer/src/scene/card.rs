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
use t3dd_collections::NameId;
use t3dd_geometry::BuiltMesh;
use t3dd_gpu::{GpuDevice, GpuError};

use crate::scene::array::{ArrayTag, ArrayWriter, CardArray, Cut, Lost};
use crate::scene::at;
use crate::scene::model::{
    Growth, POSITION_BYTES, ROTATION_SCALE_BYTES, SceneModel, SceneRoom, WORD_BYTES,
};
use crate::shaders::generated::{InstanceRecord, MeshRecord, SceneTable};

/// Fixed (format): the thousandths of a whole.
const PER_MILLE: u64 = 1_000;
/// Fixed (format): the bytes of a waiting placement, a record of placement whole.
const WAITING_BYTES: u64 = 64;

/// The bytes of a shared structure.
fn bytes_of<T>() -> u64 {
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

    /// Whether an array the steps or the elimination read waits to be sent.
    pub fn waits(&self) -> bool {
        self.scene().any(|array| array.waits())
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
    array: Arc<CardArray>,
    rank: usize,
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
/// buffer `buffer`. Its finest level: the choice of a level comes with the levels of detail.
fn mesh_record(built: &BuiltMesh, buffer: u32, first: u64) -> MeshRecord {
    let sphere = built.bounding_sphere();
    let [headers, vertices, _] = mesh_parts(built).map(|part| t3dd_base::saturated_u64(part.len()));
    let word = |byte: u64| t3dd_base::saturated_u32_of(byte / WORD_BYTES);
    MeshRecord {
        sphere_center: sphere.center.to_array(),
        sphere_radius: sphere.radius,
        grid_step: GRID_BASE.powi(built.grid_exponent()),
        meshlet_count: built
            .levels()
            .first()
            .map_or(0, |level| level.meshlet_count),
        headers_buffer: buffer,
        headers_word: word(first),
        vertices_buffer: buffer,
        vertices_word: word(first + headers),
        triangles_buffer: buffer,
        triangles_word: word(first + headers + vertices),
        vertex_words: built.attributes().layout().words,
        ..MeshRecord::default()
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
        }
    }

    /// Takes a new value of `render.scene.headroom_permille`.
    pub fn set_headroom(&mut self, permille: u32) {
        self.setup.headroom_permille = permille;
    }

    /// The arrays the scene is written for; `None` before the first ones are on the card.
    pub fn current(&self) -> Option<&Arc<Generation>> {
        self.current.as_ref()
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

    /// The bytes of the geometry on the card.
    pub fn geometry_bytes(&self) -> u64 {
        self.declared().map_or(0, |held| {
            held.geometry.iter().map(|page| page.bytes()).sum()
        })
    }

    /// What the card says of the room `wanted`: there already, or on its way, its arrays made at
    /// the next call of [`Self::serve`].
    pub fn growth(&self, wanted: &SceneRoom) -> Growth {
        match &self.current {
            Some(current) if current.room.holds(wanted) => Growth::Granted,
            _ if self.refused.is_some() => Growth::Refused,
            _ => Growth::Later,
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
        self.places.retain(|place| {
            if place.mesh != mesh || (unready && place.built.is_none()) {
                return true;
            }
            if let Some(held) = &place.held {
                leaving.push(Leaving {
                    image,
                    array: Arc::clone(&held.array),
                    rank: held.rank,
                });
            }
            false
        });
    }

    /// The meshes whose geometry the card has now and did not have before, each told to `ready`
    /// with its record: an older geometry of the same mesh leaves. Off the image.
    pub fn take_ready(&mut self, image: u64, ready: &mut dyn FnMut(u32, MeshRecord)) {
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
            ready(mesh, mesh_record(built, held.array.bind().0, held.first));
            place.built = None;
            // The one of before, in an earlier place of the list: its instances read the new one
            // from the image that takes the record.
            for older in self.places.iter_mut().take(rank) {
                if older.mesh == mesh
                    && let Some(held) = older.held.take()
                {
                    self.leaving.push(Leaving {
                        // The record leaves with the next image.
                        image: image.saturating_add(1),
                        array: held.array,
                        rank: held.rank,
                    });
                }
            }
        }
        self.places
            .retain(|place| place.built.is_some() || place.held.is_some());
    }

    /// The point of service, the card done with the images up to `done`: the geometry gets its
    /// place, the next generation is made when something does not fit, its table written once the
    /// arrays may be read. Off the image. Whether something still waits for a later point of
    /// service.
    pub fn serve(&mut self, device: &GpuDevice, done: u64, model: &SceneModel) -> bool {
        self.leaving.retain(|gone| {
            if gone.image > done {
                return true;
            }
            gone.array.give(gone.rank);
            false
        });
        self.retired
            .retain(|array| Arc::strong_count(array) > 1 || !array.destroy(device));
        let homeless = self.place_meshes();
        if self.next.is_none() {
            let wanted = model.room_wanted();
            let fits = self
                .current
                .as_ref()
                .is_some_and(|current| current.room.holds(&wanted));
            if !fits || homeless > 0 {
                self.refused = self.grow(device, &wanted, homeless, model).err();
                self.place_meshes();
            }
        }
        self.name_next(device);
        !self.leaving.is_empty()
            || !self.retired.is_empty()
            || (self.next.is_some() && !self.next_named)
    }

    /// Gives a range to each mesh without one, in the arrays there are. The bytes of those that
    /// found none.
    fn place_meshes(&mut self) -> u64 {
        let mut homeless = 0;
        let newest = self.next.as_ref().or(self.current.as_ref());
        for place in &mut self.places {
            let Some(built) = place.built.as_ref().filter(|_| place.held.is_none()) else {
                continue;
            };
            let bytes = mesh_bytes(built);
            let found = newest
                .into_iter()
                .flat_map(|newest| &newest.geometry)
                .find_map(|array| Some((array, array.take(bytes)?)));
            match found {
                Some((array, (rank, first))) => {
                    array.write(|writer| write_mesh(writer, rank, built));
                    place.held = Some(MeshRange {
                        array: Arc::clone(array),
                        rank,
                        first,
                    });
                }
                None => homeless += bytes,
            }
        }
        homeless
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
    /// head of an image: what it costs follows what changed; nothing is allocated.
    pub fn write_changes(&self, model: &SceneModel) {
        for held in [self.current.as_ref(), self.next.as_ref()]
            .into_iter()
            .flatten()
        {
            // The next generation often shares them with the current one.
            let shared = |a: &Arc<CardArray>, b: fn(&Generation) -> &Arc<CardArray>| {
                self.current.as_ref().is_some_and(|current| {
                    !Arc::ptr_eq(current, held) && Arc::ptr_eq(a, b(current))
                })
            };
            if model.entities_to_send().len() != 0 && !shared(&held.entities, |held| &held.entities)
            {
                held.entities.write(|writer| {
                    for (index, word) in model.entities_to_send() {
                        writer.write(u64::from(index) * WORD_BYTES, bytemuck::bytes_of(&word));
                    }
                });
            }
            if model.meshes().changed().next().is_some()
                && !shared(&held.meshes, |held| &held.meshes)
            {
                held.meshes.write(|writer| {
                    for (mesh, record) in model.meshes().changed() {
                        writer.write(
                            u64::from(mesh) * bytes_of::<MeshRecord>(),
                            bytemuck::bytes_of(&record),
                        );
                    }
                });
            }
        }
        // The blocks of the next generation begin with those of the current one.
        let Some(current) = &self.current else { return };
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
                break;
            }
        }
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
                    let record = model.record(slot).unwrap_or(&InstanceRecord::EMPTY);
                    writer.write(
                        u64::from(row) * bytes_of::<InstanceRecord>(),
                        bytemuck::bytes_of(record),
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

    /// Whether an array waits to be sent, the geometry included.
    pub fn waits(&self) -> bool {
        [self.current.as_ref(), self.next.as_ref()]
            .into_iter()
            .flatten()
            .any(|held| held.written().any(|array| array.waits()))
    }

    /// Gives everything back to the device: what a contribution still holds once it lets it go, or
    /// at once when the module stops, `at_once`; an image recorded meanwhile is then given up.
    /// Whether it is done.
    pub fn give_back(&mut self, device: &GpuDevice, at_once: bool) -> bool {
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
        self.retired.retain(|array| {
            let held = !at_once && Arc::strong_count(array) > 1;
            held || !array.destroy(device)
        });
        self.retired.is_empty()
    }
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
            let margin = homeless * u64::from(self.setup.headroom_permille) / PER_MILLE;
            // As many meshes as a block has slots: past them, another array is made.
            let cut = Cut::Free { most: block_slots };
            geometry.push(self.array(ArrayName::Geometry, (homeless + margin).max(there), cut)?);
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
                let bytes = u64::from(self.setup.waiting_capacity.max(1)) * WAITING_BYTES;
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

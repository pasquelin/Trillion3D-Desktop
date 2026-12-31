//! The scene of a world on the device served: made when a view shows the world, given back when none
//! does.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_alloc::MemoryAccount;
use t3dd_base::{NameKey, Nanos, TrackId};
use t3dd_collections::{NameError, NameId, intern};
use t3dd_gpu::{DeviceId, GpuDevice};

use crate::cull::{CullTests, MOST_VISIBLE, visible_capacity};
use crate::module::output::scene_key;
use crate::scene::card::{ArrayName, CardScene, CardSetup, Generation, Left};
use crate::scene::intake::{DeviceScene, SceneRules, SceneServed, SharedScene};
use crate::scene::lent::Lent;
use crate::scene::lot::SceneLink;
use crate::scene::model::SceneSetup;
use crate::scene::passes::SceneShape;
use crate::settings::RenderSceneSettings;
use crate::state::{MeshReport, SceneReport};
use crate::view::culling::CullShape;

/// Fixed (structure): how many times under its room the list of the visible meshlets falls before it
/// is made smaller: a scene that comes and goes does not compile its passes again each time.
const SHRINKS_UNDER: u32 = 4;

/// The accounts of the memory of the scenes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Accounts {
    /// `render.scene.records`.
    pub(super) records: MemoryAccount,
    /// `render.scene.mesh_sources`.
    pub(super) sources: MemoryAccount,
    /// `render.scene.card`.
    pub(super) card: MemoryAccount,
    /// `render.scene.geometry`.
    pub(super) geometry: MemoryAccount,
    /// `render.helpers.card`.
    pub(super) helpers: MemoryAccount,
}

/// What the arrays of the card are named.
pub(super) fn array_names() -> Result<[NameId; ArrayName::ALL.len()], NameError> {
    let [table, meshes, entities, waiting, block, geometry] =
        ArrayName::ALL.map(|name| intern(name.text()));
    Ok([table?, meshes?, entities?, waiting?, block?, geometry?])
}

/// The room of the list of the visible meshlets for `wanted` of them, that of now being `room`:
/// doubled, so that a scene that grows compiles its passes a few times only.
fn visible_room(room: u32, wanted: u32) -> u32 {
    if wanted > room || wanted < room / SHRINKS_UNDER {
        wanted
            .checked_next_power_of_two()
            .unwrap_or(MOST_VISIBLE)
            .min(MOST_VISIBLE)
    } else {
        room
    }
}

/// The complete publications asked so far, for every scene of the process: a scene, a device or a
/// module made again never says the number of one before.
static PUBLICATIONS: AtomicU64 = AtomicU64::new(0);

/// The scene of a world.
pub(super) struct WorldScene {
    pub(super) world: TrackId,
    /// The key its consumers share.
    pub(super) key: NameKey,
    pub(super) shared: Arc<SharedScene>,
    /// The arrays the contributions declare, as last read.
    declared: Option<Arc<Generation>>,
    /// The records an image may hold, and those of a unit of the upload.
    step_records: u32,
    unit_records: u32,
    /// The room of the list of the visible meshlets of a view, by its rule.
    visible: u32,
    /// `render.cull.visible_capacity`, which takes the place of the rule.
    visible_given: Option<u32>,
    /// The version of the scene `meshes` and `meshlets` were read at.
    seen: Option<(u64, u64)>,
    meshlets: u64,
    triangles: u64,
    meshes: Vec<MeshReport>,
    report: Option<SceneReport>,
    /// The complete publication asked last, as the report says it.
    pub(super) publication_asked: u64,
}

/// What a point of service did of the scene of a world.
#[derive(Default)]
pub(super) struct WorldServed {
    /// What the scene did; `None` when the head of an image held it.
    pub(super) scene: Option<SceneServed>,
    /// The records lost since the last one.
    pub(super) lost: u64,
}

/// What every scene is made with.
pub(super) struct SceneMaking<'m> {
    pub(super) settings: &'m RenderSceneSettings,
    pub(super) accounts: &'m Accounts,
    pub(super) names: [NameId; ArrayName::ALL.len()],
    /// The tasks that read the lot of an image at once.
    pub(super) readers: NonZeroUsize,
    /// The number of the last image of the scenes before: two scenes never number an image alike.
    pub(super) images: u64,
}

impl WorldScene {
    pub(super) fn new(world: TrackId, making: &SceneMaking<'_>) -> Self {
        let SceneMaking {
            settings, accounts, ..
        } = making;
        let setup = SceneSetup {
            block_slots: settings.block_slots,
            headroom_permille: settings.headroom_permille,
            waiting_capacity: settings.waiting_capacity,
            records: accounts.records,
            sources: accounts.sources,
        };
        let rules = SceneRules::of(settings);
        let card = CardScene::new(CardSetup {
            scene: accounts.card,
            geometry: accounts.geometry,
            names: making.names,
            block_slots: settings.block_slots,
            waiting_capacity: settings.waiting_capacity,
            headroom_permille: settings.headroom_permille,
            waits: rules.waits,
        });
        let link = SceneLink::new(making.readers, making.images);
        Self {
            world,
            key: scene_key(world),
            shared: Arc::new(SharedScene {
                scene: Lent::new(DeviceScene::new(setup, card, rules)),
                link: Arc::new(link),
            }),
            declared: None,
            step_records: 0,
            unit_records: settings.upload_unit_slots,
            visible: 0,
            visible_given: None,
            seen: None,
            meshlets: 0,
            triangles: 0,
            meshes: Vec::new(),
            report: None,
            publication_asked: 0,
        }
    }

    /// The conductor took a consumer of it, and asks a complete publication for it. `false` while the
    /// scene has no slot, nothing noted: read then, it would be asked a second time.
    pub(super) fn note_publication_asked(&mut self) -> bool {
        let shared = &self.shared;
        // Held by the head of an image, which asks another point of service.
        let slots = shared.scene.with(|scene| scene.model.capacity());
        if slots.is_none_or(|slots| slots == 0) {
            return false;
        }
        self.publication_asked = PUBLICATIONS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        true
    }

    /// The point of service, at `now`, the card done with the images up to `done`; `before` changes the scene
    /// first. Off the image.
    pub(super) fn serve(
        &mut self,
        device: &GpuDevice,
        (done, now): (u64, Nanos),
        before: &mut dyn FnMut(&mut DeviceScene),
    ) -> WorldServed {
        let shared = Arc::clone(&self.shared);
        let lost = self.report.map_or(0, |report| report.placements_lost);
        let served = shared.scene.with(|scene| {
            before(scene);
            let served = scene.serve(device, &shared.link, done, now);
            self.note(device.id(), scene);
            served
        });
        WorldServed {
            scene: served,
            lost: self
                .report
                .map_or(0, |report| report.placements_lost)
                .saturating_sub(lost),
        }
    }

    /// Notes what the contributions and the commands read of the scene; its meshes when it changed.
    fn note(&mut self, device: DeviceId, scene: &DeviceScene) {
        let world = self.world;
        let version = (scene.model.revision(), scene.model.meshes().revision());
        if self.seen != Some(version) {
            self.seen = Some(version);
            let meshes = scene.model.meshes();
            self.meshes.clear();
            self.meshes.extend(
                meshes
                    .iter()
                    .map(|(mesh, entry)| MeshReport::of(world, mesh, entry)),
            );
            self.meshlets = self
                .meshes
                .iter()
                .map(|held| u64::from(held.meshlets))
                .sum();
            self.triangles = self
                .meshes
                .iter()
                .map(|held| u64::from(held.triangles))
                .sum();
            self.visible = visible_room(self.visible, visible_capacity(&scene.model));
        }
        self.declared = scene.card.declared().map(Arc::clone);
        self.step_records = scene.records_of_an_image();
        self.unit_records = scene.upload_unit();
        self.report = Some(SceneReport {
            meshlets: self.meshlets,
            triangles: self.triangles,
            visible_capacity: self.visible_capacity(),
            sent_bytes: self.shared.link.sent(scene.last_image_left()),
            ..SceneReport::of(device, self.world, scene)
        });
    }

    /// What an output that shows it in its rank `rank` declares; `None` before the card has its
    /// first arrays.
    pub(super) fn shapes(
        &self,
        rank: u32,
        unified: bool,
        (max_triangles, tests): (u32, CullTests),
    ) -> Option<(Arc<Generation>, SceneShape, CullShape)> {
        let generation = Arc::clone(self.declared.as_ref()?);
        let cull = CullShape {
            world: rank,
            slots: generation.room.slots,
            max_triangles,
            tests,
        };
        let scene = SceneShape {
            world: rank,
            unified,
            step_records: self.step_records,
            unit_records: self.unit_records,
        };
        Some((generation, scene, cull))
    }

    /// Takes `render.cull.visible_capacity`: its rule when it is empty.
    pub(super) fn set_visible_capacity(&mut self, given: Option<u32>) {
        self.visible_given = given;
    }

    /// The room of the list of the visible meshlets of a view that asks none of its own.
    pub(super) fn visible_capacity(&self) -> u32 {
        self.visible_given.unwrap_or(self.visible)
    }

    /// The slots, and the visible meshlets of a view that asks none of its own, a view of it keeps
    /// room for.
    pub(super) fn view_room(&self) -> (u32, u32) {
        let slots = self.declared.as_ref().map_or(0, |held| held.room.slots);
        (slots, self.visible_capacity())
    }

    /// The number of its last image.
    pub(super) fn images(&self) -> u64 {
        self.shared.link.images()
    }

    pub(super) fn report(&self) -> Option<SceneReport> {
        self.report.map(|report| SceneReport {
            publication_asked: self.publication_asked,
            ..report
        })
    }

    pub(super) fn meshes(&self) -> &[MeshReport] {
        &self.meshes
    }

    /// Gives its arrays back to the device, `at_once` or as the contributions let them go. What
    /// is left.
    pub(super) fn give_back(&mut self, device: &GpuDevice, at_once: bool) -> Left {
        self.declared = None;
        self.shared
            .scene
            .with(|scene| scene.card.give_back(device, at_once))
            .unwrap_or(Left::Refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The room of the list follows the scene by doublings, and falls only far under it. Fault to
    /// see failing: the room of each instance added, which compiles the passes at each.
    #[test]
    fn the_visible_room_moves_by_doublings() {
        let room = visible_room(0, 1_025);
        assert_eq!(room, 2_048);
        assert_eq!(visible_room(room, 2_048), room);
        assert_eq!(visible_room(room, 512), room);
        assert_eq!(visible_room(room, 511), 512);
        assert_eq!(visible_room(room, MOST_VISIBLE), MOST_VISIBLE);
    }
}

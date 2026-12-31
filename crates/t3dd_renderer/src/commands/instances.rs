//! What the commands of the instances of the scenes take and give, and the scenes that give their
//! room back.

use core::num::NonZeroU32;
use core::ops::Range;

use t3dd_base::RawHandle;
use t3dd_command::CommandError;
use t3dd_ecs::EntityHandle;
use t3dd_gpu::DeviceId;

use super::forms::ID_BYTES;
use super::policy::unknown_device;
use crate::codes::{SCENE_BUSY, UNKNOWN_ENTITY, UNKNOWN_VIEW};
use crate::scene::at;
use crate::scene::delta::{NONE, flags};
use crate::scene::model::{HeldInstance, SceneModel};
use crate::scene::table::Place;
use crate::state::{HeldScene, RenderModule};
use crate::view::desc::{ViewDesc, ViewOutputId};

/// Fixed (structure): the instances of a page that says no number. Not a setting: who asks says
/// another one by `limit`, for this answer alone.
const PAGE: u32 = 64;
/// Fixed (structure): the most instances one may ask at once: an answer a person or a program reads.
/// Not a setting: it is the range `limit` declares in the schema of the command, and `cursor` gives
/// the others.
const PAGE_MOST: u32 = 1024;
/// Fixed (structure): the slots a page looks at in one loan of the scene, which an image that begins
/// meanwhile misses. Not a setting: it changes no answer, only where a page is cut between two loans;
/// a longer loan would make images miss the scene, a shorter one only take more of them.
const SLOTS_LOOKED_AT: u32 = 4096;
/// Fixed (structure): the loans a page takes before it gives its cursor back, whatever it found. Not a
/// setting: it bounds the time of one command, and `cursor` goes on from there; no instance is lost.
const LOANS: u32 = 16;

/// The arguments of `render.instance.list`.
#[t3dd_command::command_args]
#[reflect(name = "render.instance_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct InstanceListArgs {
    /// The `next_cursor` of the page before; 0 for the first.
    pub cursor: u64,
    /// The instances of the page; 64 when 0.
    #[reflect(range(0..=PAGE_MOST))]
    pub limit: u32,
    /// The device, by its group; every device when absent.
    pub device: Option<u32>,
    /// Only those of this mesh, by its place in its scene, as `render.mesh.list` gives it.
    pub mesh: Option<u32>,
    /// Only those in one of these layers.
    pub layers: Option<u32>,
    /// Only those this view may show: of its world, visible and in one of its layers.
    #[reflect(length(1..=ID_BYTES))]
    pub view: Option<String>,
}

/// The arguments of `render.instance.get`.
#[t3dd_command::command_args]
#[reflect(name = "render.instance_get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct InstanceGetArgs {
    /// The entity, by its handle `<index>v<generation>`.
    #[reflect(length(1..=ID_BYTES))]
    pub entity: String,
}

/// Whether a view may show an instance.
#[t3dd_command::command_result]
#[reflect(name = "render.instance_view", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct InstanceView {
    /// The view.
    pub view: String,
    /// Whether the instance is visible and in one of the layers of the view. Whether the last image
    /// left it out for its place is not read back from the graphics card by instance.
    pub may_show: bool,
}

/// An instance the graphics card holds.
#[t3dd_command::command_result]
#[reflect(name = "render.instance_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct InstanceEntry {
    /// Its entity.
    pub entity: String,
    /// The device, by its group.
    pub device: u32,
    /// The world, by its track.
    pub world: u32,
    /// Its slot; absent while it waits for one.
    pub slot: Option<u32>,
    /// The block of its slot.
    pub block: Option<u32>,
    /// Its mesh, by its place in its scene; absent while the table of the meshes has no place for it.
    pub mesh: Option<u32>,
    /// Its set of materials; 0 for none.
    pub materials: u32,
    /// Its layers.
    pub layers: u32,
    /// Its flags: `visible`, `casts_shadow`, `two_sided`, `occluder`, `occludee`.
    pub flags: Vec<String>,
    /// The level of its mesh drawn: 0, the finest, the only one this build makes.
    pub level: u32,
    /// How it is ranged by its motion: `not_ranged` until this build ranges the instances so.
    pub mobility: String,
    /// The views of its world.
    pub views: Vec<InstanceView>,
}

/// A page of the instances.
#[t3dd_command::command_result]
#[reflect(name = "render.instance_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct InstanceListResult {
    /// The instances. A page may hold fewer than asked, or none, before the last one.
    pub instances: Vec<InstanceEntry>,
    /// What to give as `cursor` for the page after; 0 after the last.
    pub next_cursor: u64,
}

/// The arguments of `render.scene.trim`.
#[t3dd_command::command_args]
#[reflect(name = "render.scene_trim_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SceneTrimArgs {
    /// The device, by its group; the one served when absent.
    pub device: Option<u32>,
}

/// What a scene gives back.
#[t3dd_command::command_result]
#[reflect(name = "render.scene_trim_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SceneTrimResult {
    /// The device, by its group.
    pub device: u32,
    /// The bytes of the graphics card its scenes give back once their arrays are made anew; 0 when
    /// they hold no more than they need.
    pub bytes: u64,
}

/// The names of the flags of `word`.
fn flags_of(word: u16) -> Vec<String> {
    [
        (flags::VISIBLE, "visible"),
        (flags::CASTS_SHADOW, "casts_shadow"),
        (flags::TWO_SIDED, "two_sided"),
        (flags::OCCLUDER, "occluder"),
        (flags::OCCLUDEE, "occludee"),
    ]
    .into_iter()
    .filter(|(bit, _)| word & bit != 0)
    .map(|(_, name)| name.to_owned())
    .collect()
}

/// Whether `view` may show `held`, of its world.
fn may_show(view: &ViewDesc, held: &HeldInstance) -> bool {
    held.record.flags() & flags::VISIBLE != 0 && held.record.layers & view.layers != 0
}

/// The entity that holds an instance.
fn entity_of(held: &HeldInstance) -> Option<EntityHandle> {
    let generation = NonZeroU32::new(held.generation)?;
    Some(EntityHandle::from_raw(RawHandle::new(
        held.index, generation,
    )))
}

/// The views open, with what each shows.
fn views_of(render: &RenderModule) -> Vec<(ViewOutputId, ViewDesc)> {
    let views = render.views();
    views
        .board()
        .with(|table| table.iter().map(|(view, desc)| (view, *desc)).collect())
}

/// The instance `held` of `scene`, in `slot`; the slots by blocks of `block_slots`.
fn entry(
    scene: &HeldScene,
    (slot, block_slots): (u32, u32),
    held: &HeldInstance,
    views: &[(ViewOutputId, ViewDesc)],
) -> InstanceEntry {
    let record = held.record;
    InstanceEntry {
        entity: entity_of(held).map_or_else(String::new, |entity| entity.to_string()),
        device: scene.device.0,
        world: scene.world.to_raw().into(),
        slot: Some(slot),
        block: Some(slot / block_slots),
        mesh: (record.mesh != NONE).then_some(record.mesh),
        materials: record.materials,
        layers: record.layers,
        flags: flags_of(record.flags()),
        level: 0,
        mobility: NOT_RANGED.to_owned(),
        views: views
            .iter()
            .filter(|(_, desc)| desc.world == scene.world)
            .map(|(view, desc)| InstanceView {
                view: view.to_string(),
                may_show: may_show(desc, held),
            })
            .collect(),
    }
}

/// Fixed (format): the word of an instance no list ranges by its motion.
const NOT_RANGED: &str = "not_ranged";

/// The refusal of a scene an image reads now.
fn busy() -> CommandError {
    CommandError::new(
        SCENE_BUSY,
        t3dd_base::message!("an image reads the scene at this instant"; hint = "ask again"),
    )
}

/// The instances of `model` that `wanted` keeps, each with its slot, from `first` on, `most` at most, with
/// where the page after starts; `None` after the last slot.
fn page_of(
    model: &SceneModel,
    (first, most): (u32, usize),
    wanted: &impl Fn(&HeldInstance) -> bool,
) -> (Vec<(u32, HeldInstance)>, Option<u32>) {
    let end = model.reached();
    let looked_at: Range<u32> = first..end.min(first.saturating_add(SLOTS_LOOKED_AT));
    let mut found = Vec::new();
    for slot in looked_at.clone() {
        if let Some(held) = model.instance(slot).filter(wanted) {
            found.push((slot, held));
            if found.len() >= most {
                return (found, Some(slot + 1).filter(|next| *next < end));
            }
        }
    }
    (found, Some(looked_at.end).filter(|next| *next < end))
}

/// The page `args` asks. Its cursor is the rank of a scene and a slot of it: an instance that comes
/// or leaves meanwhile moves no other.
pub(crate) fn list(
    render: &RenderModule,
    args: &InstanceListArgs,
) -> Result<InstanceListResult, CommandError> {
    let views = views_of(render);
    let view = args
        .view
        .as_deref()
        .map(|text| {
            let is_asked = |(view, _): &&(ViewOutputId, ViewDesc)| view.to_string() == text;
            views.iter().find(is_asked).map(|(_, desc)| *desc).ok_or_else(|| {
                CommandError::new(
                    UNKNOWN_VIEW,
                    t3dd_base::message!("no view {view} is open", view = text; hint = "render.view.list gives the views open"),
                )
            })
        })
        .transpose()?;
    let scenes: Vec<&HeldScene> = render
        .held()
        .iter()
        .filter(|held| args.device.is_none_or(|device| device == held.device.0))
        .filter(|held| view.is_none_or(|view| view.world == held.world))
        .collect();
    let (slot, rank) = (
        t3dd_base::low_half(args.cursor),
        t3dd_base::high_half(args.cursor),
    );
    let Some(scene) = scenes.get(at(rank)) else {
        return Ok(InstanceListResult::default());
    };
    let most = if args.limit == 0 { PAGE } else { args.limit };
    let wanted = |held: &HeldInstance| {
        args.mesh.is_none_or(|mesh| mesh == held.record.mesh)
            && args
                .layers
                .is_none_or(|layers| layers & held.record.layers != 0)
            && view.is_none_or(|view| may_show(&view, held))
    };
    let shared = scene.shared.upgrade().ok_or_else(busy)?;
    // An image that begins during a loan misses the scene: each is short, and the entries are written
    // after them all.
    let (mut found, mut next, mut block_slots) = (Vec::new(), Some(slot), 1);
    for loan in 0..LOANS {
        let left = at(most).saturating_sub(found.len());
        let Some(first) = next.filter(|_| left > 0) else {
            break;
        };
        let read = shared.scene.with(|held| {
            let page = page_of(&held.model, (first, left), &wanted);
            (page, held.model.block_slots())
        });
        match read {
            Some(((more, after), slots)) => {
                found.extend(more);
                (next, block_slots) = (after, slots);
            }
            None if loan == 0 => return Err(busy()),
            // An image has it: the page ends here, its cursor after what was read.
            None => break,
        }
    }
    let instances = found
        .iter()
        .map(|(slot, held)| entry(scene, (*slot, block_slots), held, &views))
        .collect();
    let next = match next {
        Some(slot) => Some((slot, rank)),
        None => Some((0, rank + 1)).filter(|(_, rank)| at(*rank) < scenes.len()),
    };
    Ok(InstanceListResult {
        instances,
        next_cursor: next.map_or(0, |(slot, rank)| t3dd_base::word_of_halves(slot, rank)),
    })
}

/// The instance of the entity `args` names.
pub(crate) fn get(
    render: &RenderModule,
    args: &InstanceGetArgs,
) -> Result<InstanceEntry, CommandError> {
    let unknown = || {
        CommandError::new(
            UNKNOWN_ENTITY,
            t3dd_base::message!("no scene of the render holds the entity {entity}", entity = args.entity.as_str(); hint = "an entity is its handle `<index>v<generation>`; render.instance.list gives those drawn, and a view must show their world"),
        )
    };
    let entity = EntityHandle::parse(&args.entity).map_err(|_| unknown())?;
    let index = entity.raw().index();
    let views = views_of(render);
    for scene in render.held() {
        let Some(shared) = scene.shared.upgrade() else {
            continue;
        };
        let found = shared.scene.with(|held| {
            let model = &held.model;
            match model.place(index) {
                Place::Slot(slot) => model
                    .instance(slot)
                    .filter(|held| entity_of(held) == Some(entity))
                    .map(|held| entry(scene, (slot, model.block_slots()), &held, &views)),
                Place::Waiting(case) => {
                    let generation = model.waiting_generation(case);
                    (generation == Some(entity.raw().generation().get())).then(|| InstanceEntry {
                        entity: entity.to_string(),
                        device: scene.device.0,
                        world: scene.world.to_raw().into(),
                        mobility: NOT_RANGED.to_owned(),
                        ..InstanceEntry::default()
                    })
                }
                Place::None => None,
            }
        });
        if let Some(found) = found.ok_or_else(busy)? {
            return Ok(found);
        }
    }
    Err(unknown())
}

/// The device `args` asks and what its scenes would give back.
pub(crate) fn to_trim(
    render: &RenderModule,
    args: &SceneTrimArgs,
) -> Result<SceneTrimResult, CommandError> {
    let served = render.report().device.map(|device| device.0);
    let device = args.device.or(served).unwrap_or_default();
    if served != Some(device) {
        return Err(unknown_device(device));
    }
    let of_device = render
        .scenes()
        .iter()
        .filter(|held| held.device.0 == device);
    Ok(SceneTrimResult {
        device,
        bytes: of_device.map(|held| held.spare_bytes).sum(),
    })
}

/// Has the scenes `args` asks give back their room: what they give.
pub(crate) fn trim(
    render: &mut RenderModule,
    args: &SceneTrimArgs,
) -> Result<SceneTrimResult, CommandError> {
    let given = to_trim(render, args)?;
    if given.bytes > 0 {
        render.trim(DeviceId(given.device));
    }
    Ok(given)
}

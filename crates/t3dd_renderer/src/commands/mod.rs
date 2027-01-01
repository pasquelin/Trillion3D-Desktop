//! The commands of the domain `render`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9): the reads of the module, of the scene of the card, of its meshes and of the culling, the
//! views and the aids drawn over them. A read gives what the last point of service noted; a view
//! opened, changed or closed is drawn so from the next one.

mod aids;
pub(crate) mod card;
mod forms;
pub(crate) mod instances;
mod mesh_edit;
mod policy;
pub(crate) mod stats;

use t3dd_base::{HasErrorCode as _, StableId};
use t3dd_command::{CommandError, WorldRead};
use t3dd_ecs::{EntityHandle, World};
use t3dd_render_graph::RenderOutputId;

use crate::codes::{UNKNOWN_ENTITY, UNKNOWN_OUTPUT, UNKNOWN_VIEW};
use crate::error::RenderError;
use crate::state::RenderModule;
use crate::view::desc::ViewOutputId;

pub(crate) use forms::always_recorded;
pub use mesh_edit::{MeshGenerator, MeshRecipe};

/// The refusal `error` of the render as a command gives it: its code, and what it says.
fn refusal(error: RenderError) -> CommandError {
    CommandError::new(
        error.code(),
        t3dd_base::message!("{why}", why = error.to_string()),
    )
}

/// The view `text` names.
fn view_of(text: &str) -> Result<ViewOutputId, CommandError> {
    ViewOutputId::parse(text).map_err(|_| {
        CommandError::new(
            UNKNOWN_VIEW,
            t3dd_base::message!("a view is its identifier `<slot>v<generation>`, not {text}", text = text; hint = "render.view.list gives the views open"),
        )
    })
}

/// The output `text` names, or the first one when it names none.
fn output_of(render: &RenderModule, text: Option<&str>) -> Result<RenderOutputId, CommandError> {
    let mut outputs = render.report().outputs.iter().map(|held| held.output);
    let found = match text {
        Some(text) => outputs.find(|output| output.to_text() == text),
        None => outputs.next(),
    };
    found.ok_or_else(|| {
        CommandError::new(
            UNKNOWN_OUTPUT,
            t3dd_base::message!("no output of a window is {asked}", asked = text.unwrap_or("open"); hint = "render.status gives the outputs, render.view.list what each shows"),
        )
    })
}

/// The entity `text` names in `world`, which has a placement there.
fn camera_of(world: &World, text: &str) -> Result<EntityHandle, CommandError> {
    let entity = match StableId::parse(text) {
        Ok(id) => world.find_stable(id),
        Err(_) => EntityHandle::parse(text).ok(),
    };
    entity
        .filter(|entity| crate::module::placement_of(world, *entity).is_some())
        .ok_or_else(|| {
            CommandError::new(
                UNKNOWN_ENTITY,
                t3dd_base::message!("no entity {text} has a placement in the world of the view", text = text; hint = "an entity is its handle `<index>v<generation>` or its stable identity; give it a placement to see from it"),
            )
        })
}

/// The world a command is played in.
fn world_of(world: &dyn WorldRead) -> Result<&World, CommandError> {
    world.as_any().downcast_ref::<World>().ok_or_else(|| {
        CommandError::new(
            UNKNOWN_ENTITY,
            t3dd_base::message!("this command reads the world of the program: it has none here"),
        )
    })
}

#[t3dd_command::command_set(module = "render")]
mod set {
    use t3dd_base::NameKey;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, DestroyCtx, HandlerResult, ObserveCtx, Plan,
    };

    use super::aids::{
        HelperBatchEntry, HelpersAddArgs, HelpersClearArgs, HelpersClearResult, batch_of, lasting,
    };
    use super::forms::{
        DrawnOutputEntry, ID_BYTES, MeshEntry, MeshListArgs, MeshListResult, PathEntry,
        PipelineEntry, StatusArgs, StatusResult, ViewArgs, ViewEntry, ViewListArgs, ViewListResult,
        ViewOpenArgs, ViewSetArgs,
    };
    use super::instances::{
        InstanceEntry, InstanceGetArgs, InstanceListArgs, InstanceListResult, SceneTrimArgs,
        SceneTrimResult,
    };
    use super::mesh_edit::{MeshCreateArgs, MeshDestroyArgs, MeshDetail, MeshGetArgs, NamedMesh};
    use super::policy::{PolicyList, PolicyListArgs, PolicySetArgs};
    use super::stats::{StatsReadArgs, StatsReadResult};
    use super::{camera_of, output_of, refusal, view_of, world_of};
    use crate::codes::{
        CAPABILITY_MISSING, HELPERS_FULL, HELPERS_INVALID, MESH_INVALID, MESH_NAME_FINGERPRINT,
        SCENE_BUSY, UNKNOWN_DEVICE, UNKNOWN_ENTITY, UNKNOWN_HELPERS, UNKNOWN_MESH, UNKNOWN_OUTPUT,
        UNKNOWN_VIEW, VIEW_INVALID, VIEW_OVER_CAPACITY, VIEWS_FULL,
    };
    use crate::error::RenderError;
    use crate::helpers::HelperBatch;
    use crate::scene::at;
    use crate::state::{RenderModule, SceneReport, ViewCounts};
    use crate::view::desc::{CameraSource, ViewChange, ViewDesc, ViewOutputId};

    /// The arguments of `render.scene.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "render.scene_get_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SceneGetArgs {
        /// The device, by its group; every device when absent.
        pub device: Option<u32>,
    }

    /// The scene of a graphics card.
    #[t3dd_command::command_result]
    #[reflect(name = "render.scene_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SceneEntry {
        /// The device, by its group.
        pub device: u32,
        /// The world, by its track.
        pub world: u32,
        /// The instances the card holds.
        pub instances: u32,
        /// The instances that wait for a slot.
        pub waiting: u32,
        /// The instances whose mesh is not on the card yet: not drawn.
        pub mesh_pending: u32,
        /// The slots there are.
        pub capacity: u32,
        /// The meshes.
        pub meshes: u32,
        /// The meshlets of the meshes on the card.
        pub meshlets: u64,
        /// The triangles of the meshes on the card, each mesh once.
        pub triangles: u64,
        /// The visible meshlets a view without a room of its own asks room for
        /// (`render.cull.visible_capacity`, or its rule).
        pub visible_capacity: u32,
        /// The bytes the last image that left sent to the card for the scene.
        pub sent_bytes: u64,
        /// The version of the scene: raised by an instance added, changed or removed.
        pub scene_version: u64,
        /// The last step in which an instance moved.
        pub last_move_step: Option<u64>,
        /// The bytes on the card: the records.
        pub card_records_bytes: u64,
        /// The bytes on the card: the placements.
        pub card_placements_bytes: u64,
        /// The bytes on the card: the ranks in the culling.
        pub card_ranks_bytes: u64,
        /// The bytes on the card: the places of the entities.
        pub card_entities_bytes: u64,
        /// The bytes on the card: the geometry of the meshes.
        pub card_geometry_bytes: u64,
        /// The bytes on the processor: the records and who holds each slot.
        pub records_bytes: u64,
        /// The bytes on the processor: the sources of the meshes.
        pub mesh_sources_bytes: u64,
        /// The bytes on the processor: the table of the entities and the lists of the slots.
        pub tables_bytes: u64,
        /// The instances added then removed before the card was told.
        pub never_entered: u64,
        /// The instances that found no place, brought back by a complete publication.
        pub instances_lost: u64,
        /// The growths the budget refused.
        pub growths_refused: u64,
        /// The records of placement an image had no room for.
        pub placements_lost: u64,
        /// The complete publications asked to repair them.
        pub republished: u64,
        /// The bytes an image may hold of records of placement.
        pub step_records_bytes: u64,
    }

    impl SceneEntry {
        fn of(report: &SceneReport) -> Self {
            Self {
                device: report.device.0,
                world: report.world.to_raw().into(),
                instances: report.instances,
                waiting: report.waiting,
                mesh_pending: report.mesh_pending,
                capacity: report.capacity,
                meshes: report.meshes,
                meshlets: report.meshlets,
                triangles: report.triangles,
                visible_capacity: report.visible_capacity,
                sent_bytes: report.sent_bytes,
                scene_version: report.facts.scene_version,
                last_move_step: report.facts.last_render_move_step,
                card_records_bytes: report.memory.card_records,
                card_placements_bytes: report.memory.card_placements,
                card_ranks_bytes: report.memory.card_ranks,
                card_entities_bytes: report.memory.card_entities,
                card_geometry_bytes: report.geometry_bytes,
                records_bytes: report.memory.records,
                mesh_sources_bytes: report.memory.sources,
                tables_bytes: report.memory.tables,
                never_entered: report.counts.never_entered,
                instances_lost: report.counts.lost,
                growths_refused: report.counts.growths_refused,
                placements_lost: report.placements_lost,
                republished: report.republished,
                step_records_bytes: report.step_records_bytes,
            }
        }
    }

    /// The scenes of the graphics cards.
    #[t3dd_command::command_result]
    #[reflect(name = "render.scene_get_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SceneGetResult {
        /// One per device.
        pub scenes: Vec<SceneEntry>,
    }

    /// The scene each graphics card holds: its instances, its meshes, its memory, its version.
    #[command(name = "render.scene.get", effect = observe, scope = global, idempotent, example(args = "{}"), example(args = "{\"device\":0}"))]
    fn render_scene_get(
        args: &SceneGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<SceneGetResult, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|state| SceneGetResult {
            scenes: state
                .scenes()
                .iter()
                .filter(|scene| args.device.is_none_or(|device| device == scene.device.0))
                .map(SceneEntry::of)
                .collect(),
        })
    }

    /// The arguments of `render.cull.read`.
    #[t3dd_command::command_args]
    #[reflect(name = "render.cull_read_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CullReadArgs {
        /// The view, by its identifier; every view when absent.
        #[reflect(length(1..=ID_BYTES))]
        pub view: Option<String>,
        /// The last images to give of each view, the newest first, as many as
        /// `render.stats.history_ms` keeps; the last one alone when absent.
        #[reflect(range(1..=65_536))]
        pub images: Option<u32>,
    }

    /// What the culling of a view kept and left out, in one image.
    #[t3dd_command::command_result]
    #[reflect(name = "render.cull_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CullEntry {
        /// The view.
        pub view: String,
        /// The image the counts are of.
        pub image: u64,
        /// The instances tested.
        pub instances_tested: u32,
        /// The instances kept.
        pub instances_kept: u32,
        /// Those not visible, without a layer in common or a placement.
        pub instances_hidden: u32,
        /// Those left out by their distance.
        pub instances_by_distance: u32,
        /// Those out of the field of view.
        pub instances_by_frustum: u32,
        /// Those whose mesh is not there yet.
        pub mesh_pending: u32,
        /// The meshlets tested.
        pub meshlets_tested: u32,
        /// The meshlets kept.
        pub meshlets_kept: u32,
        /// Those out of the field of view.
        pub meshlets_by_frustum: u32,
        /// Those facing away as a whole.
        pub meshlets_by_cone: u32,
        /// Those over no centre of a pixel.
        pub meshlets_by_size: u32,
        /// Those the list had no room for: not drawn.
        pub overflow: u32,
        /// The triangles drawn.
        pub triangles: u32,
        /// The indirect draws that drew something: one per group of the view that holds a meshlet.
        pub draws: u32,
    }

    impl CullEntry {
        fn of(report: &ViewCounts) -> Self {
            let counts = &report.counts;
            Self {
                view: report.view.to_string(),
                image: report.image,
                instances_tested: counts.instances_tested,
                instances_kept: counts.instances_kept,
                instances_hidden: counts.instances_hidden,
                instances_by_distance: counts.instances_by_distance,
                instances_by_frustum: counts.instances_by_frustum,
                mesh_pending: counts.mesh_pending,
                meshlets_tested: counts.meshlets_tested,
                // The card counts those asked, past the room of the list included.
                meshlets_kept: counts
                    .meshlets_kept
                    .saturating_sub(counts.meshlets_overflow),
                meshlets_by_frustum: counts.meshlets_by_frustum,
                meshlets_by_cone: counts.meshlets_by_cone,
                meshlets_by_size: counts.meshlets_by_size,
                overflow: counts.meshlets_overflow,
                triangles: counts.triangles,
                draws: counts.draws,
            }
        }
    }

    /// The counts of the culling, by view.
    #[t3dd_command::command_result]
    #[reflect(name = "render.cull_read_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CullReadResult {
        /// One per image of each view that drew some, the newest first.
        pub views: Vec<CullEntry>,
    }

    /// What the graphics card kept and left out of the last images it is done with, by view.
    #[command(name = "render.cull.read", effect = observe, scope = global, idempotent, errors(UNKNOWN_VIEW), example(args = "{}"), example(args = "{\"view\":\"0v1\",\"images\":8}"))]
    fn render_cull_read(
        args: &CullReadArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<CullReadResult, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|state| {
            let views: Vec<CullEntry> = state
                .last_counts(args.images.map_or(1, at))
                .filter(|held| args.view.as_ref().is_none_or(|view| *view == held.view.to_string()))
                .map(CullEntry::of)
                .collect();
            if let (Some(view), true) = (&args.view, views.is_empty()) {
                return Err(CommandError::new(
                    UNKNOWN_VIEW,
                    t3dd_base::message!("no view {view} drew an image", view = view; hint = "call render.cull.read without a view to list them"),
                ));
            }
            Ok(CullReadResult { views })
        })?
    }

    /// The state of the render: its device, its pipelines, its paths, its outputs.
    #[command(name = "render.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn render_status(
        _args: &StatusArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatusResult, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| {
            let report = render.report();
            let sum = |count: fn(&SceneReport) -> u64| render.scenes().iter().map(count).sum();
            StatusResult {
                device: report.device.map(|device| device.0),
                working_color_space: crate::view::contribution::WORKING_COLOR_SPACE
                    .known_text()
                    .unwrap_or_default()
                    .to_owned(),
                pipelines: report
                    .pipelines
                    .iter()
                    .map(|(recipe, line)| PipelineEntry::of(recipe, *line))
                    .collect(),
                paths: PathEntry::all(report.device.and_then(|device| render.policy_of(device))),
                outputs: report.outputs.iter().map(DrawnOutputEntry::of).collect(),
                always_recorded: super::always_recorded(render.hooks()),
                instances: sum(|scene| scene.instances.into()),
                waiting: sum(|scene| scene.waiting.into()),
                mesh_pending: sum(|scene| scene.mesh_pending.into()),
                changes_applied: sum(|scene| scene.changes_applied),
                meshes_building: report.meshes_building,
                overflow: render
                    .counts()
                    .map(|held| u64::from(held.counts.meshlets_overflow))
                    .sum(),
                sections_failed: report.sections_failed,
            }
        })
    }

    /// The meshes of the scenes: their source, their state, how many instances name each.
    #[command(name = "render.mesh.list", effect = observe, scope = global, idempotent, example(args = "{}"), example(args = "{\"cursor\":16,\"limit\":16}"))]
    fn render_mesh_list(
        args: &MeshListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<MeshListResult, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| {
            let meshes = render.meshes();
            let first = at(args.cursor).min(meshes.len());
            let most = if args.limit == 0 {
                meshes.len()
            } else {
                at(args.limit)
            };
            let end = first.saturating_add(most).min(meshes.len());
            MeshListResult {
                meshes: meshes[first..end].iter().map(MeshEntry::of).collect(),
                next_cursor: if end < meshes.len() {
                    t3dd_base::saturated_u32(end)
                } else {
                    0
                },
            }
        })
    }

    /// A mesh: its levels, how full its meshlets are, its bytes on the graphics card.
    #[command(name = "render.mesh.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_MESH), example(args = "{\"mesh\":0}"), example(args = "{\"name\":\"rock\"}"))]
    fn render_mesh_get(
        args: &MeshGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<MeshDetail, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| super::mesh_edit::detail(render, args))?
    }

    /// Register a mesh under a name: a basic shape, or one made from a seed.
    ///
    /// It is built in the background: `render.mesh_ready` says it, then the entities whose mesh is
    /// that name draw it. A name registered again takes its new shape.
    #[command(
        name = "render.mesh.create",
        effect = control,
        scope = global,
        errors(MESH_INVALID, MESH_NAME_FINGERPRINT),
        example(args = "{\"name\":\"rock\",\"generator\":{\"recipe\":\"varied\",\"seed\":7,\"size\":0.5}}"),
    )]
    fn render_mesh_create(
        args: &MeshCreateArgs,
        result: &mut NamedMesh,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx.with_module_state::<RenderModule, _>(|render| {
            super::mesh_edit::create(render, args)
        })??;
        Ok(Applied::Done)
    }

    /// What `render.mesh.create` would register.
    #[plan]
    fn render_mesh_create_plan(
        args: &MeshCreateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let made = ctx.with_module_state::<RenderModule, _>(|render| {
            super::mesh_edit::planned(render, args)
        })??;
        Ok(Plan {
            summary: format!("the mesh {} would be registered, then built", made.name),
            ..Plan::default()
        })
    }

    /// Forget a mesh registered under a name; the entities that name it draw nothing any more.
    ///
    /// It gives what the mesh was: `render.mesh.create` registers it again.
    #[command(name = "render.mesh.destroy", effect = destroy, undone_by = "render.mesh.create", scope = global, errors(MESH_INVALID, UNKNOWN_MESH), example(args = "{\"name\":\"rock\"}"))]
    fn render_mesh_destroy(
        args: &MeshDestroyArgs,
        ctx: &mut DestroyCtx<'_>,
    ) -> Result<NamedMesh, CommandError> {
        let held = t3dd_command::with_resource_mut::<RenderModule, _>(ctx.world()?, |render| {
            super::mesh_edit::destroy(render, args)
        })??;
        ctx.site().undone_by(
            RenderMeshCreateCommand::NAME,
            &MeshCreateArgs {
                name: held.name.clone(),
                shape: Some(held.shape),
                generator: None,
                key: held.key,
            },
        );
        Ok(held)
    }

    /// What `render.mesh.destroy` would forget.
    #[plan]
    fn render_mesh_destroy_plan(
        args: &MeshDestroyArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| {
            super::mesh_edit::registered(render, args).map(drop)
        })??;
        Ok(Plan {
            summary: format!("the mesh {} would leave every scene", args.name),
            ..Plan::default()
        })
    }

    /// The instances the graphics card holds, by pages: their entity, their slot, their mesh.
    #[command(name = "render.instance.list", effect = observe, scope = global, idempotent, errors(UNKNOWN_VIEW, SCENE_BUSY), example(args = "{}"), example(args = "{\"view\":\"0v1\",\"mesh\":0,\"limit\":16}"))]
    fn render_instance_list(
        args: &InstanceListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<InstanceListResult, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| super::instances::list(render, args))?
    }

    /// What the graphics card holds of an entity: its slot, its mesh, the views that may show it.
    #[command(name = "render.instance.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_ENTITY, SCENE_BUSY), example(args = "{\"entity\":\"0v1\"}"))]
    fn render_instance_get(
        args: &InstanceGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<InstanceEntry, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| super::instances::get(render, args))?
    }

    /// Give back the memory of the graphics card the scenes hold past their need.
    ///
    /// Their arrays are made anew at their size: the objects come back as they are sent again. Nothing
    /// happens when there is nothing to give back.
    #[command(name = "render.scene.trim", effect = control, scope = global, errors(UNKNOWN_DEVICE), example(args = "{}"), example(args = "{\"device\":0}"))]
    fn render_scene_trim(
        args: &SceneTrimArgs,
        result: &mut SceneTrimResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx.with_module_state::<RenderModule, _>(|render| {
            super::instances::trim(render, args)
        })??;
        Ok(Applied::Done)
    }

    /// What `render.scene.trim` would give back.
    #[plan]
    fn render_scene_trim_plan(
        args: &SceneTrimArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let given = ctx.with_module_state::<RenderModule, _>(|render| {
            super::instances::to_trim(render, args)
        })??;
        Ok(Plan {
            summary: format!("the scenes would give back {} bytes", given.bytes),
            ..Plan::default()
        })
    }

    /// What the last images did: changes, bytes sent, passes, times of the graphics card.
    ///
    /// The passes are those recorded, taken again and left out. The times are given by pass.
    #[command(name = "render.stats.read", effect = observe, scope = global, idempotent, example(args = "{}"), example(args = "{\"images\":8}"))]
    fn render_stats_read(
        args: &StatsReadArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatsReadResult, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| {
            let device = super::card::device_of(render, ctx.world());
            super::stats::read(render, args, device.as_deref())
        })
    }

    /// The ways to draw that depend on the graphics card, and how each was decided.
    #[command(name = "render.policy.list", effect = observe, scope = global, idempotent, example(args = "{}"), example(args = "{\"device\":0}"))]
    fn render_policy_list(
        args: &PolicyListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PolicyList, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| {
            super::policy::lines_of(render, args.device)
        })
    }

    /// Force a way to draw of a graphics card, or give it back to the measure with `auto`.
    ///
    /// Only what this build draws with can be forced: `drawn_with` of `render.policy.list`.
    #[command(
        name = "render.policy.set",
        effect = control,
        scope = global,
        errors(UNKNOWN_DEVICE, CAPABILITY_MISSING),
        example(args = "{\"device\":0,\"key\":\"raster_path\",\"value\":\"auto\"}"),
    )]
    fn render_policy_set(
        args: &PolicySetArgs,
        result: &mut PolicyList,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result =
            ctx.with_module_state::<RenderModule, _>(|render| super::policy::set(render, args))??;
        Ok(Applied::Done)
    }

    /// What `render.policy.set` would force.
    #[plan]
    fn render_policy_set_plan(
        args: &PolicySetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| super::policy::check(render, args))??;
        Ok(Plan {
            summary: format!("the line {} would be {}", args.key, args.value),
            ..Plan::default()
        })
    }

    /// The entry of `view`.
    fn entry(render: &RenderModule, view: ViewOutputId) -> Result<ViewEntry, CommandError> {
        let views = render.views();
        let (desc, sizes) = views
            .board()
            .with(|table| table.get(view).map(|desc| (*desc, table.sizes(desc))))
            .map_err(refusal)?;
        let scene = render.scenes().iter().find(|held| held.world == desc.world);
        let mut rooms = render.report().rooms.iter();
        let granted = rooms
            .find(|room| room.view == view)
            .map(|room| room.granted);
        let scene = scene.map(|scene| {
            let asked = desc.rules.visible_capacity;
            let room = granted.or(asked).unwrap_or(scene.visible_capacity);
            (scene, room)
        });
        Ok(ViewEntry::of(
            (view, &desc),
            (views.image(view), views.texture(view)),
            render.hooks(),
            (sizes, scene),
        ))
    }

    /// The views open: what each shows, on which output, and its last image.
    #[command(name = "render.view.list", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{}"), example(args = "{\"output\":\"0v1\"}"))]
    fn render_view_list(
        args: &ViewListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ViewListResult, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| {
            let output = args
                .output
                .as_deref()
                .map(|text| output_of(render, Some(text)))
                .transpose()?;
            let open: Vec<ViewOutputId> = render.views().board().with(|table| {
                table
                    .iter()
                    .filter(|(_, desc)| output.is_none_or(|output| output == desc.output))
                    .map(|(view, _)| view)
                    .collect()
            });
            let views = open
                .into_iter()
                .map(|view| entry(render, view))
                .collect::<Result<_, _>>()?;
            Ok(ViewListResult { views })
        })?
    }

    /// A view: how it is seen, its rules, its sections, what it draws in, its last image.
    ///
    /// `card` gives the times of the graphics card by pass of its last image that was timed.
    #[command(name = "render.view.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_VIEW), example(args = "{\"view\":\"0v1\"}"))]
    fn render_view_get(args: &ViewArgs, ctx: &ObserveCtx<'_>) -> Result<ViewEntry, CommandError> {
        let view = view_of(&args.view)?;
        ctx.with_module_state::<RenderModule, _>(|render| {
            let device = super::card::device_of(render, ctx.world());
            let card = super::card::of_view(render, device.as_deref(), view);
            Ok(ViewEntry {
                card: Some(card),
                ..entry(render, view)?
            })
        })?
    }

    /// Open a view: the scene seen by the camera of an entity, drawn on an output.
    ///
    /// Its passes are declared at the next point of service and compiled in the background: its
    /// first image follows. `render.view.get` says it.
    #[command(
        name = "render.view.open",
        effect = control,
        scope = global,
        errors(UNKNOWN_OUTPUT, UNKNOWN_ENTITY, VIEWS_FULL, VIEW_INVALID, VIEW_OVER_CAPACITY, CAPABILITY_MISSING),
        example(args = "{\"camera\":\"0v1\"}"),
    )]
    fn render_view_open(
        args: &ViewOpenArgs,
        result: &mut ViewEntry,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let camera = camera_of(world_of(ctx.world()?)?, &args.camera)?;
        *result = ctx.with_module_state::<RenderModule, _>(|render| {
            let opened = render
                .views()
                .open_view(desc_of(args, camera, render)?)
                .map_err(refusal)?;
            entry(render, opened)
        })??;
        Ok(Applied::Done)
    }

    /// The description `args` asks, seen from `camera`.
    fn desc_of(
        args: &ViewOpenArgs,
        camera: t3dd_ecs::EntityHandle,
        render: &RenderModule,
    ) -> Result<ViewDesc, CommandError> {
        let name = args.name.as_deref().unwrap_or(args.kind.name());
        Ok(ViewDesc {
            name: NameKey::new(name).map_err(|error| {
                CommandError::new(
                    VIEW_INVALID,
                    t3dd_base::message!(
                        "the name of the view is refused: {why}",
                        why = error.to_string()
                    ),
                )
            })?,
            output: output_of(render, args.output.as_deref())?,
            world: t3dd_base::TrackId::MAIN,
            kind: args.kind,
            projection: args.projection.unwrap_or_default(),
            camera: CameraSource::Entity(camera),
            extent: super::forms::extent_of(args.extent_px.as_deref()).unwrap_or_default(),
            layers: args.layers.unwrap_or(crate::view::desc::ALL_LAYERS),
            rules: args.rules.unwrap_or_default(),
        })
    }

    /// What `render.view.open` would open.
    #[plan]
    fn render_view_open_plan(
        args: &ViewOpenArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let desc = ctx.with_module_state::<RenderModule, _>(|render| {
            // The camera is looked for as the command is played: the plan reads no world.
            desc_of(args, t3dd_ecs::EntityHandle::DANGLING, render)
        })??;
        desc.check().map_err(refusal)?;
        Ok(Plan {
            summary: format!(
                "a view seen from {} would be drawn on the output {}",
                args.camera,
                desc.output.to_text()
            ),
            ..Plan::default()
        })
    }

    /// Change a view: its projection, its camera, its size, its layers or its rules.
    ///
    /// What is absent stays. Seen from the next image: nothing is compiled.
    #[command(
        name = "render.view.set",
        effect = control,
        scope = global,
        errors(UNKNOWN_VIEW, UNKNOWN_ENTITY, VIEW_INVALID, VIEW_OVER_CAPACITY, CAPABILITY_MISSING),
        example(args = "{\"view\":\"0v1\",\"extent_px\":[640,360]}"),
    )]
    fn render_view_set(
        args: &ViewSetArgs,
        result: &mut ViewEntry,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let view = view_of(&args.view)?;
        let camera = match &args.camera {
            Some(text) => {
                let camera = camera_of(world_of(ctx.world()?)?, text)?;
                Some(CameraSource::Entity(camera))
            }
            None => None,
        };
        let change = ViewChange {
            projection: args.projection,
            camera,
            extent: super::forms::extent_of(args.extent_px.as_deref()),
            layers: args.layers,
            rules: args.rules,
        };
        *result = ctx.with_module_state::<RenderModule, _>(|render| {
            render.views().set_view(view, change).map_err(refusal)?;
            entry(render, view)
        })??;
        Ok(Applied::Done)
    }

    /// What `render.view.set` would change.
    #[plan]
    fn render_view_set_plan(
        args: &ViewSetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let view = view_of(&args.view)?;
        ctx.with_module_state::<RenderModule, _>(|render| entry(render, view))??;
        Ok(Plan {
            summary: format!("the view {view} would be drawn as asked from its next image"),
            ..Plan::default()
        })
    }

    /// The batch `args` asks.
    fn helpers_of(
        args: &HelpersAddArgs,
        render: &RenderModule,
    ) -> Result<HelperBatch, CommandError> {
        let grid = render.views().board().with(|table| table.helper_grid());
        batch_of(args, &grid).map_err(|why| {
            CommandError::new(HELPERS_INVALID, t3dd_base::message!("{why}", why = why))
        })
    }

    /// Add lines, boxes, spheres, arrows, handles or a grid over a view, outside its scene.
    ///
    /// They stay for the time asked, or until `render.helpers.clear`. What the editor draws of its
    /// own, its grid and its handles, is apart.
    #[command(
        name = "render.helpers.add",
        effect = control,
        scope = global,
        errors(UNKNOWN_VIEW, HELPERS_INVALID, HELPERS_FULL),
        example(args = "{\"view\":\"0v1\",\"kind\":\"boxes\",\"items\":[{\"from\":[-1.0,0.0,-1.0],\"to\":[1.0,2.0,1.0]}],\"duration_ms\":2000}"),
    )]
    fn render_helpers_add(
        args: &HelpersAddArgs,
        result: &mut HelperBatchEntry,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let view = view_of(&args.view)?;
        *result = ctx.with_module_state::<RenderModule, _>(|render| {
            let batch = helpers_of(args, render)?;
            let shown = render.views().show_helpers(view, batch, lasting(args));
            shown
                .map(|id| HelperBatchEntry::drawn(args, view, id))
                .map_err(refusal)
        })??;
        Ok(Applied::Done)
    }

    /// What `render.helpers.add` would draw.
    #[plan]
    fn render_helpers_add_plan(
        args: &HelpersAddArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let view = view_of(&args.view)?;
        ctx.with_module_state::<RenderModule, _>(|render| helpers_of(args, render).map(drop))??;
        shown_in(ctx, view, None)?;
        Ok(Plan {
            summary: format!(
                "{} aids would be drawn over the view {view}",
                args.items.len()
            ),
            ..Plan::default()
        })
    }

    /// The batches of aids the commands show in `view`, or the one of the number `batch`.
    fn shown_in(
        ctx: &ObserveCtx<'_>,
        view: ViewOutputId,
        batch: Option<u32>,
    ) -> Result<usize, CommandError> {
        ctx.with_module_state::<RenderModule, _>(|render| {
            let is_asked = |id: u64| batch.is_none_or(|batch| u64::from(batch) == id);
            render.views().board().with(|table| {
                let shown = table.shown_helpers(view).map_err(refusal)?;
                Ok(shown.iter().filter(|held| is_asked(held.id)).count())
            })
        })?
    }

    /// Take away the aids commands drew over a view, one batch or every one.
    ///
    /// It gives what it took: `render.helpers.add` draws each batch again.
    #[command(
        name = "render.helpers.clear",
        effect = control,
        undone_by = result,
        scope = global,
        errors(UNKNOWN_VIEW, UNKNOWN_HELPERS),
        example(args = "{\"view\":\"0v1\"}"),
        example(args = "{\"view\":\"0v1\",\"batch\":1}"),
    )]
    fn render_helpers_clear(
        args: &HelpersClearArgs,
        result: &mut HelpersClearResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let view = view_of(&args.view)?;
        let batch = args.batch.map(u64::from);
        let taken = ctx.with_module_state::<RenderModule, _>(|render| {
            render.views().clear_helpers(view, batch).map_err(refusal)
        })??;
        result.batches = taken
            .iter()
            .map(|held| HelperBatchEntry::of(held, view))
            .collect();
        // One call draws one batch: of several, the result gives each.
        if let [batch] = result.batches.as_slice() {
            ctx.site().undone_by(
                RenderHelpersAddCommand::NAME,
                &HelpersAddArgs {
                    view: batch.view.clone(),
                    kind: batch.kind,
                    depth: batch.depth,
                    items: batch.items.clone(),
                    duration_ms: batch.duration_ms,
                },
            );
        }
        Ok(Applied::Done)
    }

    /// What `render.helpers.clear` would take away.
    #[plan]
    fn render_helpers_clear_plan(
        args: &HelpersClearArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let view = view_of(&args.view)?;
        let count = shown_in(ctx, view, args.batch)?;
        if args.batch.is_some() && count == 0 {
            return Err(refusal(RenderError::UnknownHelpers));
        }
        Ok(Plan {
            summary: format!("{count} batches of aids would leave the view {view}"),
            ..Plan::default()
        })
    }

    /// Close a view; cannot be undone.
    ///
    /// Its passes leave its output. A window without a view keeps the last image it was given.
    #[command(name = "render.view.close", effect = destroy, no_way_back(reason = "the view and what was set on it"), scope = global, errors(UNKNOWN_VIEW), example(args = "{\"view\":\"0v1\"}"))]
    fn render_view_close(
        args: &ViewArgs,
        ctx: &mut DestroyCtx<'_>,
    ) -> Result<ViewEntry, CommandError> {
        let view = view_of(&args.view)?;
        t3dd_command::with_resource_mut::<RenderModule, _>(ctx.world()?, |render| {
            let closed = entry(render, view)?;
            render.views().close_view(view).map_err(refusal)?;
            Ok(closed)
        })?
    }

    /// What `render.view.close` would close.
    #[plan]
    fn render_view_close_plan(args: &ViewArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let view = view_of(&args.view)?;
        let closed = ctx.with_module_state::<RenderModule, _>(|render| entry(render, view))??;
        Ok(Plan {
            summary: format!(
                "the view {} of the output {} would disappear; this cannot be undone",
                closed.name, closed.output
            ),
            ..Plan::default()
        })
    }

    /// A view was opened.
    ///
    /// Its word: the view (its slot in the low half, its generation in the high one).
    #[event_topic(name = "render.view_opened")]
    pub(crate) type ViewOpened;

    /// A view was closed, by a command, by its module, or with its window.
    ///
    /// Its word: the view, as `render.view_opened` gives it.
    #[event_topic(name = "render.view_closed")]
    pub(crate) type ViewClosed;

    /// A mesh is on the graphics card: what names it is drawn.
    ///
    /// Its word: its place, as `render.mesh.list` gives it.
    #[event_topic(name = "render.mesh_ready")]
    pub(crate) type MeshReady;

    /// A mesh could not be built: what names it is not drawn.
    ///
    /// Its words: its place, then the cause by number (the rank of the code among the codes of
    /// `render` plus one, 0 for a code of another domain, which `render.mesh.list` says).
    #[event_topic(name = "render.mesh_failed")]
    pub(crate) type MeshFailed;

    /// The memory of the graphics card has no room for the scene to grow.
    ///
    /// The instances past it wait. Said once until it grows.
    ///
    /// Its words: the device, then the bytes it allows itself.
    #[event_topic(name = "render.scene_over_budget")]
    pub(crate) type SceneOverBudget;

    /// The list of the visible meshlets of a view had no room for some: they are not drawn.
    ///
    /// Said as it begins, never at each image.
    ///
    /// Its words: the view, then the meshlets left out.
    #[event_topic(name = "render.cull_overflow")]
    pub(crate) type CullOverflow;

    /// A view has less room for its visible meshlets than it asks.
    ///
    /// The views of a world of an output ask more together than they share. Said as it begins. It has
    /// all of it again as soon as they hold together (`render.cull.visible_capacity_total`).
    ///
    /// Its words: the view, the meshlets it asks, then those it has room for.
    #[event_topic(name = "render.cull_room_reduced")]
    pub(crate) type CullRoomReduced;

    /// A section another module fills failed: the view is drawn without it.
    ///
    /// Its words: the view, the section by its rank in the order of an image, the number of the
    /// hook, then the cause by number as `render.mesh_failed` gives it.
    #[event_topic(name = "render.view_section_failed")]
    pub(crate) type ViewSectionFailed;

    /// The scene of a graphics card is published whole again, to repair what an image lost.
    ///
    /// Its words: the device, the records of placement lost, then the bytes an image may hold now.
    #[event_topic(name = "render.scene_republished")]
    pub(crate) type SceneRepublished;
}

/// The commands of the module.
pub use set::SET;
pub(crate) use set::{
    CULL_OVERFLOW, CULL_ROOM_REDUCED, MESH_FAILED, MESH_READY, SCENE_OVER_BUDGET,
    SCENE_REPUBLISHED, VIEW_CLOSED, VIEW_OPENED, VIEW_SECTION_FAILED,
};

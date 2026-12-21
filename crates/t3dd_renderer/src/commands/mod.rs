//! The commands of the domain `render`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9): the reads of the scene of the card and of the culling. Each reads what the last point of
//! service noted.

#[t3dd_command::command_set(module = "render")]
mod set {
    use t3dd_command::{CommandError, ObserveCtx};

    use crate::codes::UNKNOWN_VIEW;
    use crate::state::{RenderState, SceneReport, ViewReport};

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
                device: report.device,
                instances: report.instances,
                waiting: report.waiting,
                mesh_pending: report.mesh_pending,
                capacity: report.capacity,
                meshes: report.meshes,
                meshlets: report.meshlets,
                scene_version: report.facts.scene_version,
                last_move_step: report.facts.last_render_move_step,
                card_records_bytes: report.memory.card_records,
                card_placements_bytes: report.memory.card_placements,
                card_ranks_bytes: report.memory.card_ranks,
                card_entities_bytes: report.memory.card_entities,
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
        ctx.with_module_state::<RenderState, _>(|state| SceneGetResult {
            scenes: state
                .scenes()
                .iter()
                .filter(|scene| args.device.is_none_or(|device| device == scene.device))
                .map(SceneEntry::of)
                .collect(),
        })
    }

    /// The arguments of `render.cull.stats`.
    #[t3dd_command::command_args]
    #[reflect(name = "render.cull_stats_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CullStatsArgs {
        /// The view, by its identifier; every view when absent.
        #[reflect(length(1..=64))]
        pub view: Option<String>,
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
        /// Those the list had no room for: not drawn.
        pub overflow: u32,
        /// The triangles drawn.
        pub triangles: u32,
        /// The indirect draws recorded.
        pub draws: u32,
        /// The instances with two sides drawn with one.
        pub double_sided_as_one: u32,
    }

    /// Fixed (structure): the indirect draws of a view: one, whatever the scene, while there is one
    /// group of draws.
    const DRAWS_PER_VIEW: u32 = 1;

    impl CullEntry {
        fn of(report: &ViewReport) -> Self {
            let counts = &report.counts;
            Self {
                view: report.view.clone(),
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
                overflow: counts.meshlets_overflow,
                triangles: counts.triangles,
                draws: DRAWS_PER_VIEW,
                double_sided_as_one: counts.double_sided_as_one,
            }
        }
    }

    /// The counts of the culling, by view.
    #[t3dd_command::command_result]
    #[reflect(name = "render.cull_stats_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CullStatsResult {
        /// One per view that drew an image.
        pub views: Vec<CullEntry>,
    }

    /// What the graphics card kept and left out of the last image it is done with, by view.
    #[command(name = "render.cull.stats", effect = observe, scope = global, idempotent, errors(UNKNOWN_VIEW), example(args = "{}"), example(args = "{\"view\":\"0v1\"}"))]
    fn render_cull_stats(
        args: &CullStatsArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<CullStatsResult, CommandError> {
        ctx.with_module_state::<RenderState, _>(|state| {
            let views: Vec<CullEntry> = state
                .views()
                .iter()
                .filter(|held| args.view.as_ref().is_none_or(|view| *view == held.view))
                .map(CullEntry::of)
                .collect();
            if let (Some(view), true) = (&args.view, views.is_empty()) {
                return Err(CommandError::new(
                    UNKNOWN_VIEW,
                    t3dd_base::message!("no view {view} drew an image"; hint = "call render.cull.stats without a view to list them"),
                ));
            }
            Ok(CullStatsResult { views })
        })?
    }
}

/// The commands of the module.
pub use set::SET;

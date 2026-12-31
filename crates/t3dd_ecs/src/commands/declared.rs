//! The set of the commands of the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9): the domains `entity`,
//! `component` and `world` of the foundation. Every command is of the track: it acts on the
//! living world of a running game (`control`) or reads it (`observe`); changing a document goes
//! through `scene.*`. A write applies at node 1 of the boundary, on the world; a read at node 2,
//! on the share of its storage, while nothing writes.

#[t3dd_command::command_set(markers)]
mod set {
    use t3dd_command::{CommandError, ControlCtx, NoArgs, ObserveCtx, Plan};

    use crate::commands::forms::{
        ArchetypeListArgs, ArchetypeListResult, ChangeListArgs, ChangeListResult,
        ComponentDescribeArgs, ComponentDescribeResult, ComponentListArgs, ComponentListResult,
        EntityDestroyArgs, EntityDestroyResult, EntityListArgs, EntityListResult, EntitySearchArgs,
        EntitySearchResult, EventListArgs, EventListResult, FingerprintArgs, FingerprintResult,
        RandomSetArgs, RandomSetResult, RelationArgs, RelationListArgs, RelationListResult,
        RelationResult, ResourceListArgs, ResourceListResult, SetParentArgs, SetParentResult,
        SwitchArgs, SwitchResult, TypesReloadResult, WorldStatusResult,
    };
    use crate::commands::reach::{read_cells, type_of, write_world};
    use crate::commands::{observe, write};
    use crate::registry::error::codes::{
        BINDING_OPEN, BUSY, NO_COMPONENT, NOT_COPYABLE, NOT_RELATION, NOT_TOGGLE, PAIR_RUNNING,
        PARENT_REFUSED, QUERY_REFUSED, REKEY_REFUSED, STEP_OPEN, UNKNOWN_TYPE,
    };
    use crate::spatial::HierarchyStatus;

    /// The size of a page a list asks, `asked` 0 for the default: the settings
    /// `command.list_limit` and `command.list_limit_max` of the registry, read as they are now.
    fn page(registry: &t3dd_command::Registry, asked: u32) -> usize {
        usize::try_from(registry.page_limit(asked)).unwrap_or(usize::MAX)
    }

    // ----- entities --------------------------------------------------------------------------

    /// The entities that hold some types and not others: a page, and how many in all.
    ///
    /// Archetype after archetype, in the order of their rows. `changed_since` keeps those a row
    /// of a type of `with` of which changed after that version of the world; `enabled` those
    /// whose switch of that type is on. A filter names types whose values live in the
    /// archetypes: a type keyed by entity or a link is refused (`ecs.query_refused`).
    #[command(
        name = "entity.list",
        effect = observe,
        idempotent,
        errors(UNKNOWN_TYPE, QUERY_REFUSED, NOT_TOGGLE, BUSY),
        example(args = r#"{"with":["spatial.placement"],"limit":100}"#),
    )]
    fn entity_list(
        args: &EntityListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<EntityListResult, CommandError> {
        observe::entity_list(
            read_cells(ctx.world())?,
            args,
            page(ctx.registry(), args.limit),
        )
    }

    /// The entities that hold a stable identity or a readable name.
    ///
    /// By `stable_id`, the one entity that holds it; by `name`, every entity an author gave
    /// that name, at most `limit`. Both given: the entity must answer both.
    #[command(
        name = "entity.search",
        effect = observe,
        idempotent,
        errors(BUSY),
        example(args = r#"{"name":"Door","limit":10}"#),
    )]
    fn entity_search(
        args: &EntitySearchArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<EntitySearchResult, CommandError> {
        observe::entity_search(
            read_cells(ctx.world())?,
            args,
            page(ctx.registry(), args.limit),
        )
    }

    /// Destroy entities of the living world, and with them their trees or not.
    ///
    /// Each entity goes with its links: the pairs it is the source of are undone, those that
    /// target it follow the rule of their type. With `recursive`, every descendant goes too;
    /// otherwise its children are detached and keep their place in the tree of nothing. The
    /// scene, its document, is not touched: `scene.*` changes a document.
    #[command(
        name = "entity.destroy",
        effect = control,
        errors(BUSY, STEP_OPEN),
        example(args = r#"{"entities":["17v3"],"recursive":true}"#),
    )]
    fn entity_destroy(
        args: &EntityDestroyArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<EntityDestroyResult, CommandError> {
        let limit = page(ctx.registry(), 0);
        write::entity_destroy(write_world(ctx.world()?)?, args, limit)
    }

    /// What `entity.destroy` would destroy and detach.
    #[plan]
    fn entity_destroy_plan(
        args: &EntityDestroyArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        observe::entity_destroy_plan(read_cells(ctx.world())?, args, page(ctx.registry(), 0))
    }

    /// Give an entity a parent at a place among its children, or none.
    ///
    /// `position` is its rank among the children, the last when absent. With `keep_global`,
    /// its placement local to the new parent is computed so that it keeps its place in the
    /// world (near, when the new parent shears it); otherwise it keeps its local placement and
    /// moves with its parent. The result says the parent and the rank before: calling again
    /// with them puts the child back.
    #[command(
        name = "entity.set_parent",
        effect = control,
        errors(PARENT_REFUSED, NO_COMPONENT, UNKNOWN_TYPE, BUSY),
        example(args = r#"{"entity":"17v3","parent":"4v1","keep_global":true}"#),
    )]
    fn entity_set_parent(
        args: &SetParentArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SetParentResult, CommandError> {
        write::entity_set_parent(write_world(ctx.world()?)?, args)
    }

    /// The parent and the rank `entity.set_parent` would give.
    #[plan]
    fn entity_set_parent_plan(
        args: &SetParentArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        observe::entity_set_parent_plan(read_cells(ctx.world())?, args)
    }

    /// Link two entities by a type of link.
    ///
    /// For a type of one target, the pair of the source to another target is replaced: the
    /// result names that target, and calling again with it puts the pair back.
    #[command(
        name = "entity.relation.add",
        effect = control,
        errors(UNKNOWN_TYPE, NOT_RELATION, NOT_COPYABLE, BUSY),
        example(args = r#"{"type":"game.follows","source":"17v3","target":"4v1"}"#),
    )]
    fn entity_relation_add(
        args: &RelationArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<RelationResult, CommandError> {
        write::relation_add(write_world(ctx.world()?)?, args)
    }

    /// The pair `entity.relation.add` would make, and the one it would replace.
    #[plan]
    fn entity_relation_add_plan(
        args: &RelationArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        observe::relation_plan(read_cells(ctx.world())?, args, true)
    }

    /// Undo the link of two entities by a type of link.
    ///
    /// `entity.relation.add` with the same arguments puts it back.
    #[command(
        name = "entity.relation.remove",
        effect = control,
        errors(UNKNOWN_TYPE, NOT_RELATION, BUSY),
        example(args = r#"{"type":"game.follows","source":"17v3","target":"4v1"}"#),
    )]
    fn entity_relation_remove(
        args: &RelationArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<RelationResult, CommandError> {
        write::relation_remove(write_world(ctx.world()?)?, args)
    }

    /// The pair `entity.relation.remove` would undo.
    #[plan]
    fn entity_relation_remove_plan(
        args: &RelationArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        observe::relation_plan(read_cells(ctx.world())?, args, false)
    }

    /// The pairs of an entity: its targets, or its sources, type by type.
    ///
    /// The hierarchy reads as the link `spatial.parent`: the child is its source, the parent
    /// its target. Type after type in the order of their stable names, then in the order of
    /// the links.
    #[command(
        name = "entity.relation.list",
        effect = observe,
        idempotent,
        errors(UNKNOWN_TYPE, NOT_RELATION, BUSY),
        example(args = r#"{"entity":"4v1","side":"target","limit":100}"#),
    )]
    fn entity_relation_list(
        args: &RelationListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<RelationListResult, CommandError> {
        observe::relation_list(
            read_cells(ctx.world())?,
            args,
            page(ctx.registry(), args.limit),
        )
    }

    // ----- components ------------------------------------------------------------------------

    /// The declared types of components, with how each is stored and marked.
    ///
    /// Its stable name, its module, where its values live, how its changes are marked, its
    /// role, whether it has a switch, is replicated, predicted, a link, and its version.
    #[command(
        name = "component.list",
        effect = observe,
        idempotent,
        example(args = r#"{"module":"spatial"}"#),
    )]
    fn component_list(
        args: &ComponentListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ComponentListResult, CommandError> {
        observe::component_list(read_cells(ctx.world())?, args)
    }

    /// The description of a type: its fields, their kinds, ranges, lengths and units.
    ///
    /// What its reflection says, and what `component.list` says of it; its former names and
    /// its variants.
    #[command(
        name = "component.describe",
        effect = observe,
        idempotent,
        errors(UNKNOWN_TYPE),
        example(args = r#"{"type":"spatial.placement"}"#),
    )]
    fn component_describe(
        args: &ComponentDescribeArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ComponentDescribeResult, CommandError> {
        let cells = read_cells(ctx.world())?;
        let key = type_of(cells, &args.r#type)?;
        observe::component_describe(cells, key)
    }

    /// Switch a component of an entity on.
    ///
    /// The type is a switch (`toggle`): its row stays where it is, only its bit changes.
    /// `component.disable` switches it back.
    #[command(
        name = "component.enable",
        effect = control,
        errors(UNKNOWN_TYPE, NOT_TOGGLE, NO_COMPONENT, BUSY),
        example(args = r#"{"entity":"17v3","type":"game.visible"}"#),
    )]
    fn component_enable(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SwitchResult, CommandError> {
        write::switch(write_world(ctx.world()?)?, args, true)
    }

    /// Whether `component.enable` would switch the row.
    #[plan]
    fn component_enable_plan(
        args: &SwitchArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        observe::switch_plan(read_cells(ctx.world())?, args, true)
    }

    /// Switch a component of an entity off.
    ///
    /// The type is a switch (`toggle`): its row stays where it is, only its bit changes.
    /// `component.enable` switches it back.
    #[command(
        name = "component.disable",
        effect = control,
        errors(UNKNOWN_TYPE, NOT_TOGGLE, NO_COMPONENT, BUSY),
        example(args = r#"{"entity":"17v3","type":"game.visible"}"#),
    )]
    fn component_disable(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SwitchResult, CommandError> {
        write::switch(write_world(ctx.world()?)?, args, false)
    }

    /// Whether `component.disable` would switch the row.
    #[plan]
    fn component_disable_plan(
        args: &SwitchArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        observe::switch_plan(read_cells(ctx.world())?, args, false)
    }

    // ----- the world -------------------------------------------------------------------------

    /// The archetypes: their types, rows, chunks, and the bytes their chunks hold or leave empty.
    ///
    /// For each, in the order of their numbers: its types, its rows, its chunks, the rows of a
    /// chunk, the bytes of the columns of its chunks that hold rows, the bytes left empty in
    /// the last chunk of each group, and the type whose value groups its rows. Read from the
    /// counts the world keeps: no walk of the rows.
    #[command(
        name = "world.archetype.list",
        effect = observe,
        idempotent,
        errors(BUSY),
        example(args = r#"{"limit":100}"#),
    )]
    fn world_archetype_list(
        args: &ArchetypeListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ArchetypeListResult, CommandError> {
        observe::archetype_list(
            read_cells(ctx.world())?,
            args,
            page(ctx.registry(), args.limit),
        )
    }

    /// The declared resources: their modules and the version at which each last changed.
    #[command(
        name = "world.resource.list",
        effect = observe,
        idempotent,
        example(args = r#"{}"#),
    )]
    fn world_resource_list(
        args: &ResourceListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ResourceListResult, CommandError> {
        Ok(observe::resource_list(read_cells(ctx.world())?, args))
    }

    /// The trees of the world and what the propagation of the placement did.
    ///
    /// The trees, their nodes, the deepest depth and the pages of the table of the hierarchy;
    /// then, counted since the world was made: the applications that changed the table, the
    /// runs of the propagation and the form each took (in series or by depths), the nodes and
    /// the entities alone computed, the rows of the global placement written, the passes by
    /// depths planned, the parents read, what the keeper of the table moved and wrote, and the
    /// links to a parent it refused. Read from the counts the table keeps: no walk.
    #[command(
        name = "world.hierarchy.status",
        effect = observe,
        idempotent,
        errors(BUSY),
        example(args = "{}"),
    )]
    fn world_hierarchy_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<HierarchyStatus, CommandError> {
        observe::hierarchy_status(read_cells(ctx.world())?)
    }

    /// The state of the world: its sizes, its memory, its version, its counters and what waits.
    ///
    /// The entities, the archetypes, the chunks and the bytes it holds; the refusals and the
    /// losses counted since it was made (identities, values, deferred changes, authority, gaps
    /// of the structure log, events lost); the settings given and not yet taken, the mode of
    /// authority that waits, the reload of the types that waits and the outcome of the last.
    /// Read from counters the world keeps: no walk of the entities.
    #[command(
        name = "world.status",
        effect = observe,
        idempotent,
        errors(BUSY),
        example(args = "{}"),
    )]
    fn world_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<WorldStatusResult, CommandError> {
        observe::world_status(read_cells(ctx.world())?)
    }

    /// The declared types of events, their queues and their readers.
    ///
    /// Each with its module, the bytes of one event, the steps its queues keep and how many
    /// events each holds, then each reader with the events it lost. A page from `cursor`, the
    /// `next` of the page before.
    #[command(
        name = "world.event.list",
        effect = observe,
        idempotent,
        errors(BUSY),
        example(args = r#"{"module":"spatial","limit":20}"#),
    )]
    fn world_event_list(
        args: &EventListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<EventListResult, CommandError> {
        observe::event_list(
            read_cells(ctx.world())?,
            args,
            page(ctx.registry(), args.limit),
        )
    }

    /// The records of the structure log after a version: what was created, destroyed, added.
    ///
    /// Each with its version, its kind, its entity and its type. When the log no longer keeps
    /// versions after `after`, the gap is said: the whole world is then to be read again.
    #[command(
        name = "world.change.list",
        effect = observe,
        idempotent,
        errors(UNKNOWN_TYPE, BUSY),
        example(args = r#"{"after":"0","kinds":["create","destroy"],"limit":100}"#),
    )]
    fn world_change_list(
        args: &ChangeListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ChangeListResult, CommandError> {
        observe::change_list(
            read_cells(ctx.world())?,
            args,
            page(ctx.registry(), args.limit),
        )
    }

    /// The fingerprint of the world, whole or type by type.
    ///
    /// `layout` covers every entity in the order of its index, its generation and its
    /// archetype by the stable names of its types: the same script gives the same world on any
    /// machine. `content` covers the entities that have a stable identity and their authored
    /// components: two builds of one game give the same for the same content. By component,
    /// each type its own, in the order of their stable names.
    #[command(
        name = "world.get_fingerprint",
        effect = observe,
        idempotent,
        errors(UNKNOWN_TYPE, BUSY),
        example(args = r#"{"form":"layout"}"#),
        example(args = r#"{"form":"content","by_component":true,"keys":"identity"}"#),
    )]
    fn world_get_fingerprint(
        args: &FingerprintArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<FingerprintResult, CommandError> {
        observe::fingerprint(read_cells(ctx.world())?, args)
    }

    /// Set the seed of the world, which its draws follow.
    ///
    /// A replay of a game sets its seed first: the generator of the world has no state, each
    /// draw follows the seed and its own key. The result gives the seed before: calling again
    /// with it puts it back.
    #[command(
        name = "world.random.set",
        effect = control,
        errors(BUSY),
        example(args = r#"{"seed":"2a"}"#),
    )]
    fn world_random_set(
        args: &RandomSetArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<RandomSetResult, CommandError> {
        write::random_set(write_world(ctx.world()?)?, args)
    }

    /// The seed `world.random.set` would replace.
    #[plan]
    fn world_random_set_plan(
        args: &RandomSetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        observe::random_set_plan(read_cells(ctx.world())?, args)
    }

    /// Freeze the declared types again and give the world their new keys.
    ///
    /// What a reload of the code of the game does to the world: each type keeps its rows,
    /// its chunks, its marks and its version under its new key; nothing is copied, no entity
    /// moves. Refused while a graph is bound to the world, in a running host
    /// (`ecs.binding_open`), until its service gives the new keys out of the frame; refused
    /// too while the world is one side of a running pair (`world.pair_running`), a step is
    /// open, a share of its storage lives or a deferred change waits (`ecs.rekey_refused`,
    /// `ecs.step_open`), and for a type whose shape changed: the world is then as it was.
    #[command(
        name = "world.types.reload",
        effect = control,
        errors(REKEY_REFUSED, PAIR_RUNNING, STEP_OPEN, BINDING_OPEN, BUSY),
        example(args = "{}"),
    )]
    fn world_types_reload(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<TypesReloadResult, CommandError> {
        let freeze = write::declared_freeze(ctx.registry())?;
        write::types_reload(write_world(ctx.world()?)?, &freeze)
    }

    /// What `world.types.reload` would give new keys to: nothing to change, the refusal of a
    /// type the reload would give, or the types kept and added, read on the share without a
    /// table made.
    #[plan]
    fn world_types_reload_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let freeze = write::declared_freeze(ctx.registry())?;
        observe::types_reload_plan(read_cells(ctx.world())?, &freeze)
    }

    // ----- topics of the structure ------------------------------------------------------------

    /// Entities were created since the last boundary that said so.
    ///
    /// `{from, to, count, first, last, gap}`: the window of versions, the creations in it, the
    /// first and the last entity created, `gap` 1 when the log lost records of the window.
    /// `world.change.list {after: from, kinds: ["create"]}` gives each.
    #[event_topic(name = "entity.created")]
    pub type EntityCreated;

    /// Entities were destroyed since the last boundary that said so.
    ///
    /// The words of `entity.created`, for the destructions.
    #[event_topic(name = "entity.destroyed")]
    pub type EntityDestroyed;

    /// Links were made since the last boundary that said so.
    ///
    /// The words of `entity.created`, for the links made, the first and the last source.
    #[event_topic(name = "entity.related")]
    pub type EntityRelated;

    /// Links were undone since the last boundary that said so.
    ///
    /// The words of `entity.related`, for the links undone.
    #[event_topic(name = "entity.unrelated")]
    pub type EntityUnrelated;

    /// Entities changed parent since the last boundary that said so.
    ///
    /// `{from, to, count, first, last, gap}`: the rows whose link to the parent changed since
    /// the last event, each counted once; `gap` is 1 when the log lost some written on a track
    /// paused. `entity.list {with: ["spatial.parent"], changed_since: from}` gives each, and may
    /// give again rows an event before this one counted.
    #[event_topic(name = "entity.reparented")]
    pub type EntityReparented;

    /// The values of a type changed since the last boundary that said so.
    ///
    /// `{type, from, to}`: the type by the first eight bytes of the hash of its stable name, and
    /// the window of versions; one event per type that changed.
    #[event_topic(name = "component.changed")]
    pub type ComponentChanged;

    /// Stable identities already held were refused since the last event.
    ///
    /// `{count, entity, holder, system, from, to}`: the refusals since the last event, the
    /// first of them (the entity refused, the entity that holds the identity, the system that
    /// wrote it by the head of its name, 0 for none), the window of versions.
    #[event_topic(name = "world.identity_refused")]
    pub type IdentityRefused;

    /// A reload of the types of the world asked in a running host was done, or refused.
    ///
    /// `{invocation, rekeyed, types, archetypes, log_records, code}`: the call that asked it,
    /// 1 when the world took new keys, the types and the archetypes of the new keys, the
    /// records of the log written again, the head of the code of the refusal or 0.
    #[event_topic(name = "world.types_reloaded")]
    pub type TypesReloaded;
}

pub use set::markers::*;
pub use set::{
    COMPONENT_CHANGED, ENTITY_CREATED, ENTITY_DESTROYED, ENTITY_RELATED, ENTITY_REPARENTED,
    ENTITY_UNRELATED, IDENTITY_REFUSED, SET, TYPES_RELOADED,
};

/// The public names of the commands of the world, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 20] = [
        "component.describe",
        "component.disable",
        "component.enable",
        "component.list",
        "entity.destroy",
        "entity.list",
        "entity.relation.add",
        "entity.relation.list",
        "entity.relation.remove",
        "entity.search",
        "entity.set_parent",
        "world.archetype.list",
        "world.change.list",
        "world.event.list",
        "world.get_fingerprint",
        "world.hierarchy.status",
        "world.random.set",
        "world.resource.list",
        "world.status",
        "world.types.reload",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}

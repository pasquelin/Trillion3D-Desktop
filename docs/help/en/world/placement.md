# Placing things: the placement and the hierarchy

Every world places its entities the same way, whatever you build with the engine: a local
placement you edit, a place in the world the engine works out, and an optional parent. You
never declare any of it: the module `spatial` belongs to every world, as the identity does.

## The components

| Component | What it is | Who writes it |
|-----------|------------|---------------|
| `Placement` | the local placement: a position (`WorldPosition`, in `f64`), a rotation, a scale | you, a tool, a loader |
| `GlobalPlacement` | the placement in the world: a position and a linear part that may carry a shear | the engine, never you |
| `ParentLink` | the parent of the entity | you, by a change of structure only (below) |
| `HierarchyLinks` | the first child, the previous and the next sibling | the engine |
| `HierarchyDepth` | the depth in its tree, 0 for a root | the engine |

An entity that receives `Placement` receives `GlobalPlacement` with it, in the same move: an
entity placed has its place in the world from its birth.

A node without `Placement` counts as placed at the origin of its parent (the neutral
placement): a group that only gathers children needs none.

## Giving a parent

`ParentLink` changes only through a change of structure, never in place: a query that writes
it, `get_mut`, `TrackedMut` or the raw slice of a chunk is refused when your code compiles.
Give a parent one of these ways:

```rust
use t3dd_ecs::spatial::{ChildPlace, ParentLink};

// At once, at a place among the siblings (an exclusive step, a tool, a test).
world.set_parent_now(child, Some(parent), ChildPlace::First)?;
world.set_parent_now(child, None, ChildPlace::Last)?; // no parent any more

// At once, last among the siblings: a link given or replaced.
world.insert_now(child, ParentLink { parent })?;

// From a system, by the deferred writer: applied at the next point of application.
deferred.insert(child, ParentLink { parent });
```

A link replaced by one that names another parent moves the child and its whole subtree under
the new parent. `set_parent_now` checks first and changes nothing when it refuses: a parent
that is not live, the child itself, one of its descendants, or a tree deeper than a depth can
say (`ecs.parent_refused`). A link refused any other way (by the deferred writer, say) is taken
off, counted (`links_refused` in `world.hierarchy.status`) and said in the journal
(`spatial.link_refused`).

Read the hierarchy back with `World::parent_of` and `World::for_each_child`, or as the link
`spatial.parent`, as any link is read. `for_each_child` gives the children in their order
among their siblings: the order of their attachment, or the place `ChildPlace::First`,
`Before` or `After` gave one. That order is not a simulated state: going back in time (see
[Going back in time](rewind.md)) gives each child its parent back, but may give the siblings
another order, while the place of each entity in the world stays the same. A game that needs an
order of its own (the weapon held first) keeps it in a component of its own, declared
`predicted`.

## The place in the world

The system `spatial.propagate`, in the phase `react`, works out `GlobalPlacement` from
`Placement` and the parents, for what changed since it last ran: a world where nothing moved
does not run it at all, and a world without a parent anywhere only computes its entities
alone that moved. The result is the same to the bit whatever the count of workers and the form
the engine chose.

The engine chooses the form at each step, by costs it measured on the machine at start: in
series, the subtrees that changed only; or by depths, a parent always before its children.

By depths, the propagation runs in the passes of the step `ecs.spatial.depth_passes` gives:
the pass d computes the rows of the depth d, shared among the workers, after the pass before
finished; the last pass computes the deeper depths one after the other. A pass with nothing to
do costs a plan. The engine counts the workers that share the passes when it chooses the form.

An entity that leaves every tree — a root whose last child went, a child taken off its parent —
loses its links and its depth in one move of its row.

Read what the hierarchy holds and what the propagation did with the command
`world.hierarchy.status` (or `World::hierarchy_status` from Rust):

```
t3dd call world.hierarchy.status '{}'
```

It answers the trees, their nodes, the deepest depth and the pages of the table, then, since
the world was made: the runs and the form each took (`dirty_tree_runs`, `level_runs`), the
nodes and the entities alone computed, the rows of `GlobalPlacement` written, the passes by
depths planned (`depth_passes`), and the links refused.

## A jump

When an entity jumps — a respawn, a load, a teleport — mark it, so that what draws it does not
slide it from its former place:

```rust
world.mark_jump_now(entity)?;           // at once
row.mark_jump();                         // from a system, a `TrackedMut<Placement>`
```

The publication of the step reads the jump with the row and clears it. A jump in place, the
value unchanged, is seen too.

## Settings

The settings of the domain `ecs.spatial` shape the propagation and the table of the hierarchy:
the margin of the choice of form, the tolerance of the shear, the tree the engine measures at
start, the pages the table keeps in reserve and when they merge, and `ecs.spatial.depth_passes`,
the passes of the form by depths. A new value of the margin or of the tolerance takes effect
at the next step; a new value of `ecs.spatial.depth_passes` when the graph of the step is
compiled again. On a running program, writing it (the project file read again) is enough: the
engine compiles again, with the new count, the graph of the steps of every world it runs whose
count changes, and the value waits (`setting.pending.list`) until all those graphs are in
force, then runs: it is never said running while a world keeps its former count of passes.
Today the engine runs the main world alone; the other worlds — such as one a scene opens on a
track of its own — are followed the same way as soon as the engine makes them be born. A graph
compiled without the settings of the build (a test, a tool) runs the propagation in one pass,
which does every depth, and says so in the journal once each time the graph is compiled
(`frame.passes_without_settings`). Their reference,
defaults and bounds included, is generated from the registry of the settings, and the editor
shows them with the others.

A system of your own may be compiled in several passes of a step, the count read in a
setting: `#[system(passes = "my_module.passes")]`, or, to write the name once, the path of the
constant its declaration writes: `#[system(passes = MySettings::PASSES_NAME)]` (the engine's
propagation does so, `passes = EcsSpatialSettings::DEPTH_PASSES_NAME`). That setting must be an
integer with bounds
that takes effect when the graph of the step is compiled again
(`takes_effect = reload(resource("step_graph"), …)`, or a reload of its module or of the
host); any other is refused with `ecs.passes_refused`, which says why.

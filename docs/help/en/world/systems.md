# Systems

A system is a Rust function that the engine runs at each step of a world. You annotate it
with `#[system]`, and you name what it needs as its parameters: the components it reads and
writes, the resources, the events, a writer of deferred changes. The engine reads those needs
when the system is built, runs systems that do not touch the same data at the same time on
every core, and runs a system only when something it reads has changed.

## Declaring the types

Components, resources and events are plain Rust types that derive a declaration. They also
derive `Reflect`, which gives them a stable name.

```rust
use t3dd_ecs::{Component, Event, Resource, ResourceSet, component_set};
use t3dd_reflect::Reflect;

#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "flock.position")]
struct Position {
    x: f32,
    y: f32,
}

#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "flock.speed")]
struct Speed {
    x: f32,
    y: f32,
}

#[derive(Clone, Copy, Default, Reflect, Resource)]
#[reflect(name = "flock.tally")]
struct Tally {
    runs: u64,
}

#[derive(Clone, Copy, Default, Reflect, Event)]
#[reflect(name = "flock.wrapped")]
struct Wrapped {
    x: f32,
}

// The components of the module, given to the world when it is made.
static FLOCK: t3dd_ecs::ComponentSet = component_set!(flock: Position, Speed);

// Its resources and its events.
static FLOCK_RESOURCES: ResourceSet = ResourceSet {
    module: "flock",
    resources: &[<Tally as Resource>::DECL],
    events: &[<Wrapped as Event>::DECL],
};
```

`#[component(…)]` tunes a component; every key is optional:

| Key | Effect |
|-----|--------|
| `storage = "dense"` (default) or `"keyed"` | in the chunks of the archetypes, or kept by entity outside them (a type few entities have) |
| `tracking = "rows"` or `"chunks"` (default) | what a change marks: the row, or the whole chunk |
| `toggle` | the type is a switch, on or off per entity, filtered by `Enabled<T>` |
| `switched_off_at_birth` | with `toggle`: the switch of a row is off when the row is born, rather than on (a rare event); refused without `toggle` |
| `role = "authored"`, `"runtime"` (default) or `"derived"` | an authored type is what a scene saves; it must be `Clone` |
| `replicated` | the type is sent over the network, with the network options built in |
| `predicted` | a client keeps its own copy and advances it alone, then corrects it from the server; a world that rewinds puts it back. It must be `Copy`, and either dense or a link: never `keyed` |
| `derived` | the role `"derived"`: the type is computed from others (a world position from a local one) |
| `cosmetic` | local to each machine, never rewound nor sent (the feet, the face, the cloth of a character): of the role `"runtime"`, never `predicted`, `replicated`, `authored` nor `derived` |
| `group_key` | the rows of each archetype that has the type are grouped by its value, and a query can walk one group alone (`Query::group`); implement `GroupKey` on the type to say its value |
| `relation(targets = …, on_target_destroyed = …, ordered, setting_key = "…")` | the type is a link from one entity to others, kept apart from the archetypes (see [Deferred changes](deferred-changes.md), "Links"): `targets` is `"one"` or `"many"`, `on_target_destroyed` is `"remove"`, `"destroy_source"` or `"keep_dangling"`, both required, the second being the default of the setting `ecs.relation.on_target_destroyed.*` for the type; `ordered` keeps the sources of a target in the order of a key you give by implementing `RelationOrder`; `setting_key` gives the key of the type in that setting, a name of one segment, instead of its stable name with each `.` made `_` |
| `replace_recorded` | the value changes only through a change of structure (`insert` of the deferred writer, `World::insert_now`, `World::insert_all_now`): each replacement that changes its bits (`SameBits`) writes the record `Replace`, which an observer of the structure sees; never on a link. Writing it in place (a query that writes it, `get_mut`, `TrackedMut`, the raw slice of a chunk) is refused when your code compiles |
| `companion = Type` | an entity that receives this type without `Type` receives `Type` too, its `Default`, in the same move. Never on a link nor a `keyed` type; `Type` is a dense component with a `Default`, never a group key, without a companion of its own: refused when your code compiles. A declaration written by hand that keeps the type out of the archetypes is refused when the world is made (`ecs.declaration_refused`) |
| `no_same_bits` | you write the `SameBits` comparison yourself |

An authored type is marked row by row in every build, a replicated or predicted one under its
option (`replication`, `rollback`): `tracking = "chunks"` on any of them is refused when your
code compiles, so that adding the option never breaks a build. So is a predicted type that is
not `Copy`, that is `keyed`, or that is a link (a link is not predicted yet: its pairs are not
part of what a client rewinds); a switch (`toggle`) or a group key that is `keyed` or a link; a
link with a `storage` or a `tracking`; a `cosmetic` type that is not local; and a type of the
interface (its stable name in the module `ui`) declared `predicted` (`ecs.ui_type_predicted`):
the interface lives in the world that presents the game, out of what a client rewinds. Each
refusal sits on the key in cause. A key that takes no value given one (`predicted = true`), or
a value of the wrong kind, is refused with the form to write.

A declaration you write by hand with `ComponentDecl` is checked when the types are frozen, for
what the freeze can see (`ecs.declaration_refused`): a switch, a predicted type and a group key
dense, a link never predicted, a `cosmetic` type local — in the very words of the refusals when
your code compiles, read from one rule —, the key of order of a link and the type of a group
key; and a type of the interface never predicted (`ecs.ui_type_predicted`). It cannot see whether the type is `Copy`, and the
marks of a type are those its option needs, whatever the declaration says. A declaration given
the description of another type is refused too, whatever its kind (a component, a resource
declared with `ResourceDecl::opaque`, an event); the refusal names the module that declares it
and the stable name of the description it borrows (a hand-written description carries the identity
of its own type, see [Describing your types](../engine-core/reflection.md)).

`#[resource(changes_every_step)]` declares a resource that changes at every step (a clock, the
time of the step): a system that reads it runs at every step. `#[resource(predicted)]` declares
a resource a client advances and corrects, like a predicted component: it is `Copy`, or of a
capacity fixed when it is made and copied without allocating (implement `RollbackCopy`); never
of the module `ui`.

A program may play two worlds at once (see [Two worlds of one game](../frame/frame.md#two-worlds-of-one-game)).
Say whose each resource is:

| Declaration | Whose it is |
|---|---|
| nothing | the session's: your module places it at its installation, in the world of the main track alone. No system of the simulation reads it in a pair |
| `#[resource(simulation = make)]` | the simulation's: each world makes its own, and the two worlds of a pair are compared on it |
| `#[resource(per_world = make)]` | each world's own, never compared: a look at the settings, a room of work |

`make` is a pure function `fn(&ResourceFacts<'_>) -> Box<dyn Any + Send + Sync>`. It reads the seed of
the world (`seed()`) and its settings of simulation (`settings::<S>(S::DECL)`), nothing else. Each
world calls it at its birth, before its first step, in the order of the modules. Your module does not
insert such a resource. A module switched on again gets a new one.

In the second world of a pair, only the systems of the simulation run. A system is one of them when
it is `predicted` or exclusive, when it changes the structure, or when it writes a component that is
not `cosmetic`, a resource of the simulation or of each world, or an event that is not
`presentation`. One of them that uses a resource of the session refuses the pair
(`ecs.session_resource_in_simulation`). The engine cannot see what an exclusive system reads: read a
resource of the session there only if you accept that it is absent.

`#[event(presentation)]` declares an event of presentation: a fact a predicted system may send
(an effect starts, a sound plays), which tells the module that plays it. With the option
`rollback`, it has a key that lets that module play it once across a replay (see
[Going back in time](rewind.md#playing-an-effect-once)); without it, a replay sends it again.

### Comparing bit by bit: `SameBits`

When a system writes a run of values with a tracked slice, only the rows whose value really
changed are marked, so the systems that read them run only when needed. "Changed" compares
the bits of the values: a NaN written back with its own bits marks nothing, and `-0.0` written
over `0.0` marks the row. `#[derive(Component)]` writes this comparison for you, field by
field. A field of a type of your own needs it too: derive it with `#[derive(SameBits)]`, on a
structure or an enumeration, with type parameters or not (`MinMax<T>` compares when `T`
does). A field that has none is refused when your code compiles, with a message that names it.

## Writing a system

```rust
use t3dd_ecs::{EcsError, Query, ResourceWrite, system};

#[system(module = "flock")]
fn advance(
    mut movers: Query<'_, (&mut Position, &Speed)>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    let mut runs = 0;
    movers.for_each_chunk(|view| {
        let (mut positions, speeds) = view.split();
        positions.write_tracked_with(speeds, |position, speed| Position {
            x: position.x + speed.x,
            y: position.y + speed.y,
        });
        runs += 1;
    })?;
    tally.runs += runs;
    Ok(())
}
```

Beside the function, the attribute makes a `static` named after it in capitals (`ADVANCE`):
its declaration, what you give to the engine. The function itself stays as you wrote it. It
returns nothing, or a `Result<(), EcsError>`.

The parameters a system can take:

| Parameter | What it gives |
|-----------|---------------|
| `Query<'_, D, F>` | the rows of the entities that have the components `D`, kept by the filter `F` (see [Queries](queries.md)) |
| `ResourceRead<'_, T>`, `ResourceWrite<'_, T>` | a resource, read or written |
| `SettingsRead<'_, S>` | the settings of the set `S` as the world of the system has them: its own value of each where it has one, the common one elsewhere, the defaults in a world without a copy of the set. The system runs again at the step where a value of the set moves, and its track may sleep meanwhile |
| `EventInbox<'_, E>` | the events `E` sent since the system last read them, each seen once |
| `EventOutbox<'_, '_, E>` | sends events `E`; they arrive at the end of the step. It takes the system's deferred writer: a system that sends events of two types, or that also changes the structure, takes one `&mut DeferredWriter<'_>` and calls `emit` for each event instead. In a system cut into the blocks of its query, an event sent out of the walk that says its row is refused ([The row, said by the query](deferred-changes.md#the-row-said-by-the-query)) |
| `&mut DeferredWriter<'_>` | creates and destroys entities, adds and removes components, sends events; the changes are applied at the end of the step, always in the same order. In a system cut into the blocks of its query, a change recorded out of the walk that says its row is refused ([The row, said by the query](deferred-changes.md#the-row-said-by-the-query)) |
| `Random<'_>` | random draws that give the same results at every run of the same world |
| `WakeAt<'_>` | asks to run again at a later step of the track that plays the world (`wake.at(tick)`, `wake.after(4)`), or once a span of simulated time has passed (`wake.after_duration(500_000_000)`), even when nothing changed. A count of steps changes its meaning with the rate of the track; a duration does not: use `after_duration` for anything you think of in seconds. `wake.now()` is the step of the track being played; `wake.start()` is the instant this step starts at: a system that moves something only for a while reads it there instead of the clock of the steps, and asks its next step while it moves, so that its track sleeps after |
| `RowsAdded<'_, T>` | the entities that received `T` since the system last ran (created with it, or given it) and still have it, each once, in the order they received it; `for_each` returns the versions it could not read when the log of the structure lost records: walk your rows again then |

A type alias works as a parameter (`type Movers<'w> = Query<'w, (&'w mut Position, &'w Speed)>;`),
and so does a function that receives a query (`fn push(movers: &mut Query<'_, …>)`). Several
parameters can be grouped in a structure that derives `SystemNeeds`, then used as one:

```rust
#[derive(t3dd_ecs::SystemNeeds)]
struct Steering<'w> {
    movers: Query<'w, (&'w mut Position, &'w Speed)>,
    tally: ResourceWrite<'w, Tally>,
}
```

A grouping that holds a deferred writer or an outbox takes two lifetimes, the task's first and
the world's second:

```rust
#[derive(t3dd_ecs::SystemNeeds)]
struct Spawning<'w, 'x> {
    places: Query<'w, &'w Position>,
    writer: &'w mut DeferredWriter<'x>,
}
```

A parameter that is none of these is refused when your code compiles; so is a query of a type
that is not a component. A system is a plain function: `async`, `extern` and a qualifier of
safety are refused, and so are parameters of type and of lifetime (its lifetimes are elided).
A `#[cfg(…)]` on the function takes its declaration away with it.

### The attributes of `#[system]`

| Key | Effect |
|-----|--------|
| `module = "flock"` (required) | the module that owns the system |
| `name = "flock.advance"` | its stable name, which starts with the module and a dot (refused otherwise); by default the module, a dot, then the function's name |
| `after = "…"`, `before = "…"` | runs after or before another system, named by its stable name, or after or before every system of a module of its phase, named by the module's one segment (`[a-z][a-z0-9_]*`); see "The order of a step" below |
| `phase = "…"` | the phase of the step it runs in: `simulate` (the default), `react`, `publish` or `send`; any other name, `boundary` included, is refused when the step is assembled (`frame.unknown_phase`) |
| `always` | runs at every step, whatever changed |
| `exclusive` | takes `&mut World` as its only parameter and runs alone: nothing else runs at the same time |
| `predicted` | replayed by a client that rewinds (see "Prediction and authority" below) |
| `cosmetic` | local to each machine: it writes only `cosmetic` types |
| `derived` | it writes only `derived` types, and gives the same result when it runs twice |
| `family = "npc_decide"` | a member of a family of systems with a cadence and a budget (see "Families" below); one segment `[a-z][a-z0-9_]*` of a name key, of `NAME_KEY_MAX_BYTES` bytes at most (31), refused otherwise when your code compiles (`base.name_key_invalid`) |
| `passes = "physics.passes"` or `passes = PhysicsSettings::PASSES_NAME` | names the key of a setting, an integer with bounds, that gives the count of passes the system is compiled in (`SystemDecl::passes_setting` judges the setting): written as text, or as the path of the `<FIELD>_NAME` constant that `#[settings]` writes for the field, so the name is written once, in its declaration; never on an exclusive system nor a member of a family, and the key is segments `[a-z][a-z0-9_]*` joined by dots, checked in both forms: refused when your code compiles (`ecs.passes_refused`). Each pass is a node of its own; a parameter that shares its work between the passes reads, when it is built, the rank of its pass (`NeedBuild::pass`) and the count of passes the graph compiled (`NeedBuild::passes`), never the setting, whose value may have changed since |
| `touches(A, B)`, `destroys_with(C)` | the types its deferred changes create, add or remove (`touches()`: none), and the types an entity it destroys has (`destroys_with()`: it destroys none); without them it may touch any type and destroy any entity. `touches` decides whether the system runs where the authority is elsewhere (see "Prediction and authority"); `touches` and `destroys_with` decide what a `cosmetic` or `derived` system may record and destroy (see "Classes of state"); a system that says `touches` sends its events by `EventOutbox`, never by its deferred writer. A world whose authority is elsewhere, and the scope `all` of the going back, refuse what a system does outside them (see [Going back in time](rewind.md#what-a-system-does-outside-its-declaration)); any other world trusts what they say |

A system is never both `cosmetic` and `predicted`, nor `cosmetic` and `derived`, and an
exclusive system is neither `cosmetic` nor `derived` (what it writes is not declared, so no
rule of its class could be checked), nor in a family: refused when your code compiles, on the
key in cause. A key that takes no value given one (`predicted = true`), `touches = "Body"` or
`family(npc)` is refused with the form to write.

### The order of a step

A step runs its phases in their order: `simulate`, `react`, `publish`, then `send`; the
changes deferred in `simulate` and in `react` are applied at the end of their phase. Inside a
phase, `after` and `before` order the systems:

- by a stable name (`after = "physics.solve"`), the system follows or precedes that system;
- by a module's name (`after = "physics"`), it follows every system of the module that runs in
  its own phase, or precedes them all with `before`. The systems of the module in another phase
  are already ordered by the phases, and are not aimed at.

A module's name aims only at the systems of the module that run in the phase. A constraint
towards a system or a module the project does not hold binds nothing: the system keeps its
place. So does a constraint towards a module with no system in the phase, when one of its
systems runs in a phase the order of the phases already puts on the right side, even if
another runs on the wrong side: it is neither bound nor refused. A constraint that the order
of the phases contradicts is refused when the step is assembled (`frame.order_cycle`): after a
system of a later phase, before one of an earlier phase, and towards a module with no system
in the phase whose systems all run in phases that contradict it (`after = "net"` from
`simulate`, when all of `net` runs in `send`). A module is judged by the systems it declares,
whatever a world keeps of them, so a project is accepted or refused the same in every world.
So is a cycle refused, and a system ordered against itself or its own module. Two systems
without a constraint between them keep the order of their declaration.

### Prediction and authority

A client predicts what it does: it runs its systems ahead of the server, then corrects them.
A `predicted` system is the kind the client replays when it rewinds. When a client replays
(the resimulation of a track that marks what it predicts, the scope `marked`), and in a world
whose authority is on another machine, the queries of a predicted system that write a
component walk only the entities marked `Predicted` there (the client's own character, what it
holds); a query that only reads sees every entity: those predicted in their replayed state, the
others (the scenery, the other players) in the last state received. A query that writes also
refuses to write, by its handle (`get_mut`), an entity that is not marked `Predicted` there
(`ecs.query_refused`, the switch named). Its `get` decides by the types of the entity, not by
the switch: it reads an entity whose switch `Predicted` is off, which its walk skips, and gives
`NoComponent` for one without `Predicted`. A `With<Predicted>` you write yourself stays yours:
an entity without it is simply not one of the rows of your query (`NoComponent`). A system both
`predicted` and `derived` is never filtered: it computes from whatever the world holds (the
world positions of every entity). Neither is an exclusive system: a `predicted` one sees the
whole world. The filter the engine adds takes no place among the eight types a filter of yours
may test without reading them: a query admitted on the server is admitted on a client.

A predicted system calls only the maths of `t3dd_math` (`t3dd_math::transcendental::sin`, not
`f64::sin`; `a * b + c` written out, not `mul_add`): the transcendental functions of the
platform may differ in their last bit from one machine to the next, and a replay must give the
same bits everywhere. A call of the closed list (`sin`, `cos`, `tan`, `asin`, `acos`, `atan`,
`atan2`, `sin_cos`, `exp`, `exp2`, `exp_m1`, `ln`, `ln_1p`, `log`, `log2`, `log10`, `powf`,
`powi`, `cbrt`, `hypot`, `mul_add` and the hyperbolic functions) in its body is refused when
your code compiles, with the function to call instead. Written by the path of a float
(`f64::sin(x)`, `<f64>::sin(x)`, `<core::primitive::f64>::sin(x)`), the call is refused as the
maths of the platform, wherever it is written save the cases below; the function of a generic type of yours whose
parameter is a float (`Angle::<f64>::sin(x)`) is yours, and passes. Written as a method
(`x.log(2.0)`), the type of its receiver is not seen, so the name is refused whatever the
receiver: if it is not a float, write the call by the path of its type
(`Journal::log(&journal, …)`), which passes. The check reads the body of the system and the
macros it calls, nothing more: a function it calls, a call through a trait
(`<f64 as Trait>::sin`), a float named by an alias (`type Real = f64`), a float between
parentheses (`<(f64)>::sin(x)`) and a float given to a `macro_rules!` as a type
(`<$t>::sin(x)`, with `$t:ty`) are not seen.
What guarantees the same bits on every machine is the test of the fingerprints between
architectures; the check catches the usual mistake early.

A system that is not `predicted` is a system of the authority, run only by the machine that
owns the state, when it writes a `replicated` type through a query; when it changes the
structure (a `&mut DeferredWriter`) without `touches(…)`, or with a `touches(…)` that names a
`replicated` type (one that does not say what it touches counts as touching every type: a
client would create doubles of what the server sends); or when it is exclusive (what it writes
is not declared). In a world whose authority is elsewhere
(`World::set_authority_check(AuthorityCheck::Remote)`) it is left out of the graph:
a system ordered after it then follows what it was to follow itself, and
`BuiltSystem::authority_only` says it is one, `TestWorld::left_out` and
`GraphSystems::left_out` list those left out, and `TestWorld::run` of one runs nothing. A
system that writes only local types (an effect, the interface), and says so with `touches(…)`
when it creates entities, runs everywhere; so does one that only sends events, and an
exclusive system declared `predicted`. An empty `touches()` is admitted: it says the system
touches no type, so one that takes the deferred writer without changing anything replicated
runs everywhere. A world whose authority is elsewhere checks each change such a system records
against `touches`, and refuses the others, counted in `authority_refused`.

A system is built for the mode of authority of its world, and its graph keeps that mode: a
world of another mode refuses the graph when it is prepared for it and when the graph is bound
to it (`ecs.bind_wrong_value`; the refusal of the preparation names both modes). At the
binding, each node of a system compares the mode it was built for, an exclusive one too, and so
does the point of application of the graph: `apply_nodes` takes the mode the graph is built
for, and its node of plan compares it once with the world's when it binds. A graph whose every
system is left out, without any node of system, is refused all the same.

To change the mode, release the graph bound to the world first: `World::set_authority_check`
is refused while a graph is bound (`ecs.binding_open`). Then set the mode, build the graph
again and prepare the world for it. A mode received through the settings
(`ecs.authority.check`) while a graph is bound waits: `World::authority_check_waiting()`
gives it, as does `world.status` (`authority_check_waiting`, `rules_waiting`). The world
takes it at the next application of its rules made with no graph bound
(`World::apply_rules`). On a running program, the engine compiles the graphs of a world again
for a mode written to its setting, and the value is said running for that world once those
graphs are in force. Today the engine runs the main world alone; another world — whose graph
of the steps alone is compiled again — is followed the same way as soon as the engine makes it
be born. A mode written to a world the engine does not follow keeps waiting, and the journal
says so (`module.world_graph_not_held`). A direct call to `World::set_authority_check`, with no
graph bound, sets the mode at once and replaces the one that waits: the last call wins, until the next
change of a set `ecs.*`, which brings back the mode of the settings (waiting, while a graph
is bound). A `TestWorld` lets go of the nodes it keeps bound before it changes its mode,
then builds its systems again, each then running as at its first run.

### Classes of state: `cosmetic` and `derived`

What decides a game (where the arm is when the blow lands) is predicted; what only shows it
(the feet placed on the ground, the cloth) is `cosmetic`, computed again on each machine. The
rules are checked once, when a system is built and when its graph is put together, never at a
step:

- a `predicted` system reads no `cosmetic` type (`ecs.cosmetic_read_by_predicted`), nor filters
  on one (`With<T>`, `Without<T>`, `RowsChanged<T>`: the rows it walks would differ from one
  machine to the next), no event a `cosmetic` system of its graph sends, and no resource a
  `cosmetic` system of its graph writes;
- a `cosmetic` system writes only `cosmetic` types, and no `predicted` resource
  (`ecs.cosmetic_write_refused`); if it takes the deferred writer, it says `touches(…)` and
  `destroys_with(…)` of `cosmetic` types (`touches()`, `destroys_with()` for none), and sends
  its events by `EventOutbox`, which its graph sees. A type of `touches(…)` or
  `destroys_with(…)` that is not `cosmetic` is refused when your code compiles, on the type,
  and when the system is built, writer or not, by the same rule; the writer without both, when
  the system is built. In a world whose authority is elsewhere and in the scope `all` of the
  going back, an entity it destroys carries only the types of `destroys_with` and those the
  engine sets itself: the destruction of any other is refused. An entity that carries one of these
  types may have a `Placement` and a `ParentLink` too: an effect attached to a parent goes;
- a `derived` system writes only `derived` types (`ecs.derived_write_refused`), and says
  `touches(…)` and `destroys_with(…)` of `derived` types if it takes the deferred writer,
  refused the same way.

A world is never prepared for a graph that breaks them: `World::prepare_systems` checks the
graph (`GraphSystems::check`) before it changes anything.

A `cosmetic` system reads predicted types freely: the cloth follows the body.

### Families: a cadence, a budget, several passes

A family groups systems that do not run in full at every step: the decisions of the
characters one step in four, a search cut by a budget, the physics in several passes per step.
The module declares the family, its cadence and its budget to the template of the step
(`SystemFamily` in `Families`; a name taken twice is refused with `frame.family_duplicate`, a
default budget out of `FAMILY_BUDGET_PERMILLE` with `setting.out_of_range`), which gives its
systems a quota parameter (`StepQuota`, of the frame): a system of a family takes it.

The cadence is every step, one step in n, a rate of its own, or up to n passes per step. One
step in n is spread **entity by entity**: the door stays open at each step, and
`StepQuota::is_due(entity)` says whether an entity is due at this step — each entity once every n
steps, at its own step, the same on a replay. A walk skips the rows not due with one comparison
each, no division. A family at a rate of its own keeps its door shut off its rate.

The quota is the **family's**, not each system's: at the opening of the step, the budget of the
family, a fraction of the step, divided by the mean time of a unit of work of the family over
the steps before (`frame.family.quota_weight` weighs each new measure), is shared among the
nodes of the family in the step — its systems times its passes — in the order of their ranks,
the remainder one unit each to the first nodes. Each node has one unit at least. A system says
how many units it served with `StepQuota::served`; each of its tasks says its own, and the
engine adds them (for a family of one step in n, the entities due it served). The share never depends on which
worker runs first: the same step makes the same world. A family named by a system but
declared by no module is refused when the step is assembled (`frame.family_unknown`). A
system joins a family with
`#[system(family = "npc_decide")]`; an exclusive system cannot (`ecs.family_on_exclusive`,
refused when your code compiles, and when a declaration written by hand is built): it is a
barrier, never cut by a quota.

Every parameter may shut its system's door at a step (`SystemNeed::gate`): the quota does,
off its cadence, past the passes of the step, or when it gives nothing. The door is read
first, before anything else, so a system off its cadence costs one read and runs no block. A step it asked for with `WakeAt` that
passes while its door is shut does not wake the graph at each step: the system keeps it, and
runs when its door opens again.

**The share of a system with a query is a window of rows.** The engine gives its first query,
at each step, only the rows of its share, from where the step before stopped; past the last row
it goes on at the first, one lap at most. Serve every row the walk gives you:

```rust
#[system(module = "npc", family = "npc_decide")]
fn decide(quota: StepQuota<'_>, mut minds: Query<'_, &mut Mind>) -> Result<(), EcsError> {
    let mut served = 0;
    minds.for_each(|mut mind| {
        mind.decide();
        served += 1;
    })?;
    quota.served(served);
    Ok(())
}
```

- Keep no cursor and do not stop at `StepQuota::units()`: the system is cut into tasks that run
  on several cores, each on its part of the window, and `units()` is the count for all of them.
- The rows served follow the world and the quota only: they are the same whatever the cores and
  the size of the blocks. No row out of the window is visited.
- Each system of the family has a place of its own among its rows. Its passes of one step serve
  the same rows, so that a row served plays the whole step. A step whose door is shut moves
  nothing.
- When entities are created or destroyed, a place among the rows names another row: a row may
  then wait one lap more, or be served sooner.
- **Changes** (`RowsChanged`, `AnyRowsChanged` on the first query): a change waits for the window
  that holds its row. The filter keeps what changed since the lap before
  began, so a change may be seen in two laps; and a system that writes the type it filters on
  sees its own writes again at the next lap. One case loses a change: a creation or a destruction
  moves the row behind the place reached, so that it waits one lap more, and the change is older
  than the lap before. If each change counts, use a family of one step in n without a filter, or
  a mark of your own that the system clears. `RowsAdded` in such a system reads from the same version, so it may give a row
  more than once.

Three kinds of systems have no window:

| System | What it does |
|--------|--------------|
| in a family of one step in n | walks every row, on several cores, and keeps the rows due with `is_due`; do not stop at `units()` |
| without a query | runs as one task, and serves `StepQuota::units()` units of its own |
| `predicted` | runs as one task and walks every row; it serves `StepQuota::units()` rows from a cursor kept in a `predicted` resource of your module, so that a rewind puts it back |

A `predicted` system whose **first query writes** cannot take a quota: it is refused when the step
is assembled (`ecs.declaration_refused`). Where the authority is elsewhere, such a query keeps the
predicted entities only, so a place among its rows names another row than on the authority. Take
the quota in a system whose first query reads, and write in a system after it. A system that is
`predicted` and `derived` keeps every row, and has a window as any other.

A family of several passes per step holds in one phase: its
systems declaring two phases is refused when the step is assembled
(`frame.family_across_phases`), since its passes follow each other with no point where changes
are applied between them. In the order of its phase it is one block, placed pass by pass at the
place of its first member: « after S » follows the last pass of S, « before S » precedes its
first, and a system that should sit between two members of the block is refused
(`frame.order_cycle`). Two systems without a constraint between them keep the order of their
declaration.

A family of several passes per step has one node per pass, each built for its pass
(`SystemSetup::pass`, which a parameter reads with `NeedBuild::pass`), the passes one after the
other. A pass sees what the one before wrote. The entities created and destroyed in the passes
are changed once, at the end of the last pass, in the order of the passes: the template of the
step places every pass inside its phase, and the point where the phase's changes are applied
after the last. A pass the step
does not make (fewer passes than compiled) runs nothing, its door shut by the quota. The graph
is compiled for the bound of the cadence (`SubSteps(n)`); the passes of a step are the module's
own setting when it gives one with its family (`FamilyPasses`, the set and the reading of the
value), read again at the boundary of a step when its copy changes; a value past the bound
compiled is said in the journal, and the passes before stay. `StepQuota::passes()` gives the
passes of the step, `StepQuota::sub_step_ns()` the duration of one. Each pass reads its inboxes and the
rows added as a system of its own: a system that reads events in each of four passes sees
them four times. To handle them once, read them at the pass 0 only: a parameter of your own
reads its pass when it is built (`NeedBuild::pass`) and its family (`NeedBuild::family`), as
the quota does.

### When a system runs

Before running a system, the engine checks whether it has anything to do, with one read per
type, resource or event it reads. It is the system's **activation**, which comes from what it
declares:

| Activation | When it runs | Comes from |
|------------|--------------|------------|
| on change (default) | something it reads changed since its last run | a system with none of the below |
| every step | at every step | it reads a resource declared `changes_every_step` |
| at a deadline | at the step of its track it asked for with `WakeAt` (a step, or the first step whose start reaches the end of a span of simulated time), or earlier if something it reads changed | it takes a `WakeAt` |
| always | at every step | it is declared `always` |

A deadline asked as a step keeps its step, whatever happens after; a deadline that falls among
steps a sleeping track skipped is served at the first step played. A span of simulated time keeps
its instant until the system is called back: the system runs at the first step whose start
reaches it, neither before nor later, even when the rate or the step mode changes while it waits
(under a variable step, whose steps are known only as they come, each step compares its own
start with it). A run that asks both a step and a span of time is called back at the first of
the two that comes.

A system runs at least once, the first time.

A run that fails does not count. When a system run alone returns an error, its deferred
changes are dropped and it takes back what it had before: the version it compares with, its
last run, its deadline, the cursor of each inbox. When a step is abandoned, every system that
ran in it after the last point of application already applied in the step does the same, not
only the one that failed; the deadlines and the inboxes are given back at once, so a graph
built again before the next step reads the same events. A system that ran before that point
keeps its run: its deferred changes are applied and its events sent, and it never makes them
twice. A point of application that stops on its way (a store or a queue held elsewhere)
ends at the first system it did not reach; the node of the point fails, so its step is
abandoned. The systems it did not reach are taken back with those after the point, and play
their changes again at the next step: none of their changes is refused or lost. The system
it stopped in keeps what was applied of it; the rest of its changes are refused and counted
(`deferred_refused`), and it is not played again.
Run again, each system taken back sees the same changes and the same events, and makes its
deferred changes again, even if nothing else moved. The events a system lost are never given
back: its inbox comes back no further than the oldest event still kept, so a loss is counted
once and the total never goes down. An inbox never comes back past where it is: a system that
fails before it reads its inbox keeps the events it lost to count, and counts them when it
runs again. A step abandoned, or a run alone that failed, does
not use up the time events are kept: an event sent the step before is still read at the next
step. Past `ecs.events.retention_steps` such steps in a row, the queues turn all the same and
the oldest events are lost, and counted: a queue never grows without a bound, even when a
system fails at every step. What a system wrote directly before the error (a component through
a query) stays written: a `+=` on a row already written is made again.

### Running on every core

The engine splits the rows of a system's first query into blocks, and runs the blocks on as
many cores as are free. You write the function once; it receives only its share of the rows.
Two systems run at the same time when neither writes what the other reads or writes. A system
that writes a resource, reads an inbox, takes `RowsAdded`, or has a second query that writes,
runs as one task over all its rows, since that parameter cannot be shared between tasks. A
second query that only reads stays shared, but each task walks it whole: keep the query you
walk by rows first. A system that writes deferred changes is called once per block, so the
order the changes are applied in never depends on the number of cores.

`RowsAdded<'_, T>` wakes the system when `T` is added, but reads no value of `T`: the same
system may write `T` (`Query<'_, &mut T>`), to set up the rows that just arrived.

The result of a step is the same on one core or on many, and the same as when each system runs
alone, one after the other, in the order of the graph.

### What a parameter can ask of its plan

A parameter of your own is a type that implements `SystemNeed`: it is built once with the
system (`build`, given a `NeedBuild`), planned once before each run (`plan`, given a
`NeedPlan`), then taken by each task (`fetch`, given a `RunCtx`). Beside the parameters of the
table above, a parameter that writes one output per block of rows, or that follows the changes
of the world at its own pace, can ask the following. A system none of whose parameters asks
any of it pays nothing for it.

| What it asks | Where | What it gets |
|--------------|-------|--------------|
| the blocks of the run | `NeedPlan::blocks()` | how many blocks the query that gives the blocks of the system (its first query) planned in this plan; `None` before that query is planned, so write the parameter after it, and for a system whose blocks no query gives |
| the rows per block, archetype by archetype | `NeedBuild::want_block_runs()` at its building, then `NeedPlan::block_runs()` | for each archetype that query planned, in its order, its range of blocks and the rows a block of it holds at most: enough to reserve one output per block before the tasks run. The list is kept by the system and written again only when the archetypes or their blocks changed |
| the rank of the block being walked | `ChunkView::block()`, on a view of the first query | the rank of the block among the blocks of the plan, whatever the range of the task: the index of the output to write. The view of another query says the rank in the plan of that query |
| a call when there is no row | `NeedBuild::call_without_blocks()` | when the first query plans no block, the system still runs once, its task given the blocks `0..0`: the parameter can say what it has to say without a row (that everything was removed, for instance). Refused to a system that changes the structure (`ecs.declaration_refused`): write the structure in another system |
| a window of rows | `NeedBuild::want_row_window()` at its building, then `NeedPlan::narrow_rows(start, len)` | the first query of the system walks, for this run, only `len` of its rows from the rank `start` in its order (archetypes in their order of creation, then their groups by key, then their rows: the same whatever the size of the blocks). `start` is taken modulo the rows of the query, and the window runs on past the last row to the first, one lap at most: a cursor that moves by `len` at each run serves every row once per lap, as long as the count of rows of the query stays the same (keep the cursor reduced: a large one lands far away when a row is added). A change made out of the window is not seen by a later run through `RowsChanged`, unless the parameter gives the version its lap reads from (`NeedPlan::read_changes_since`). Where a `predicted` system that writes keeps only the predicted entities, the ranks count those archetypes only. The rows are walked in the order of the query even then (those at the start of the query first), so that deferred changes are applied in the same order whatever the size of the blocks. The system plans only the blocks the window touches, each task walks its range of them (`RunCtx::blocks()` then counts the blocks of the window, 0 its first), and no row out of the window is visited. The rows counted are those of the archetypes the query matches, before its filters of rows (`Enabled`, `RowsChanged`), which then apply inside the window. A window of at least every row walks the query whole, in its order; a window of no row plans no block. Other queries of the system, reads by handle and `NeedPlan::blocks()` are not narrowed. Finding the window costs a search by halves in the archetypes of the query and in the groups of two of them, nothing per entity |
| a window once every parameter is planned | `SystemNeed::plan_rows`, with `NeedPlan::rows()` and `NeedPlan::filters_changes()` | called after the plans of all the parameters, whatever their order: `rows()` gives the count of rows of the first query that the ranks of a window count (`None` for a system that may not be narrowed), to keep a cursor reduced; `filters_changes()` says whether that query keeps its rows by what changed, to give the version of the lap (`NeedPlan::read_changes_since`) |
| rows served lap by lap | `NeedBuild::want_row_laps()` at its building | the same window, for a parameter that keeps a cursor from one run to the next, as the quota of a family does. A system without a query has nothing to narrow and is accepted; a `predicted` system that is not `derived` runs as one task over every row, and is refused if its first query writes |
| a run when nothing moved | `SystemNeed::asks_run` | answer `true` and the system runs although nothing it reads changed; a gate that is shut (`SystemNeed::gate`) still wins |
| the changes since a version of its own | `NeedPlan::read_changes_since(version)` | the filters of changes of the queries and `RowsAdded` read the changes after that version for this run (`RunCtx::since`), 0 for every row; asked by two parameters, the oldest wins. When the system runs is not changed by it |
| what the graph was built with | `NeedBuild::blocks_claimed()`, `phase()`, `module()`, `host()` | whether a query before it gives the blocks; the phase and the module of its system, to refuse a phase it does not serve or to declare under its module; and the object the one that assembles the graph lent every building (`SystemSetup::with_host`), to convert to the type it knows |
| the removals waiting | `StorageShare::removals_after(version)` | at most how many entities were destroyed or components removed after a version, and whether the log of the structure still keeps them all, without reading a record: enough to reserve room before reading them |
| the trims | `StorageShare::trims()` | a count that moves at each trim of the world that succeeds (`World::trim`): a parameter that holds room of its own gives it back at the first plan that sees it move |

None of these allocates once the first plan is made, except at a plan where the query matches a new archetype: the list of the rows per block, and the list a window of rows is found in, then grow by one.

### What is refused

| Code | When |
|------|------|
| `ecs.access_contradiction` | a system names the same data twice with a write among them (a query that writes `Position` and one that reads it), or takes two deferred writers (two `EventOutbox`, or an `EventOutbox` and a `&mut DeferredWriter`), or two `EventInbox` of one type of event (they would share one reader). Refused when the system is built, with the system and the type named |
| `task.access_conflict` | at run time, a system finds the data it declared held by another one: a mistake in a declaration, never a wait. The message names the system and the type |
| `ecs.bind_wrong_value` | a graph of systems bound to another world than the one it was made for, or to a world not prepared for it; a system built for another world added to a graph; a built system already prepared for one graph, prepared again for another; a graph whose systems were built for another mode of authority than the world's, prepared for it or bound to it, or systems built for two modes gathered in one graph; a rank of a `TestWorld` that another system holds |
| `ecs.stale` | a node of a graph whose world was prepared again without it: its reader of events, or its writer of deferred changes, was removed or given to another |
| `ecs.system_name_taken` | two different systems of one stable name in a graph: give one of them another name. The passes of one system are one system |
| `ecs.batch_outside_touches` | an exclusive system applies a batch of the world that holds a type it does not name in `touches(…)`, in a world whose authority is elsewhere or in the scope `all` of the going back: nothing is created |
| `ecs.rollback_scope_refused` | in the scope `all` of the going back, a system not `predicted` writes what is `predicted`, a `predicted` system writes what is not, or one changes the structure without `touches(…)`: the graph is not prepared, or the scope not opened |
| `ecs.session_resource_in_simulation` | in a pair of worlds, a system of the simulation uses a resource of the session: the message names the system, the resource and its module. Declare the resource `#[resource(simulation = make)]` or `#[resource(per_world = make)]`, or read it in a system that writes nothing of the simulation |
| `ecs.family_on_exclusive` | an exclusive system declared in a family; refused when your code compiles, and when a declaration written by hand is built |
| `ecs.cosmetic_read_by_predicted` | a `predicted` system that reads a `cosmetic` type or filters on one (when it is built), or an event a `cosmetic` system of its graph sends or a resource it writes (when the graph is checked, and when a world is prepared for it): the advice is to read it elsewhere, or to send or write it from a system that is not `cosmetic` |
| `ecs.cosmetic_write_refused` | a `cosmetic` system that writes, touches or destroys with a type that is not `cosmetic`, or writes a `predicted` resource (take `predicted` off the resource, or write it elsewhere), or takes the deferred writer without `touches(…)` and `destroys_with(…)` of `cosmetic` types |
| `ecs.derived_write_refused` | a `derived` system that writes, touches or destroys with a type that is not `derived`, or takes the deferred writer without `touches(…)` and `destroys_with(…)` of `derived` types |
| `ecs.ui_type_predicted` | a type of the interface declared `predicted`: refused when your code compiles, and when a declaration written by hand is frozen |
| `ecs.declaration_refused` | a parameter asks a call without blocks (`NeedBuild::call_without_blocks`) of a system that changes the structure (it takes the deferred writer or an outbox): such a system is called block by block, with the writer of each. Write the structure in another system. Also: a parameter serves the rows lap by lap (`NeedBuild::want_row_laps`, so `StepQuota`) in a `predicted` system whose first query writes, when the system is built; a parameter asks a window of rows (`NeedBuild::want_row_window`) of a system without a query, or of one that also reserves an output per block (`NeedBuild::want_block_runs`), when the system is built; a parameter gives a window at its plan (`NeedPlan::narrow_rows`) without having asked it at its building, or a second window at one plan: the run fails |
| `ecs.passes_refused` | a system in `passes` that is exclusive, a member of a family, or whose key is not segments joined by dots: refused when your code compiles, and when a declaration written by hand is built; a setting no setting of the build has, or one that is not an integer with bounds, refused by `SystemDecl::passes_setting` |

## Trying a system: `TestWorld`

`TestWorld` makes a world of the types you give, and runs one system alone, on the calling
thread, then applies its deferred changes:

```rust
use t3dd_ecs::{EcsRules, ReflectedValues, TestWorld};

fn advance_counts_its_chunks(rules: &EcsRules) -> Result<(), EcsError> {
    let mut world = TestWorld::new(&[&FLOCK], &[&FLOCK_RESOURCES], rules)?;
    world.insert_resource(Tally::default())?;
    world.create_now(&mut ReflectedValues(&[
        (Position::DECL, &Position { x: 1.0, y: 0.0 }),
        (Speed::DECL, &Speed { x: 2.0, y: 0.0 }),
    ]))?;
    world.run(&ADVANCE)?;
    assert_eq!(world.resource::<Tally>()?.runs, 1);
    Ok(())
}
```

The second argument lists the resources and events of your modules (each module's
`ResourceSet`), the third the rules of the world (`EcsRules`, made from what the engine read of
the machine). A resource the systems use is inserted before they run. A test world keeps each
system it ran, as the game does: a second run compares with the first, an inbox goes on from
where it stopped, `RowsAdded` reads only what was added since.
`world.run_alone_at(&ADVANCE, rank)` places the system at a rank of your choice, so that
several systems record their deferred changes in the order of a graph; it does not apply them
(`world.write_queued_now()` does). A step played this way is exactly what the engine plays, so
a test of a system alone tells you what the system does in the game.
Each run alone that succeeds is a step for the events: it ages them as a step of the world
does, and an event waits for as many as the world keeps queues; one that fails does not. A run
alone does not move the step `WakeAt` reads: it reads the step its track opened last (step 0
before any), so a deadline comes due only when a step of the track reaches it. To let time pass
in a test, open and close a step with the `StepTime` you want. A world no track has stepped yet
knows no rate: `after_duration` calls back at the next step there, early rather than late.

`world.run_system_alone(&ADVANCE)` runs a system on any world, without applying its deferred
changes, but builds it afresh at each call: every run is its first, though an inbox goes on
with the reader of its rank. It adds its own node to the graph of the systems run alone and
removes nobody's, so it can be mixed with a test world's runs. Two systems that record
changes at the same rank share its writer: the second is refused with `ecs.busy` until the
first's changes are applied, so give them two ranks (`run_system_alone_at`). A run that fails
drops its own deferred changes, never those of another.

## How the engine wires systems

You do not do this yourself in a game: the engine does it when it builds the graph of a step.
A tool that builds its own graph follows the same order:

1. **Build** each system for its place in the graph: `SYSTEM.build_for(&SystemSetup::new(world_id, types, rank))`,
   with `.with_pass(k)` for the pass `k` of a family of several passes, `.with_resim(true)`
   for the graph of a replay in the scope `marked` (one that replays every predicted entity,
   the scope `all`, needs no filter), `.with_authority(mode)` for the mode of authority of the
   world: the graph keeps it, and preparing a world of another mode is refused. Make each node
   of a pass run after each node of the pass before.
   Its accesses, its activation and its node come out of it. A system left out
   (`built.left_out()`) gets no node and takes no place: add it to the `GraphSystems` all the
   same (it is listed by its name, `left_out()`), and build the next system at its rank.
2. **Gather** the built systems in a `GraphSystems`, **check** them as one graph
   (`systems.check()`: the rules of the classes over the whole graph), and **prepare** the world with
   `world.prepare_systems(slot, &systems)`: the world registers a writer of deferred changes
   for each system that records them, a reader of events for each inbox, and what each system
   writes, kept per graph (`GraphSlot`), so that several graphs of one world each keep their
   own; two graphs never share a writer. A preparation replaces the previous one of the same
   graph: an inbox at the same rank goes on with the reader it had, from where it stopped, and
   the writers and readers the graph no longer names are removed, so a graph compiled again and
   again leaves none behind (an old node that still reads through a removed reader gets
   `ecs.stale`). Everything is checked before anything changes: a preparation refused leaves
   the world as it was. It is refused during a step (`ecs.step_open`) or while a binding is
   open (`ecs.binding_open`). The two last slots, `GraphSlot::ALONE` and `GraphSlot::TESTS`, are the
   engine's own.
3. **Bind** the compiled graph to `world.storage_binding()`: each system takes its share of
   the world's storage, given back when the graph is released. The nodes of each point of
   application come from `apply_nodes(world_id, types, point, mode)`, given the mode of
   authority the systems were built for: a world of another mode refuses the graph there.

## Listing and switching the systems of a running track

Four commands read and switch the systems of a track. They act on the main track unless the
call names another.

| Command | Effect |
|---------|--------|
| `system.list {module, phase, limit, cursor}` | the systems in the order of their ranks, one page at a time: their state, what wakes them, their runs, skips and times |
| `system.describe {name}` | one system: what it writes, its order, the systems of its phase it never runs beside |
| `system.disable {name}` | switches it off from the step of the next boundary |
| `system.enable {name}` | switches it on again |

- The state is `on`, `off` or `suspended` (after a panic: `task.system.resume` runs it again).
  The run that panicked loses neither the step it was to be called at nor the changes it had to look at:
  resumed, the system runs at once if that step has passed. What it had written stays written.
  Events it had read to the end are not given again; a read the panic cut is given again whole.
  Switching a suspended system on leaves it suspended, and the answer says so.
- The next page starts at `next`, given back as `cursor` (a text). `more` says whether there is
  one.
- The times are absent while `task.node_timing` is off.
- A system compiled in passes has a row per pass; a switch acts on every pass.
- In a world whose authority is elsewhere, the systems of the authority have no place in the
  graph: `system.list` gives them last, `in_graph` false.

A system switched off plans nothing and never runs; the others run as usual, those ordered
after it too: the answer names them in `followers`. It never keeps its track awake: neither a
system that runs at every step nor the deadline of a `WakeAt` holds the track while the system is
off, and the track falls asleep as if it did not have it. Another system that is on still keeps the
track awake. It stays off when the graph is compiled again (a module turned on, off or reloaded),
as long as the track still has a system of that name.

`system.enable` wakes the track. The system sees everything that changed since its last run, once;
a deadline that passed while it was off is served at once, once.

A system suspended after a panic follows the same rule: it never keeps its track awake, and
`task.system.resume` wakes the track. A new graph runs it again, and wakes the track too.

While a new graph waits to be installed, `system.list` gives the systems of the graph in force,
and a switch is refused with `command.unavailable`: call again at the next boundary. A new graph
the scheduler refuses changes nothing: the systems of the graph before are still listed and
switched.

While two worlds play the same steps (a client that predicts and its server), a `predicted`
system or one of the authority is not switched: the two worlds would diverge, and the call is
refused with `frame.system_switch_diverges`. A `cosmetic` system switches everywhere. A name no
system of the track has, a node of the engine included, is refused with `frame.unknown_system`.

The topics `system.enabled` and `system.disabled` say each switch that changed something. With
`dry_run`, `system.enable` and `system.disable` answer what they would do.

## Reloading the code of the game: new keys for the same types

When the code of a game is loaded again and its types keep their shapes, the world keeps
every entity: freeze the registry of the new code, then give the world its keys with
`world.rekey(&types)`. Each type of the world, its resources and its events included, is
found again by its type in Rust, else by its stable name, or by a former name (an alias). A
former name belongs to one type only: the freeze refuses it twice. Nothing is copied: each
column keeps its chunks, its marks and its version, each entity its place, each archetype its
number; resources keep their values, queues of events their events and their readers, the
structure log its records, written again at the new keys so that a reader of the log misses
nothing. A type the new code no longer declares is forgotten if the world holds nothing of
it; a type new comes with an empty store. A record of the log about a type forgotten (a keyed
value or a link given, then taken back) is kept, and names no type: never the type that took
its key. The answer, a `RekeyReport`, says how many types were kept, added and forgotten, the
archetypes renumbered, the records of the log rewritten, and those of them left without a
type (`log_records_without_type`): a reader of the log by stable name reads them as a change
of a type it cannot name.

Do it in the service batch, out of a step, once every graph of the world is let go:

1. Release the graphs bound to the world and drop their nodes, and apply what waits
   (`world.write_queued_now()`, or the boundary of the next step).
2. `world.rekey(&types)`.
3. Build every system again from `world.types()`, prepare the world for the new graphs and
   bind them, as above. What was built for the old keys is refused where it meets the world,
   with `ecs.types_changed`: a `GraphSystems` at `prepare_systems`, the node of a system, of a
   point of application (`apply_nodes`) or of the step `trim` (`trim_nodes`) at its binding,
   before it takes any share, a query at `world.query`. A creation batch made for the old types
   and never applied is refused with `ecs.wrong_type`; one split over several steps refuses
   its rest with `ecs.types_changed`: what it already created stays, counted by the progress
   of the calls that made it. Give it up as any batch: give back the handles reserved for its
   rest with `world.cancel_creation_batch`, then build the rest again for the new types. A
   batch done or cancelled gives an empty progress, new keys or not.

A `TestWorld` takes new keys by its own `rekey`, which lets go of the nodes of the systems it
keeps, gives the world the keys, then builds those systems again: they run on as before. The
freeze the world has already changes nothing, and a step open is refused before anything is
let go. New keys refused leave the world as it was, but its systems are built again all the
same, each running next as at its first run. New keys taken and a system that cannot be built
for them (a type the new code no longer declares) give the error of that building, never
`ecs.rekey_refused`: the world then has the new types, and each run gives that error again
until new keys for which every system kept can be built.

An observer of the structure that keeps a key of a type from one call to the next reads its
new key in the `KeyMap` it is given (`StructureObserver::rekeyed`); one that reads its keys in
the types of the world at each call has nothing to do.

What a tool took from the types before keeps the old keys: a `ComponentKey`, a `ResourceKey`
or an `EventKey` may name another type, or none, once the world has new ones. Read it again in
`world.types()`, by the type (`key_of::<T>()`) or by its stable name. A reader of events added
by hand (`world.add_event_reader::<E>(name)`) is kept, with its cursor and its losses; once its
type has another key, its former `EventReaderId` is refused (`ecs.stale`, `ecs.wrong_type` or
`ecs.unknown_type`, never a read of another type): find it again with
`world.event_reader::<E>(name)`, out of a step. Since the name is what finds it, a name is held
once per type of event: a second reader of the same name is refused
(`ecs.event_reader_name_taken`). The readers of the inboxes of systems are found again when the
world is prepared for the new graphs.

A refusal (`ecs.rekey_refused`, the reason in `RekeyRefusal`) leaves the world exactly as it
was: everything is checked, and every table at the new keys made beside the world, before
anything of the world changes.

| Reason | When | What to do |
|--------|------|------------|
| `SharesAlive` | a share of the storage lives: a graph still bound, or its nodes kept | release the graphs and drop their nodes |
| `DeferredPending` | deferred changes or commands wait, or an application is begun | apply them first |
| `LayoutChanged` | a type has another shape, version or type of value | carry the world by the migration of the scene |
| `DeclarationChanged` | a type is declared otherwise: storage, marks, switch, role, classes, group key, link, `replace_recorded`, companion, `switched_off_at_birth`; for a resource, `every_step` or `predicted`; for an event, `presentation` | declare it as it was, or carry the world by the migration |
| `TypeGone` | a type the new code forgets is still held: an archetype, even empty, keyed values, links, a resource, events | declare it again, or take it out of the world first |

`world.rekey` is also refused during a step (`ecs.step_open`) and while a binding is open
(`ecs.binding_open`); given the freeze the world has already, it changes nothing and gives an
empty report, even then. It costs what it renumbers, never the entities: the types, the
archetypes, the lanes of the writers and the records of the log.

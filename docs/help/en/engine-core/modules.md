# Modules

Every feature of the engine is a module that a project chooses. A module the project does
not choose is not in the game it builds. A module chosen and switched off costs nothing to
an image. This page says what a module implements and what it is given.

## The contract

A module is a crate that exposes `pub static MODULE`, whose type implements
`ModuleDefinition`. The host of the modules calls its steps, always in the same order:

| Step | Where it runs | What it does |
|------|---------------|--------------|
| `declare` | at the start of the program | says, by data, everything the module may bring: commands, settings and sets of setting keys, components, the sets of resources its commands read, memory accounts, journal channels, error codes, systems, facts it gives and reads, capabilities, offers, and the setting that gives its threads their time to end after its stop; pure, two calls give the same value |
| `prepare` | in the background, never with the world, on a waited worker (`task.waited_class`) when one is free; otherwise on a worker of service, at launch as for a module switched on in play; at launch, possibly on the thread of the launch itself, so it never waits for that thread | reads files, builds tables, opens threads and timers; gives back its own prepared value |
| `install` | at the service point of the frame | places in the world what `prepare` built |
| `settings_changed` | at the service point | one of its sets of settings changed |
| `settings_waiting` | at the service point, after `settings_changed` | a value of one of its settings waits for the reload of one of its resources, or of the module, or waits no more; optional |
| `facts_changed` | at the service point | a fact it reads changed; a family is told by the pattern declared (`platform.a11y.*`), never by the name of a member |
| `background_done` | at the service point, before `serve` | a work of the background it posted ended (see « Working in the background »); optional |
| `serve` | at the service point | its service was asked, by one of its threads or one of its commands, or the instant it gave to be served again has passed (`service_due`) |
| `trim` | at the service point | gives back what it keeps in reserve; it frees nothing itself: it puts each block it gives up, whole, in the room it is lent (`gone.add(Box::new(block))`), and a background worker frees it after the lot, so that no step waits for the system to take the memory back; a value whose drop runs code the simulation sees is dropped in `trim`, never put there |
| `stop` | at the service point | gives back what it took; it never waits |

A module with nothing to do at `declare`, `install`, `trim` or `stop` still writes the step,
so that none is forgotten, by one line inside its `impl` block in place of the method:
`t3dd_module::declares_nothing!();` (it declares nothing), `t3dd_module::installs_as_is!();`
(the prepared value runs as it is; the type implements `RunningModule` too),
`t3dd_module::trims_nothing!();` (it keeps nothing in reserve) and
`t3dd_module::stops_nothing!();` (it took nothing to give back).

A preparation may also say it cannot run yet (`PrepareContext::blocked`): the module waits,
blocked, and its preparation runs again when one of its threads asks its service.

A module may name the facts it needs to run (`needs = ["xr.runtime"]` in its manifest). When
one of them is absent on the machine, the module waits, blocked, without its preparation being
called: `module.list` and `module.status` name the fact it misses, and the journal says why.
Asked on, it starts by itself as soon as the fact comes — a headset plugged in, a driver
updated —; switched off meanwhile, it simply stays off.

The name of a module is never empty: a list of modules where one has an empty name is refused
at the start (`module.name_empty`); the empty name means « no module » wherever a module is
named in an answer.

Two more rules are checked at the start. A channel of the journal takes a name of the
engine, so that `journal.level.<channel>` can name it; any other name is refused
(`module.channel_name_refused`). A set of components or of resources names the module that
declares it; a set that names another module is refused (`module.types_not_its_own`).

## What a module is given

Its preparation hands it three handles. It clones them and keeps them in its prepared value,
its running state or one of its threads:

- `ModuleOpener` opens its lanes, dedicated threads, timers and tasks, under its own name;
- `FactOutbox` publishes the facts it gives;
- `ServiceRequester`, made by the opener, only asks its service.

The opener also says that a resource of the module was made again with the values that waited
for it (`say_reloaded`, see below).

Each handle belongs to one life of the module: from a switch-on to the stop that follows.
Once that life ended, an opening is refused with `task.owner_revoked`, and a publication with
`module.handle_revoked`. An opening that crossed the stop is closed again by the handle
itself. A request of service of a life that ended does nothing.

After `stop`, the host closes what the life still holds: it disarms its timers and asks its
threads to stop, and says what the module left (`module.stop_left_over`). It never waits for
a thread.

The preparation also gives, on demand:

- `shared_commands`, the frozen registry of the commands as a shared pointer: a thread of the
  module that serves calls keeps it for its whole life;
- `emitter(topic)`, a `TopicEmitter` for one of the topics your sets of commands declare (see
  below);
- `keep_for_host` and `kept_for_host`, a value the host holds for you from one life to the next
  (see below);
- `offer_taken(name)`, whether a module present — switched on or not — takes the offer `name`
  you declared (each offer is declared once: a name declared twice is refused at the start,
  `module.declared_twice`): skip building an offer nobody takes; a name you did not declare is refused with
  `module.offer_undeclared`;
- `take_host_offer(name)`, a value the program of the host gave at its launch
  (`EngineBuilder::host_offer`, declared with `takes_from_host`): a lease, as for the offer of
  a module, which comes back to its place at your stop and is taken again at the next
  switch-on. A value the program did not give is `module.offer_absent`: go on without it.
  One module only takes a given value: two are refused at the start
  (`module.offer_taken_twice`).

## Emitting your own topics

A topic says an instant: a device plugged in, a device gone. A client that subscribes sees it
come without reading a list again; what lasts, such as the number of devices, stays a fact you
publish. Declare the topic in one of your sets of commands, then ask an emitter for it in your
preparation: `context.emitter("mymodule.device_added")?`. A topic that none of your sets
declares is refused with `module.topic_not_its_own`: a module emits only its own topics. A
topic you declare that the registry of the commands does not hold, because your sets were not
merged into it when it was frozen, is refused with `command.not_found`.

`TopicEmitter` can be cloned and shared between threads: keep it in your running state, on one
of your threads, or in the state of your module in the world. `emit(payload)` sends the event
on the main track, at step 0 and for no command, as the host sends the `module.*` events. It
allocates nothing and takes no lock, so it may be called anywhere, a step included: when nobody
listens, it costs two atomic loads and returns `false`.

The emitter belongs to one life of the module, which begins with the preparation that made it:
an event sent while that preparation runs is sent, even if the switch-on then fails. Once that
life ended, `emit` sends nothing and returns `false`. It reads the life without a lock: a call
that read it just before the stop may still send one event after it, so after `module.stopped`
— after the next `module.started` too, should that call be held up that long. A client must not
take an event that closely follows the stop of its module for a false one.

## Handing a value to the host

`keep_for_host(value)` hands the host a value, an `Arc` of anything shareable, that it holds
until the host itself ends. Use it for what must outlive a life of your module, such as the
doorbell a thread of a later life rings. The value is written at once: whatever happens next to
the preparation — it fails, panics, or is abandoned because the module was asked off — the
value stays. Each later preparation reads it with `kept_for_host`, which gives a clone of the
pointer (`Arc::downcast` it to your type); after a call in the same preparation, it gives that
value. Nothing ever takes it away. One value per module: a second call replaces the first.
`take_kept`, what a blocked preparation kept for its next try, is a separate thing and does not
touch it.

When the host ends, each value drops with its module, after what the life of that module made,
from the module started last to the module started first; a drop that panics there is caught, counted
and written to the journal (`module.drop_panicked`), as for every value of yours. A value
handed by a preparation still running when the host ended drops, caught the same way, once the
last preparation still running ends. A clone that one of your threads still holds keeps the
value alive: it drops with that clone, on that thread. A value replaced by a second call drops
at once, in your preparation, caught the same way: a drop that panics there is counted and
written to the journal, and your preparation goes on.

## Taking the main thread

The loop of the system's events must run on the main thread on several systems. A module that
runs such a loop (the module `window`) does not take that thread itself: when the engine moved
its conductor to a thread of its own, it publishes a `MainThreadDoor` with the registry of
commands, and the main thread waits behind it. Read it in your preparation with
`t3dd_command::published::<MainThreadDoor>(context.commands())`; when it is there, give it your
loop, a `MainThreadLoop`, and what asks that loop to leave, a `LoopLeave`, with `give`. The main
thread runs your loop as soon as `Engine::run` is called; it lends it an `EngineEnd`. To stop the
engine (a window closed), call `ask_stop` and keep serving your events and what is posted to you:
the modules stop while your loop runs, so your module closes its windows through it. The engine
asks your loop to leave once it has stopped, and also when its conductor's thread ended on a
panic: leave then, whatever you were doing. A request to leave that comes before your loop
starts is kept: leave as soon as you start. `stop_and_wait` stops the engine and returns once it
is stopped, the main thread serving nothing meanwhile: call it only from the callback of exit of
a loop that never returns, after you closed what you hold on the main thread. Never touch the
main thread from your preparation: make your windows inside the loop.

One loop passes the door per engine: a second `give` is refused with
`module.main_thread_given`, and a `give` once the engine stops with `module.main_thread_gone`.
No door means the conductor kept the main thread (no window profile, or `window` off at the
start): your module cannot run its loop in this process.

A program that keeps its own loop serves the engine turn by turn, instead of `run`: take the engine
of the main thread (`Engine::given_to_main`), call `MainThreadEngine::begin` with what wakes your
loop, look at `take_loop` at each turn, and serve the loop it gives (`ServedPump` for the module
`window`). Tell the end of that loop by `loop_left`; once `over` says the engine ended,
`finish_run` gives its report without waiting. Another engine may then take its place. The editor
opens another project this way. A game keeps `Engine::run`.

## Working in the background

A calculation that takes long and owns its data — the compilation of a plan of the images,
the building of a batch of meshes, the decoding of a file received — does not belong at the
service point, where it would delay the next image. Post it as a work of the background:

```rust
use t3dd_module::{BackgroundContext, BackgroundStep, BackgroundWork, JobPriority, JobTraits};

struct Compile {
    input: Vec<u32>,
    output: Option<u64>,
}

impl BackgroundWork for Compile {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        self.output = Some(self.input.iter().map(|value| u64::from(*value)).sum());
        BackgroundStep::Done
    }
}

let traits = JobTraits {
    priority: JobPriority::Normal,
    blocking: false,
    indivisible: true,
};
let ticket = opener.spawn_background(Box::new(Compile { input, output: None }), traits)?;
```

The engine plays it on its workers, never during the work of an image on a worker of the image,
and never in the service point. When it ends, the module is asked for its service — even when
the engine rests — and `background_done` receives it at the next service point, before `serve`:

```rust
fn background_done(&mut self, done: BackgroundDone, ctx: &mut ServiceContext<'_>) {
    if let BackgroundEnd::Finished(work) = done.end {
        let work: Box<dyn core::any::Any> = work;
        if let Ok(compiled) = work.downcast::<Compile>() {
            self.plan = compiled.output;
        }
    }
}
```

The work is its own result: you take it back in its type, without a copy.

- **What a work receives.** Only what you gave it, and its context: `is_cancelled`,
  `should_yield`, `publish_progress` and `scratch`. Never the world, the settings, the state of
  your module, nor its opener or outbox. A work must be `Sync`, so the compiler refuses one that
  holds the opener or the outbox. Give it a copy of its input, or a value frozen and shared to
  read by an `Arc`; never the running state of your module behind a lock. It may hold a
  `ServiceRequester`.
- **A work in steps or in one piece.** A work that gives way returns `Continue` when
  `should_yield` says so, and goes on at its next step from where it stopped. A calculation that
  cannot be cut is declared `indivisible`: it does everything in one step, and the engine plays
  it only on its workers of service, never on a worker of the image. When the engine runs
  without workers of service (`task.service_workers = 0`), the thread of the conductor plays
  it, between two runs of the image only. If the runs overlap without a gap, the step can wait
  without end: `module.background.list` shows it `queued`, its age growing. A step already
  begun when a run opens can delay the next image until it ends.
- **Priority.** `Interactive` when a person waits for its end, `Normal` otherwise, `Background`
  for a work that may pause when the machine saves energy or heats. `blocking` for a work that
  reads or writes files.
- **How it ends.** `Finished(work)`: it answered `Done`. `Cancelled(work)`: you cancelled it
  (`cancel_background(ticket)`), or `module.background.cancel` did; you get back what it holds,
  possibly half done, never `Finished`, even if it answered `Done` after the cancel or panicked
  after it. `Interrupted`: a step panicked, or the engine let it go as it stopped; the work is
  dropped.
- **Cancelling only what has not begun.** `cancel_background_idle(ticket)` cancels a work only
  while no step of it has run: it answers `true`, the work never steps, and its end comes back
  `Cancelled` with exactly what you gave it. Once a step has begun it answers `false` and the
  work goes on to its end; use it when the result of a work that already began is still worth
  having, and `cancel_background` when it is not.
- **Reading a ticket.** `ticket.case()` and `ticket.sequence()` are the two numbers
  `module.background.list` shows and `module.background.cancel` takes: say them in your own
  status, and a person can find the work in the list and cancel it.
- **Everything else happens in `background_done`.** Post the next work, open, publish a fact:
  at the service point, with the opener your running state keeps.
- **The end of a life.** When your module stops, panics or is switched off, its works are
  cancelled and their ends dropped; no end of a life is ever handed to the next one. A work
  already in its step finishes it first: the stop never waits for it.
- **How many.** A module holds at most `module.background_per_module` works posted and not taken
  back yet (16 by default). Past it, `spawn_background` is refused with
  `module.background_busy` and the work is dropped: take the ends at the next service, gather
  your pieces in one work in steps, or raise the setting.

`module.background.list` lists the works of each module — or of the one named — with their
ticket, name, priority, age, state (`queued`, `running`, `paused`, or `ended` while the end waits
for the next service point) and progress. `module.background.cancel` cancels one by its module and
its ticket (`case`, `sequence`), as the module would. `module.status` counts, for each module,
the works held and the ends not taken yet, and, for the host, the works posted, refused,
interrupted, dropped, and the ends handed one service point later because their case was busy.

## Holding the window of loading

A loading ends only when everything it must prepare is ready. The engine keeps a **window of
loading** for that: the first one opens once every module switched on runs or failed; a later one
opens with `opener.open_loading(reason, kind)` (the loading of a level) or the command
`engine.loading.open`. `kind` is `WindowKind::LoadingScreen` (no track plays) or
`WindowKind::InPlay` (a progressive loading while the game plays). One window at a time: a second
opening is refused with `engine.loading_already_open`.

A module that has work to finish before a loading ends takes a **hold**, once per life, and says
each window done when its work is:

```rust
let hold = opener.loading_hold()?;          // in its preparation or its installation
let watch = opener.loading_watch();         // to read the window, and be woken by it

// At its service point:
if let LoadingPhase::Open { epoch } = watch.phase() {
    hold.set_pending(self.left_to_prepare);  // what `engine.loading.status` shows
    if self.left_to_prepare == 0 {
        hold.done(epoch);
    }
}
```

- **When it closes.** The window closes at a service point of the engine once every module that
  holds it said it done. It never closes on a timer: past `engine.loading.warn_after_ms` (30 s
  by default), the journal says it once, naming who holds it and what each waits for, and
  `engine.loading_opened` is told again with its second word at 1. That setting is read when a
  window opens: a window keeps the delay it opened with, and a new value counts from the next
  window.
- **Who is woken.** At each opening and each closing, every module that holds the window or took
  a `loading_watch` is asked for its service: a module that waits for nothing else still sees
  the window move.
- **A module switched off** holds nothing. Dropping the hold lets it go too; you may take it
  again.

**Handing values to another module during a loading.** A **depot** carries values from modules
that post in it to the one module that takes from it, neither depending on the other. Declare it
by name (`declared.loading_depot_posts(name)`, `declared.loading_depot_takes(name)`; one taker
per depot), then:

```rust
let depot = opener.loading_depot("render.shape_pipelines")?;          // the poster
if let Err(DepotFull(value)) = depot.post(Box::new(shape)) {
    self.to_post_again.push(value);                                    // never lost
}

let intake = opener.loading_depot_intake("render.shape_pipelines")?;  // the taker
while let Some(value) = intake.take() {
    match value.downcast::<ShapePipelines>() {
        Ok(shape) => self.admit(*shape),
        Err(other) => intake.refuse_foreign(other),                    // counted, said
    }
}
```

- A post asks the service of the taker. A full depot gives the value back; the poster keeps it,
  and is asked for its service as soon as a take makes room. A depot holds
  `module.loading_depot_slots` values (256 by default), read each time its taker starts.
- `depot.taker_life()` changes each time the taker starts, is switched on or started again, and
  the poster is then asked for its service: post again every value you keep living, so that a
  taker that came late, or starts over, receives them all. A value posted at the very moment the
  life of the taker ends never reaches its next life: you are asked for your service again.
  Before a taker runs, `depot.taken()` is false and a post is given back.
- **The order of the `done`.** A taker that holds the window must say it done after each of its
  posters that holds it: a `done` said too early does not count, and the taker is asked for its
  service again when its poster says it. Depots that close a loop — a module that posts in a
  depot it takes from, or modules each posting in a depot the next one takes from — are refused
  at the start (`module.loading_depot_loop`): the window would never close. The refusal reads
  the declarations alone, so it is careful: it refuses such a loop even between modules that would
  never hold the window together.
- **The first window and a module that waits.** A module switched on at the start that waits
  blocked (a device missing) keeps the first window shut until it runs or fails. Past
  `engine.loading.warn_after_ms`, the journal names each such module once
  (`engine.loading_first_waits`).

`engine.loading.status` says the window — its number, open or closed, since when —, each module
that holds it with the last window it said done and what it waits for, and each depot with its
posters, its taker, the values waiting and the refusals counted.

## Keeping a handle out of the world

`ModuleOpener` and `FactOutbox` can move to another thread, but cannot be shared between
threads. The compiler refuses them in a resource, a component or an event, since what the
world holds is shared by the systems of a step. `ServiceRequester` and `TopicEmitter` can be
shared: the state of a module in the world holds them, for its commands.

What makes a value shareable without the compiler seeing it — a lock, a queue, a cell set
once, a variable of a thread — is checked by the conformity step of `tools/check.sh`. That
check sees a handle written on the same line as such a container, as in
`Mutex<Option<ModuleOpener>>`. It does not see a container of a type of your own that holds
the handle, as in `Mutex<State>` where `State` holds the opener: that case is left to the
review of the code. Keep a handle in the value of the module, or on one of its threads.

## A module of your game

Your game declares its own types, systems and commands through a module of its own, declared
in the manifest of the game's crate with the same table as a module of the engine, plus one
key, `definition`:

```toml
[package.metadata.t3dd.module]
name = "demo"
hosts = ["game"]
requires = ["scene"]
initial-state = { development = "on", shipped = "on" }
definition = "world_demo::MODULE"
```

- `definition` is the path, from the root of your crate, of the `static` whose type
  implements `ModuleDefinition`, written without `crate::`. It is required: a module of the
  engine always has its definition at `MODULE` at the root of its crate, the module of a game
  anywhere in it.
- `requires` names modules of the engine your game takes; the other keys mean what they mean
  for a module of the engine (`extra-domains`, `platforms`, `needs`, `provides`,
  `switch-scope`, `reloadable`). `active-by-default` and `default-only-in`, which say how a
  project takes a module of the engine, are not keys of your module: it is in every output
  of the game.
- A crate carries one module at most.

`t3dd project.module.generate` lists your module in `PRESENT` after the modules it requires,
pointed to as `&crate::world_demo::MODULE`, with its load fingerprint, in every output of the
game; it adds it to `DIRECTORY`, and the build mark counts it (`modules=demo,link,…`). Your
module is in every output, so each module it requires must be in every output too: one that
a build of the game does not link is refused with `project.module_not_taken`, the build
named (`production`, say, for a module taken only in the outputs of tests): take it with
`t3dd project.module.add`, or give it the mark `all` with `t3dd project.module.set`.

The other commands see it as any module, taken in every output:

- `t3dd project.module.check` says the same refusal;
- `t3dd project.module.check_presence` refuses a binary whose mark names a module that
  neither the game's manifest declares nor the catalogue of the engine holds — a module of
  the game taken out of its manifest, or a module the engine no longer has — and one whose
  mark does not name the module the manifest declares now; both name the manifest;
- `t3dd project.module.list` and `t3dd project.module.describe` show it; when its table is
  wrong, they still show the engine's modules and give the refusal of the manifest beside
  them;
- `t3dd project.module.suggest` reads the types it provides;
- `t3dd project.module.remove` refuses to leave a module yours requires, even with `cascade`
  (`project.module_required`): the remedy names the module your `requires` lists on the way;
- `t3dd project.module.remove` and `t3dd project.module.set` refuse to leave a build without
  a module yours requires (`project.module_not_taken`, the build named). The change written
  is judged on the list it generates; a dry run, on the builds Cargo resolves for the
  manifest as it is, with the game's dependency taken away, so that a module that still
  comes through another crate keeps them. When an option of the game also turns that
  dependency on, a dry run of `set` cannot tell its builds apart: it says so,
  `builds_judged: false`, and the change written is judged as always. `add` takes nothing
  away, and is not judged;
- `t3dd project.module.set` refuses to narrow the mark of a module yours requires;
- `add`, `remove` and `set` refuse your module's own name (`project.game_module_fixed`): change
  it in `[package.metadata.t3dd.module]`.

The table is read as the table of a module of the engine is. What it gets wrong refuses the
manifest of the game (`project.manifest_invalid`), and the refusal names the table and the
key:

- a key the table does not have, or a key of the wrong kind;
- an entry `package.metadata` or `package.metadata.t3dd` that is not a table;
- a missing `name`, `initial-state` or `definition`;
- a `definition` that is not a path of Rust, or that holds a word Rust keeps (`crate`,
  `self`, `fn`, `yield`, …);
- a requirement that is not a module of the engine.

Your module owns the domain of its commands, its name, and those of its `extra-domains`;
none may be one that someone else owns. A name that a module of the engine already has is
refused with `project.module_name_taken`. Any other domain already owned — one of the
foundation (`entity`, `world`, …), of the tool (`project`, …), of the tooling (`dev`), one
reserved for a module of the engine (`render`, `audio`, …), or one a module of the engine owns
by its name or its `extra-domains` — is refused with `project.module_domain_taken`, the key to
change named (`name` or `extra-domains`). `t3dd project.module.list` lists the modules of the
engine and their domains.

A version or a description that your manifest takes from its workspace
(`version.workspace = true`) is not read for the module.

## How the host runs your module

No program starts the host yet: the facade that does comes with a later version of the
engine; until then the host runs in the tests of the engine only. This section says what it
does once it runs.

**At the launch.** Each module present is on or off according to `module.<name>.initial_state`.
Its default comes from the key `initial-state` of the module's manifest, for the profile of
the launch: `initial-state = { development = "on", shipped = "off" }` turns a module on while
you develop and off in a shipped game; a host without a window takes the development state.
Every module must give this key: a catalogue of modules without it (format
`t3dd.modules.v1`) is refused, and `t3dd project.module.export_catalog` writes it again. The
modules on are prepared rank by rank, then installed at the first service point once the
graphs that hold their systems are in force.

**Switching on and off.** `module.enable` and `module.disable` deposit a request; the host
decides it at its next service point, with the view of every module, one request after the
other in the order they came. The command itself refuses only what does not depend on the
state: a name no module has (`module.unknown`) or that the program does not hold
(`module.absent`), a module whose switch needs the scope `admin` asked by a caller without it
(`command.permission_denied`: call from a session that holds `admin`, or switch it at the
launch, by its initial state; for now the command refuses it itself, because the engine does
not give the gate the list of those modules yet — once it does, the gate refuses it before the
command runs, dry run included), a host stopped (`module.host_stopped`), and
every place of the reserve held (`module.switches_busy`; try again once the modules switching
have finished). Everything else is decided by the host and comes with the answer:

- switched on: the module and the modules it requires that were off, in the order of the
  start, prepared in the background and installed once the graphs of the new set of modules
  are in force, so their systems play from the first step after the installation;
- switched off: the module and, with `cascade`, the modules asked on that require it, in the
  reverse order; each stops, its systems stop playing in the same lot;
- nothing to do — the module was already as asked —: `unchanged`;
- refused: `module.required` while modules asked on require it (the answer and the dry run
  name them in the reverse order of the start, the order of a switch-off; ask the
  cascade, or switch them off first), `module.blocked` when the module is asked on and waits,
  blocked (the answer gives the capability and the reason), `command.permission_denied` when
  a module the switch would change — a requirement, or a dependent taken by `cascade` — needs
  `admin` and the caller does not hold it (the request carries the scope of its caller),
  `module.switches_busy` when `module.switch_requests_per_module` switches of the same
  sense already wait on the module.

A switch undone by the next one — on then off, or off then on — leaves the module as it was:
the first is said `module.start_failed` with `module.start_cancelled`, or `module.stop_cancelled`,
and the second is answered `unchanged`, which its event says by its bit 8. Switching a module
on then off before it ever ran: the switch-off is answered `unchanged`, the module never ran,
whenever it comes — before its preparation starts, while it prepares, or once prepared and not
installed yet. `done` is only for a module that ran and stopped. Two switch-ons of a module that
is starting both end when it is installed, the second naming no module; the same for two
switch-offs of a module that runs, and two switch-offs of a module that never ran are both
`unchanged`. Every switch-on that fails — its preparation, its installation, its graphs, a
module it requires — is said by `module.start_failed`, with the number of the command that asked
it (0 at the launch) and its code; the modules that require it go off with it
(`module.requirement_failed`).

**Reading the answer.** `module.enable` and `module.disable` answer once the host has ended
their request: the switch-on once the module named is installed, the switch-off once it is
stopped — the modules it requires, or those taken by `cascade`, switch with the same
invocation and do not end the wait. The answer gives the modules switched, in order, with the
state of each read again, and the number of the invocation; a refusal or a failure is the
error, with its code and message. Past the wait the call asked, the answer is `pending`, and
names the command that gives the end (`hint_command`: `module.get_switch_outcome`, with
`hint_args`). The end is then read by `module.get_switch_outcome {invocation}`, which says
`not_applied` while the host has not
taken the request, `waiting` with the module it waits on, then the answer — `done`, `unchanged`
(nothing to do, or a switch-off of a module that never ran) or `failed`, with the code (and its
message for `module.required`, `module.blocked`, `command.permission_denied` and
`module.switches_busy`), the modules switched in order with the state of each, the modules that
require it for `module.required`, the capability and the reason for `module.blocked`, the
module that needs `admin` —, or `not_found` with the records lost once
the ring of the outcomes no longer holds it. The events that end a switch say it too:
`module.started`, `module.stopped`, `module.start_failed` (whose fifth word is the head of the
capability of a block) and `module.stop_cancelled`, each with the invocation: one event per
switch answered, so two switch-ons of a module that starts give two `module.started`, at the
same instant; to count the changes of a module, read `module.list_changes`. Any connection
that may observe reads the outcome of any invocation, of its session or another: an
invocation number is no secret, and the outcome shows nothing the `module.*` topics and the
journal do not show already. A request shows
in `module.list`, in `module.status` and in the dry run of a switch only once the host has
taken it, at its next service point: until then they show the modules as the host last
decided them. The dry run reads only those published states: a module starting or stopping may
be named by it and not by the answer, which the host decides on what each module is doing.

**The stop of the host.** The host closes its queue, applies every request already deposited,
then stops every module, in the reverse order of the start; every request waiting gets its
answer: a switch-off is done (`unchanged` for a module that never ran), a switch-on is
cancelled. A switch deposited before the host takes its queue for the last time is applied,
then answered by the stop as above (a switch-on: `module.start_failed` with
`module.start_cancelled`); one deposited
after is refused `module.host_stopped`, even a switch-off of a module that ends off anyway.
A host dropped without its stop refuses the requests deposited and the switch-ons waiting
(`module.host_stopped`); a switch-off waiting is answered `module.stopped`: `done` if the
module was running, `unchanged` if it never ran. A switch sent after the drop is refused at
once.

**The settings of the switches**, read when the host is born; a change takes effect at the
next launch:

- `module.switch_requests_per_module` (4, from 2 to 64): the switches of one sense that may
  wait on one module. The commands have twice this value per module present of places for their
  requests; the reserve keeps one more place per module apart, for the reopening of that
  module, which no command takes. A place is held from the deposit of its request to the end
  of its wait: a switch that finds every place of the commands held, by switches not answered
  yet or whose answer is not read yet, is refused `module.switches_busy`. A value that would make the reserve larger than 65 536
  places is refused when the host is born (`module.reserve_too_large`), the message giving the
  largest value admitted — or, past the modules present that even the least value admits (13 107
  at 2), saying that no value admits that many.
- `module.switch_outcomes_kept` (1 024, from 64 to 1 048 576): the records the ring of the
  outcomes keeps for `module.get_switch_outcome`; an outcome takes one record, plus one for
  each slice of 192 modules present begun (two records up to 192 modules). The ring always
  holds at least two whole outcomes.
- `module.blocked_reasons_kept` (1 024, from 16 to 65 536): the distinct reasons of a block,
  and apart the names of the capabilities that block, kept whole for the life of the process:
  at most this many of each. Past it, a new reason is not kept: the answer says so
  (`reason_kept: false`) and the reason is in the journal; a new capability name is not kept
  either: the answer gives the head of its hash and says so (`capability_kept: false`, and its
  message says it in place of the name), the journal names it. `module.status` counts both
  (`blocked_reasons_not_kept`, `blocked_capabilities_not_kept`). `reason_kept` and
  `capability_kept` are false in any answer other than `module.blocked`: that answer has
  neither a reason nor a capability, and nothing was lost.

**Following a switch.** `module.started` and `module.stopped` say each change: the place of
the module, the head of the hash of its name, the number of the command that asked it, the
instant, then a word whose low byte is the kind of the cause (0 the start of the host, 1 a
command, 2 a failure, 3 the stop of the host) and whose bit 8 says the state did not change —
a switch with nothing to do, a switch undone, a switch-on that ended before the module ran —,
then the head of the hash of the code of the change (`module.panicked`, `module.requirement_failed`,
`module.start_cancelled`, the code of a failed switch-on), 0 for none. A module that waits,
blocked, for a capability the machine does not offer is said by `module.blocked`, with the
head of the hash of the capability; the journal names it and says why; `module.unblocked`
says it is prepared again.

**What you are told at the service point.** Each time a set of your settings changes,
`settings_changed` gives the fields that changed; at your installation, every field. When a
fact you declared with `reads_fact` changes — or changed while you were being prepared —,
`facts_changed` gives the names you declared, a family by its pattern. When you asked your
service (`request_service`), `serve` is called. The service point takes a share of its lot
(`module.install_budget_fraction`): one stop, installation or service at least per lot, the
rest at the next one. The first service point is the exception: it installs every module prepared
at the start, whatever its share, so that the first step of the world runs with the systems of all
of them, and it calls the `serve` of every module that asked its service by then. A step of yours
that lasts past that share is said
(`module.service_overran`): keep long work on your threads. `module.status` counts the lots
that ran past their own end and left work to the next lot (`service_lots_late`).

**Settings that wait for one of your resources.** A setting you declare with
`takes_effect = reload(resource("pool"))` — or `reload(module)` — does not change what runs when
it is written: the new value waits until you say the resource made again with it, and
`setting.get` and `setting.pending.list` show both values meanwhile. At the service point,
`settings_waiting` gives you the setting and the value that waits (`None` once nothing waits
any more): at the lot it was written, at your installation for each value that waits, and
after a lot that came without the host. Make your resource again with it — on a copy of your
set, `SettingSetValue::write` gives you the typed value —, then call
`ModuleOpener::say_reloaded(ReloadTarget::Resource("pool"))`, from any of your threads or at
the service point: the next service lot says it to the settings, and the value runs from the
lot after; `settings_changed` then gives it as running, and `settings_waiting` says it waits no
more. `say_reloaded` refuses (`false`) a target your settings do not declare, a scene, the host,
and any target once the life of the opener ended. It takes no lock and allocates nothing. If
you say nothing, the value keeps waiting, and the old one keeps running.

**Being served again at an instant.** To be served again later without anyone asking — to say
at the end of an interval what happened during it, for one — give that instant from
`service_due`, on the clock of the engine your preparation gives (`PrepareContext::clock`):
the host reads it after each of your `serve`, and nowhere else. Once that instant has passed,
the next service lot of the main track serves you, once; the conductor sleeps until the
nearest of these instants, so nothing polls and no timer is armed. To disarm it, give `None`,
or an instant further away, at the end of a `serve`; the one that passed is already cleared
before the `serve` it causes. A due never outlives your life: a stop, a failure or the stop of
the host clears it, and a new life starts without one. It costs nothing while no module holds
one; while one is held, one reading of the clock per service lot of the main track. An instant
already passed at the end of your service is not served at once: you are served once per gap,
`module.service_min_gap_us` later (one nominal step of the main track by default, from 100 µs
to 10 s), the first time in each life is said in the journal, and `module.status` counts it in
`dues_in_past`; to be served at once, ask for your service (`request_service`).
`module.status` says each due held (`dues`: the module and its instant, in nanoseconds on the
clock of the engine).

**A switch-on that waits.** A module switched on again while a thread of its earlier life still
runs, or while an offer it takes is still held, waits without keeping the conductor awake: the
host looks at it again when the thread or the offer passes its time, and at the latest every
`module.start_wait_look_us` (one nominal step of the main track by default, from 1 ms to
1 s). Past its time, the switch-on is refused (`module.earlier_thread_alive`, `module.offer_held`).

**If your code panics** at the service point — in `install`, `settings_changed`,
`settings_waiting`, `facts_changed`, `serve`, `trim` or `stop` — only your module goes off,
after the modules that require it. Your value is dropped without `stop`; what it wrote in the
world before the panic stays there; the engine goes on. A value of yours whose drop panics as
the host drops it is caught the same way: it is counted in `module.status` (`drop_panicked`)
and written to the journal (`module.drop_panicked`).

**After your stop.** Your facts go absent. Each thread of yours still running is watched: it
may take the time your setting named by `stop_wait` gives, plus `module.thread_stop_grace_ms`;
past that, it is said once (`module.stop_left_over`, kind `thread_outlived_stop`). A module
switched on again waits, within that time, for the threads and the leases of its life before,
then fails with `module.earlier_thread_alive` or `module.offer_held`.

**Reading the host.** `module.list` gives every module of the engine: its state (absent,
off, on, starting, stopping, blocked), its domains of commands, the modules it requires, the
facts it needs and, when it is blocked, the capability it misses. A module is shown `starting`
only while it is asked on and not running yet. A module no longer asked on — its start failed,
a command or a cascade switched it off, or the host stops — is shown `stopping` until what it
was doing ends, then `off`. `module.describe` gives one
module: its state and the cause of its last change, its place and rank, what it requires and
what requires it, the systems, commands, settings, journal channels and memory accounts it
declares, and its load fingerprint. `module.list_changes` gives the changes of state and their
causes, from the history (`module.history_records` changes are kept). `module.status` gives
the generations of the set of modules wanted and in force, whether graphs are being compiled,
the last graphs refused and why, the mode of authority awaited with the track and the lots
its graphs were carried over, the lots that came without the host, the steps past their
share, the drops of your values that panicked, the threads still watched, each module
blocked with the capability it misses, and each module that holds a due of service with its
instant (`dues`).
When the scheduler refuses for good to compile the graphs of a set of modules — no worker can
ever take the compilation —, each module whose switch-on waits for those graphs fails
(`module.start_failed`, code `module.graphs_refused`), `module.status` gives the code of the
refusal with the generation refused, and the host asks for a set without those modules; it
never waits for graphs that will not come.
`task.thread.list` gives, for each thread a module opened, the module, its life and its
index. A preparation that lasts past `engine.module_prepare_warn_ms` is said in the journal;
nothing is stopped.

**What the engine says it can do.** The capabilities in force — those of the kind of host,
plus those each module installed gives, less those its installation withheld — change at each
installation and each stop: `engine.info` and `host.describe` say them, and a command that
requires one is refused at the gate while no module gives it — but a command a module allows
while it is not on (`when_module_off = allow`) is never refused for a capability that module
gives itself: the module says what its state is. The gate lets a command of a
module pass only once the module is installed, and stops it again once its stop has taken its
state out of the world. A module that waits blocked is not off: the gate refuses its commands
with `module.blocked` and what the module misses (`module.status` says it; the journal says
why), and `command.list` shows them so. A command that says the block better itself declares
`when_module_off = answers_blocked`: it reaches the module while it waits blocked, and is still
refused while the module is off. A module asked on that is starting — prepared, then
installed — is not off either: its commands are refused with `module.starting`, worth calling
again once `module.started` says it.

**Your error codes.** Declare them with `t3dd_base::error_codes!`, each with its
documentation, and give the list it makes (`declared.error_codes(&codes::LIST)`): `error.list`
gives each code with that documentation as its description, under your module. A code you
declare twice, in one list or in two, is refused at the start (`module.declared_twice`).

## What is not there yet

- The engine does not give the gate the list of the modules whose switch needs `admin` yet:
  the command itself refuses such a switch, with the same code, after the gate.
- A module cannot be reopened yet: no command asks it.
- The copies of the settings of a module switched off stay in each world until a later
  version takes them out.
- A setting that has a value per world reaches `settings_changed` with its common value, at
  the installation as at every later change, even when the world of the module has a value of
  its own. A system that must follow the value of its world takes `SettingsRead<'_, S>`: it runs
  again when that value moves, and lets its track sleep otherwise.

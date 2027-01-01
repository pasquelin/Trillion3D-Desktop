# The frame loop: steps, images, and what you can see of them

The engine plays a game in **fixed steps**. Each world — the game, a preview, the editor's
world, a test — is a **track** with a clock of its own: it plays its steps at its rate, one
after the other, and nothing in a step depends on the speed of the machine. Images are
drawn apart from the steps, at the cadence of each display, from what the steps published.
One thread, the **conductor**, only decides: it reads the time, takes back the work that
finished, launches the next steps and images on the workers, and sleeps until the next one
is due. When nothing moves, nothing runs.

This page says how fast the simulation goes and why, how its time behaves when the machine
falls behind, when it sleeps, which clocks may drive it, and how to look at it from a
terminal or an agent.

## The rate of the simulation

A track plays **120 steps per second** by default. It is the rate the latency of the engine
is measured at: an action of the player waits at most one step, 8.3 ms, before a step
applies it. At 60 steps per second it would wait up to 16.7 ms. The cost is that each step
of the game runs twice as often as at 60: a project whose steps are heavy, or that targets
small machines, may choose a lower rate; a project of fast action may choose a higher one.

A rate is a fraction, not a decimal number: `120`, `60`, but also `24000/1001` or
`60000/1001`, the rates of television, are exact. The steps of such a rate never drift
from real time, however long the game runs.

**Write delays in durations, not in steps.** A delay counted in steps lasts half as long
when the rate doubles; a delay kept in seconds of simulated time, turned into steps with
the length of a step the clock of the step gives, lasts the same at any rate. The same holds for
the blend an output stage plays when the way it shows the steps changes:
`frame.interpolation.blend_span_ms` (67 ms by default) is a duration, which
`frame.interpolation.blend_ticks`, left empty, turns into steps of the track — 8 steps at 120
steps per second, 4 at 60, 16 at 240. Write a number of steps in `blend_ticks` only to fix it
whatever the rate. Both are registered, shown and checked by every host, the one that runs the
loop included; an output stage reads them from the work that gives stages their cadence of
images onward, and until then a value written changes nothing on screen.

**Changing the rate while the game plays.** `frame.sim.rate_hz`, written for a track or for
all, waits for the next service point of each track: there its clock is reloaded, and the first
step not yet played is the first at the new rate; no time is lost or played twice. The value
runs, and `setting.get` says it, once the clock is reloaded. `frame.sim.step_mode` (`fixed` or
`variable`) takes effect at the next boundary of each track. `lockstep` runs at a fixed step: a
track that asks a variable step plays fixed steps there, and its variable step comes back when
it leaves `lockstep`. `frame.status` shows the step mode in effect (`step_mode`) beside the one
asked (`step_mode_asked`), and the journal says it with the code
`frame.variable_step_in_lockstep` when the track is born in `lockstep` and each time it enters
`lockstep`. A reread of the clock that asks the same step mode changes
nothing.

```
t3dd call setting.set --args '{"name": "frame.sim.rate_hz", "value": "60"}'
```

**The cadence of an output.** `frame.output.rate_hz` is the images per second of an output
stage, a value per stage: written without an address it holds for every stage,
`frame.output.rate_hz@output:<stage>` for one. Empty by default (`{}` in a file, `null` in
JSON): a host without a window has no output. It is a fraction like the rate of the steps,
from 1 to 4 000 images per second (the highest bound of
`frame.history.image_rate_ceiling_hz`); past the ceiling written, the history of the images of
the stage only reaches back a little less. A stage reads it in the copies of its scope at the
start of each of its images, so a change takes effect at its next image.

```
t3dd call setting.set --args '{"name": "frame.output.rate_hz", "value": "240"}'
```

The example `p1-simulation` has an output stage without a window, `main`, served by its game
module. Its project sets `frame.output.rate_hz` to 120. Left empty, there is no output: the
module keeps the stage only while a cadence holds for `main`. It adds no stage without one,
removes the stage when its cadence is emptied (for `main` alone, or for every stage), and adds
it back when a cadence is written again. After a value of `main` of its own was emptied, only
the common cadence brings the stage back: with no stage, `frame.output.rate_hz@output:main` is
refused. Each image of the stage interpolates the movers on the processor at the instant it
shows, then keeps a fingerprint of the transforms it showed, in a ring reserved when the stage
is added. Its tests compare these fingerprints.

## When the machine falls behind

A step is due at the start of its interval. When steps take longer than real time gives
them, the track **catches up**: the next lot plays several steps at once, up to
`frame.sim.max_ticks_per_job`, so that the game keeps its time. When it falls further
behind than `frame.sim.backlog_lots` lots of catching up (about 133 ms by default), the
rest of the lag is **dropped**: those steps are never played, the game slows down for an
instant instead of running in a burst, and `frame.status` counts the drops and the time
dropped. Every step that was played was played whole: dropping time never changes what a
step computes.

## Clocks

`frame.clock_mode` says how the steps of the tracks become due:

| Mode | When a step is due |
|------|--------------------|
| `realtime` | at the start of its interval in real time, at the speed of the track (`frame.time_scale`) |
| `as_fast_as_possible` | as soon as the step before it ended: for replays, tests and benches |
| `lockstep` | image by image: a whole number of steps per image (`frame.lockstep.substeps`), the next image when the last one ended. Nothing is caught up nor dropped, and an image is a function of its number alone, whatever the machine: the mode for offline rendering and for captures. It needs an output stage. |
| `external` | at the beats of an external clock: a sync card, a broadcast time code, a clock of the network, a headset, a sound device |

An external source that stops beating for `frame.clock.external_timeout_periods` beats is
**lost**: the tracks it drove go on in real time, and `frame.status` says so. When it beats
again, they follow it again.

**Changing the mode while the simulation plays.** Set `frame.clock_mode` at any time, for
example `setting.set frame.clock_mode lockstep`, or a dated line of a script. Each simulation
takes the new mode at the boundary before its next group of steps: the steps of the group under
way, `frame.sim.max_ticks_per_job` at most, end in the old mode. Nothing restarts. A
simulation that passes to `lockstep` takes its steps per image from the phase master at once,
and its first whole image comes one image later. A switch to `lockstep` while no output stage
is held is refused: the simulation keeps its mode, the journal says why
(`frame.lockstep_needs_output`), and the run goes on. The simulation takes `lockstep` when an
output stage is added. `lockstep` is then in force: a stage leaving does not change that. A
simulation added while `lockstep` is asked follows this state. With `lockstep` in force, it
starts in `lockstep`, and waits like the others while no stage is held. While the switch is
refused, it starts in the mode asked before `lockstep`, and passes to `lockstep` with the
others at the next stage. A start in `lockstep` with no stage ever kept still fails. When the
last stage leaves during `lockstep`, the simulation waits as if paused until the next one. The
journal says it once, with `frame.lockstep_needs_output`, even when the stage left before the
simulations took `lockstep`. A simulation still in `lockstep` when a switch is refused takes
the mode asked before that switch. Under a lost
external source, a switch to `external` goes on in real time until the source beats again.
`frame.status` says the mode each simulation runs (`clock_mode`).

## Sleep

A simulation whose steps change nothing falls asleep and costs nothing. In real time it
wakes at the step it would be playing awake: its game time never falls behind. As fast as
possible, no step is due at a given time, so a sleep without a deadline stops the game
clock: the simulation goes on at its next step when something wakes it. Driven by an
external source, it follows the beats as it sleeps and wakes at the beat that reaches its
step. In lockstep, the steps of each image it does not play are skipped as the image is made,
so that its step stays a function of the image number; it wakes for the image that holds its
step and plays that image's steps whole. At a variable step, it sleeps until the next image,
where an awake simulation plays its next step; a setting that wakes it between two images
applies at once, and its next step still waits for the image. While a simulation in lockstep
or at a variable step sleeps until a step its systems asked for, the output keeps making its
images for it, even an output that draws only when something changes: they are what wakes
it. The same holds awake, with the sleep on or off: at a variable step, a step asked for gets
an image at each period of the output until it comes. A time asked for gets, in real time,
the images needed to cover the wait, each step covering at most
`frame.sim.variable.max_step_ticks` nominal steps: one image when the time is reached if one
step covers the whole wait, more otherwise; under an external source, where each step lasts the
nominal step, an image at each period. In every mode, the game is the same as if it never
slept.

A track sleeps only when its last step wrote nothing and no system keeps it awake: a
system that reads the clock, for instance, is called at every step and keeps its track
awake; a system switched off (`system.disable`) or suspended after a panic never does, nor does its
deadline. A system that asks to be called back at a step (`WakeAt`) does not: the track sleeps
until the earliest step its systems asked for, its next dated setting, or the step of its
nearest game action dated for a step, and plays that step on time; a game action dated by an
instant of another time base (a sample, a time code) keeps it awake until it plays. If that system cannot run at that step because its family is off its cadence, the
track sleeps until the step its family reopens at, the first step that ends at or after the
next instant of the family's cadence, and the system is called there, as on a track that never
sleeps; a change of the track's rate while it sleeps moves that step with it. If the system
cannot run for another reason (a quota of zero, a module off), its family keeps the track
awake, and the system is called at the first step it can run. A setting changed wakes it.
A module switched on wakes it too when it has a system in the step, and so does a new graph of
steps: each system runs once as it comes in, then the track sleeps again unless one keeps it awake.
A call waiting for the track keeps it awake; an answer that waits only for room in the
outbound queue does not: while no program takes its answers, the track sleeps. Room comes
back only when the queue has a free place and its overflow is empty (the answers sent past a
full queue outside a step, which a step never passes): the answer taken that makes it so
wakes the track, its waiting answers going out at its next step. Calls that
come while its table of calls is full of such answers wait in its queue without waking it,
or giving a paused track its lot of service; they are read in their order as the answers are
taken. `command.inbound_capacity` sets how many calls the table of a track holds (and its
queue); a track takes it when its place first opens and keeps it when opened again, so a new
value applies to every track at the next start of the host. `command.undo_wait_permille` sets
the share of it the calls that wait for a long undo may take. `command.outbound_capacity` sets
how many answers the outbound queue holds.
`frame.idle.sleep` turns the sleep off; `frame.idle.verify`, for development, plays the
steps the sleep would skip and says in the journal each one that wrote, with the systems
that wrote there — a system that should have kept its track awake. Turning it off stops the
watch at once. A step the sleep would have played (after a resume, a wake, a new image at a
variable step, the first step of the image that holds the deadline in lockstep) is never said. When no system wrote, the
journal names each cause it found instead: the structure changed (an entity made or removed, a
component added or taken away), an event was ranged, or a resource of an exclusive node was
written.

`frame.idle.check` does the same on demand, on a paused track, over `ticks` steps (at
most `frame.command.idle_check_max_ticks`, 10 000 by default): it plays them as a `frame.step`
does, decides the sleep at each one as if `frame.idle.sleep` were on, and keeps the track
awake. Its answer, once the track is paused again, gives `ticks_played`, `would_sleep_from`
(the first step the sleep would have skipped, none if the track never would have slept) and
`writers`: each system that wrote in a step the sleep would have skipped, once, at its first
such step (`cause: system`), or, when no system did, the cause (`structure`, `event`,
`exclusive_resource`). An empty list means the activation declared is right. A
`frame.pause` or a `frame.resume` stops it, its answer `cut_short`. It is refused on a track
that plays (`frame.not_paused`). On a track of a group, the whole group plays the steps, as for a
`frame.step` (realigned and checked first, each track watched), and the answer says the track the
call named.

```sh
t3dd call frame.idle.check --args '{"ticks":600}'
```

## Waiting for the next step

The loop sleeps until its next deadline by the method of `frame.wait.method` (`park`,
`park_then_spin`, `helper_sleep`, `futex_deadline` under Linux and Android, or `strict_timer` under
the systems of Apple, which asks the system for a timer without its margin), spinning the last
`frame.wait.spin_margin_us` under `park_then_spin`. Changed while the game plays, both take effect
at the next boundary, when the lot of service of the main track that put them in force
comes back; a method the system does not carry is refused, said in the journal, and the wait in
force stays. Without a worker of a family (`task.frame_workers` or `task.service_workers` at
0), the loop plays that work itself, by slices of at most `frame.wait.play_slice_us`, looking for
a finished image and for a stop between two; changed in play, the slice also takes effect at the
next boundary, without making the wait again.

Under Linux and Android, the system may add a small slack to each timed sleep of a thread, to
group its wakes and save power: 50 µs for most programs. `frame.wait.timer_slack_ns` sets that
slack for the thread of the loop alone; 0, the default, keeps the system's. It is posed when
the loop starts and, changed while the game plays, at the next boundary, without making the wait
again. Elsewhere the system has no such slack: a value other than 0 is not posed, the journal
says so, and the slack in force stays the system's: a slack the system refused is never said in
force. When the loop goes away, its thread gets back the slack of its process.

## Sampling the inputs

The track of the inputs samples them at the start of each of its steps, so that an input acts on
the step that opens next. A module places its sampler (`t3dd_frame::input::BoundarySampler`) on
that track with `TrackBoundary::set_sampler`. The step calls it before any other work, and gives it
a sink: `t3dd_command::PlayActionSink`.

- `push` takes a game command (`play = input`), the source of the input, and one of four values:
  `InputPress`, `InputScalar`, `InputPlanar`, `InputMotion`.
- The action plays in the same step, under the quota of its player (`command.play.max_per_tick`).
- The release of a button always plays, even past that quota, so that no button stays held. The engine
  remembers the buttons each player holds, `command.play.held_per_player` at most. Past them, a new
  press is refused (`play.too_many_held`): release a button first.
  A source that leaves (a connection closed and not taken back within `link.greeting_timeout_ms`, a
  device ended, a source bound to another player) gives its places back: a new press takes them. A
  source that comes back keeps those it takes after.
  Push a press when the button goes down and a release when it goes up, never a press at each step
  it stays held: each press waits for its own release.
- `TrackBoundary::action_sources` binds a source to a player. A source not bound plays for the
  first local player.
- No answer goes out: `push` tells a refusal at once, and `last_sample` gives the counts of the last
  step.

A paused track samples nothing. A track without a sampler pays one test a step. The pacing marker
`InputSample` follows `SimStart` for each lot of steps that samples.

## Images the system asks for

Some images are needed although no step changed anything: a window shown again, resized,
moved to another screen or to another scale, a surface made again, a resource of the
graphics card that became ready. They all take one route, the loop's. A module receives a
handle to it when it is installed, from the board of the outputs its installation lends it
(`ServiceContext::output`, then `OutputBoard::image_requests`), and asks for an image
of one output stage (`request`) or of every stage (`request_all`), from any thread.

- The conductor looks once per cycle at whether anything was asked: when nothing is, that is
  all the route costs. It then tells each stage asked (`OutputStage::system_image_requested`)
  before it asks the stage for its image, at most once per stage and per cycle.
- The next image of that stage is drawn again (`redraw`), from the last state the steps
  published. However many requests come, and from however many sources, a stage draws at
  most one image for them between two of its images.
- A request never wakes the simulation of a sleeping track: the image shows what is
  already published.
- When the loop rests — no work out, no track awake — a request wakes it, once while
  requests are waiting. While the game plays, it wakes nothing: the next cycle, which the
  next step, a lot coming back or a stage's own cadence brings, serves it.
- An image asked for that the scheduler refuses is asked again at the next cycle: a request
  is never lost.

`frame.status` counts the cycles that found an image asked for (`system_image_requests`), the
requests that woke the loop at rest (`system_image_wakes`), and the sleeps the loop skipped
because a lot was already back or, at rest, an image was already asked for (`sleeps_skipped`).

**From a terminal or an agent.** `frame.output.request_image {output}` asks for one image of an
output stage, by its name or its number, or of every stage without `output`, by the same route.
It answers at once with the stages it asked (`outputs`, by their numbers); each draws its image at
the next cycle of the loop. A dry run says what it would ask and asks nothing. A name or a number
no stage held has gives `frame.unknown_output`.

```sh
t3dd call frame.output.request_image --args '{"output":"main"}'
t3dd call frame.output.request_image --args '{}'
```

### An image for a time of display

A video is decoded ahead of time: asking for its image when it is decoded would show it too
early. `request_at(stage, display_at)` asks for an image to be shown at `display_at`. The stage
draws it at its first due image whose time of display is not earlier than `display_at` by more
than half of its period, and only once. The stage keeps only the nearest time asked: a producer
asks for its next time only, and asks again at each image it prepares. A stage at rest serves
the time without leaving the rest, and the request wakes a loop at rest.

## Drawing only when something changed

A stage that draws on demand (`frame.output.redraw = on_demand`) draws an image only when it
has something new to show. The setting `frame.output.redraw` comes with the windows of the
presentation; until then, each stage says its own rule (see the end of this section).

- a step that changed something it shows (a record, a value of a channel, a setting of the
  render), not shown yet;
- the time it shows that has not yet reached the end of the last such step: a movement is
  always finished on screen, whatever the rate of the simulation;
- an input for its image;
- an activity held (see below);
- an image asked for, by the system or for a time of display.

A track that is awake but changes nothing draws nothing. When a due image has nothing new,
the stage rests: it is told once, a window then pauses its signal, and the loop stops counting
the stage's next image in its sleep. The first piece of news — a changed step, an input, a
request, an activity held — ends the rest. `frame.status` says, per stage, how it draws, why
its last image left (`changed_step`, `interpolating`, `input`, `activity`, `request`,
`dated_request`, `continuous`) and when, since when it rests, and who holds its activity now, each holder with its module.

**What this asks of a module.** What changes the image without publishing a step must say so,
or the image freezes:

- what changes continuously — a free camera that moves while the game is paused, a stick held,
  an effect running, an animation of the interface, a temporal accumulation of the render —
  holds an **activity** of the stage while its output moves;
- what delivers once — a layout ready, a texture or a shader made, an asset loaded, a change of
  display — **asks for one image** (`request`, `request_all`), or for an image at a time of
  display (`request_at`).

### Activities

A module receives the board of the outputs (`OutputBoard`) when it is installed
(`ServiceContext::output`; none in a host without a loop) and keeps a clone of it. For a stage
it knows, it takes its activity (`OutputBoard::output_activity(stage, generation, module)`, the
generation its lease or `add_output_stage` gave: an identifier kept past its stage never reaches
the stage that took its place) and, off the
frame, a place with the name of what holds it (`register("camera")`). The place gives a key that
belongs to the module; each `hold()` of the key keeps the stage drawing until it is dropped, even
by a panic that unwinds. The first hold out wakes a resting stage; when the last one drops, the
stage draws one last image, then rests.

- A stage has `frame.output.activity_holders_max` places (32 by default), reserved when the stage
  is added: taking and holding allocate nothing. A key dropped gives its place back, every hold
  still out with it, so stopping and starting a module never uses the places up.
- Past the bound, `register` is refused with `frame.activity_holders_full`, said once per module in
  the journal: the module keeps working, and asks for an image at each image it prepares instead.
- When a module stops, its host gives back every place it still holds
  (`ActivityReleaser::release`), even a key kept elsewhere by mistake. The hosts of the engine do
  this once the release is wired into them (the work `hote-places-de-sortie`); until then a place
  comes back when its key drops.
- `frame.output.activity.list` shows, per stage, whether it rests, why its last image left, and
  each place: its holder, its module, its holds, for how long, its generation; with the places
  refused at the bound and the clears.
- `frame.output.activity.clear {output, module, holder}` clears the holds of the place of that holder of that module, a place that stayed held
  (a task blocked) while its module runs: the place and its key stay, the holds that follow
  count. The holds cleared do not come back. Each place given back or cleared emits the event
  `frame.output_activity_released {output, holder, module, holds, cause}`, its cause
  `key_dropped`, `module_stopped`, `command` or `stage_removed` (the stage itself left).

```sh
t3dd call frame.output.activity.list --args '{}'
t3dd call frame.output.activity.clear --args '{"output":0,"module":"camera_module","holder":"camera"}'
```

`frame.output.redraw = continuous` draws an image at each due image of the stage, at each refresh,
even when nothing changes: the choice for a bench, or for effects of output a project does not
declare. Until the presentation gives each window its setting, a stage draws by a rule of
transition, `while_awake`: an image whenever a track is awake or a step waits for it.

## Outputs added and removed while running

A window opened while the game runs, a floating panel of the editor, a module that is restarted:
each adds its output stage, and removes it, without stopping the loop and without the loop
waiting for anything. A module never holds the loop: it asks through the board of the outputs
it received (`ServiceContext::output`), at its point of service or when it is installed, never
from inside an image.

1. It compiles the graph of the image of its stage with the compiler the board lends
   (`OutputBoard::graph_compiler()`, there once the loop took the board) and binds it, on its own
   thread.
2. It deposits the stage and that graph (`OutputBoard::add_stage(StageRequest { name, stage,
   graph })`) and keeps the lease it gets back (`StageLease`). The deposit never waits, never
   allocates, and wakes the loop if it rests.
3. The loop adds the stage between two of its cycles, once the lot of service of the main track
   is home, in the order of the requests. At its next point of service, the module reads its
   lease (`state()`): `Added` gives the identifier of the stage (for `request`, an activity) and
   the generation of its place; `Refused` gives the code, and nothing of the stage was kept.
4. To remove the stage, the module drops its lease. Nothing else removes it, and nothing can
   forget to: a module that stops, panics, or whose host is dropped drops its leases with it. The
   loop asks the stage for no image from then on, and removes it once its image in flight is
   home: an image is never cut, the loop never waits for it.

What a stage removed gives back: its place among the stages, the graph of its image and its
place in the scheduler, the copies of its settings, the steps that waited for it (they go on to
the stages after it), the debt of its runs of publications, and the places of activity modules
held on it (`frame.output_activity_released`, cause `stage_removed`). Its box is dropped on the
thread of the loop: the `Drop` of a stage must wait for nothing.

- **The bound.** `frame.output.stage_requests_max` (16 by default, 1 to 256) bounds the requests
  in flight: deposited, and whose answer the module has not read yet. It never bounds the stages
  alive: a lease read gives its place back at once, so a module that keeps a thousand windows
  holds none. Past the bound, `add_stage` gives the request back whole, counted; the module asks
  again at its next point of service. The host reads it at its start.
- **Places and generations.** A stage takes a place among 65 536. A place left by a stage removed
  is taken again by the next stage added (whose bound of activity is the same), its generation one
  higher: an old lease, or an activity taken on the stage before, never touches the stage that
  took the place again; an activity taken as its stage leaves takes no place. A place taken again
  starts its counts of refusals and clears at zero. A request of an image for an identifier whose
  stage changed draws at most one image more of the new stage.
- **Refusals.** A stage refused (`task.port_table_full`, `task.too_many_graphs`,
  `task.inbox_too_small`, `frame.output_places_full`, `setting.out_of_range` when the tracks in
  lockstep cannot follow the phase master it makes, `frame.scheduler_refused` for any other
  refusal of the scheduler…) leaves nothing behind: every step already done is undone, in the
  reverse order, and the stage is neither counted nor said.
- **The close.** When the loop closes, a request that still waits is refused with
  `frame.conductor_closed`, a request deposited after it comes back at once, and every stage
  leaves (`frame.output_removed`, cause `conductor_closed`). A loop dropped without its close
  refuses what waits the same way.
- **The last stage removed in lockstep.** A track in lockstep whose last stage left waits, as a
  paused track (`frame.status` says `waits_for_output` for it): it plays no step and its game
  time stays still, until a stage is added again,
  which starts its turn. Only a start with a track in lockstep and no stage ever added is
  refused (`frame.lockstep_needs_output`), at the end of any cycle while no stage was ever kept.
- **No command adds or removes a stage**, on purpose: a stage is the code of a module, which adds
  or removes it by its own action, itself a command (`window.create`, `window.destroy`,
  `module.enable`, `module.disable`, `module.reload`). A command that removed a stage under its
  module would leave it holding a dead lease.

Each stage added emits `frame.output_added {output, generation, name}` (the name by its number
of name). The name may be missing, the number then the highest word and the name empty in
`frame.status`: a name never leaves the table of names, so a loop keeps the first
`frame.output.names_limit` new names of stages (65,536 by default, read when the loop is made).
The stage works all the same; the journal says the first name not kept, `frame.status` counts them (`stage_names_not_kept`).
Each stage removed emits `frame.output_removed {output, generation, cause}`, its cause
`lease_dropped` or `conductor_closed`. `frame.status` says, per stage, the generation of its
place, whether it leaves, and its group; and for the loop, the stages added and removed, the
requests refused (given back, or answered refused), cancelled (their lease dropped before they
were applied) and in flight, with their bound.

Before the loop runs, whoever holds the conductor adds a stage directly
(`FrameConductor::add_output_stage(scheduler, name, stage, graph)`, which gives the stage and
the generation of its place), by the same steps.

### Replacing the graph of an output

A module whose image takes another form (a pass switched on, another level of rendering, its code
reloaded) replaces the graph of its stage without removing it: the stage keeps its place, its
generation, its settings, its consumers, its history and its publications. No image is black, none
is skipped, and nothing waits.

1. The module compiles the new graph with the compiler the board lends and binds it, on its own
   thread, as for a new stage.
2. It deposits it with the lease of the stage (`OutputBoard::replace_graph(&lease, graph)`), from
   any thread, never from inside an image. The deposit never waits. It keeps the names of the nodes
   there, so that the loop has nothing left to allocate.
3. The loop takes the graph when the lot of service of the main track is home, and exchanges it
   between two images of the stage. An image in flight ends with the graph before, from its first
   pass to its last. Then the loop asks one image, so that a still scene shows the new graph.
4. At its next point of service, the module reads the answer (`StageLease::graph_state()`):
   `Waiting`, the graph before still draws; `InForce`, the exchange is done; `Refused` with its
   code, the graph before stays. A final answer is read once, then the state is `Idle`.

- **The graph comes back.** `replace_graph` gives the graph back whole, counted, when the stage is
  not added yet, refused or gone, when every place is taken, when the loop closed, or when the
  lease is of another board. The module deposits it again at its next point of service, unless its
  stage left.
- **The bound.** `frame.output.graph_requests_max` (16 by default, 1 to 256) bounds the graphs in
  flight: deposited, and whose answer the module has not read yet. The host reads it at its
  start.
- **One deposit at a time.** A lease deposits one graph at a time, from any thread. Two deposits
  made at the same time with one lease have no order: none is the last.
- **Two graphs in a row.** The last one wins. The one before is let go if it is not exchanged yet
  (`frame.output_graph_superseded` when the loop met both first); if it is in force already, it may
  draw an image before the second takes its place. An image is never made of two graphs.
- **Put off.** When the scheduler still holds the place of the graph for an instant, or its list of
  retired graphs is full, the graph before goes on drawing and the loop tries again at each cycle,
  and at the latest after `frame.output.graph_retry_ms` (1 ms by default, 1 to 1,000), at rest
  too. Each time is counted (`graph_swaps_put_off`).
- **Refused.** A refusal for good (`task.inbox_too_small`…) changes nothing: the graph before stays
  in place, and the journal says why.
- **An image of the new graph fails.** The loop says it as for any image (`frame.stage_failed`) and
  keeps the new graph: the module may have given back what the graph before drew with. A module
  that kept its form before deposits it again.
- **A hidden stage** takes its new graph at once and draws nothing; it draws by the new graph when
  it is shown again.
- **A stage removed, a loop closed.** The graph that waits goes with the lease of its stage. At the
  close, it is refused with `frame.conductor_closed`.
- **Where the graph before falls.** On a worker of the service, once no worker keeps it in its
  cache, never on the loop. The exchange does not wait for the graphics card: the `Drop` of a node
  destroys no object of the card itself, it gives it to the retirement queue of the graphics layer.

Each exchange emits `frame.output_graph_replaced {output, generation, replaced, image}`: how many
times the graph of the stage was replaced, this one included, and the first image the new graph
draws. `frame.status` says, per stage, `graphs_replaced` and `graph_waiting` (a graph taken waits
for its exchange); and for the loop, `graph_requests_refused`, `graph_requests_cancelled`,
`graph_requests_in_flight`, `graph_requests_max` and `graph_swaps_put_off`. No command replaces a
graph, on purpose: a graph is the code of a module, which replaces it by its own action, itself a
command.

### Two outputs on one graphics card

A graphics card encodes and submits one image at a time. The stages that draw on one card say
the same group (`OutputStage::image_group`): the loop never has two images of one group out, and
the stages of a group take turns, the one after the last that left asked first, so that two
windows due at every image both draw, one after the other. An image the loop leads itself (the
lockstep, the beats of an external clock, an image a host asks) waits for its group the same way.

What it costs: the second output due at the same instant waits for the image of the first to
come back from the processor (its preparation, encoding and submission; not the time of the
card), at most one image of latency more for it. A card that encoded two images at once would
gain only that time, its queue serving the images one after the other anyway. `frame.status`
counts the cycles a stage waited for its group (`group_waits`). A stage of no group waits for no
other.

## What each display holds

A display never reads the world: it holds what the steps published for it. The first step of a
track publishes the whole scene, entities that will never move included; each step after it
publishes only what changed. The engine keeps every display whole whatever happens between
them:

- **A display added while the game runs** costs one complete publication of each track, sent
  at the next step of the track and kept until that display reads it: it holds the whole scene
  from its first image that reads it. A track asleep because nothing moved wakes for that one
  step, its game time unchanged, and falls asleep again; a paused track sends it at its next
  step.
- **A display that may skip steps**, the main window included, never slows the simulation down.
  Late, it joins the recent state: the track keeps the last two states of each entity for it, not
  one per step, so it does not show the positions in between. Every entity created or removed and
  every event of the channels still reaches it, once, in order. Until it draws again, each step
  that changes something publishes again what changed since its last image: the cost is the
  entities that changed in that window, each once per step. A still scene publishes nothing.
  - The memory of the states does not grow with the delay. That of the events follows their
    number, until the display counts as hidden.
  - A step that publishes again takes more lanes of the reserve (`frame.publish.reserve_ticks`),
    each at its usual size, and gives them back once read: no step allocates for a delay.
  - After steps left out, an entity is placed at its new state and does not slide into it.
  - A consumer added to or removed from a display while a display behind it is late changes
    nothing for the track: the slots read before and after the change join all the same. A
    consumer of the late display gets the latest state: within a joined slot, its key holds
    every step older than the last one it took, given as taken already; it receives the steps
    after it.
- **A display that must show every step** (a recording: `OutputStage::every_step`) receives each
  step. Too slow, it holds the track. It reads the steps before the windows, which then show them
  one of its images later.
- **A hidden display** (a window reduced, a view nobody shows) that draws no image of a step
  for `frame.output.hidden_after_ms` (500 ms by default), nor for
  `frame.output.hidden_after_periods` of its own periods (2 by default), costs nothing more:
  nothing is published again for it. A display that draws slowly is never taken for hidden while
  it draws. It does not receive the events of that time. When it shows again, it receives the whole scene at
  the next step of each track after it draws, as a display just added; a display that only had nothing to draw
  receives nothing more than the changes.
- **A paused or asleep track** has nothing more to give a late display: what waits for it is whole.
- **A world emptied of all its entities** empties every display at its next complete
  publication, a display that draws only on news included.
- **A change of the systems of a track** (a module turned on or off, a system added, a change
  of the mode of authority) goes on from the last step published: no display receives the whole
  scene again.

Nothing of this costs anything to a step where no display was added or is late.

## Slot consumers

A module that draws what the steps published — the render, later the lights, the sound or the
interface — does not read the slots itself: it inscribes a **consumer** on an output stage, and
the head of each image of that stage hands it what it needs, without waiting, without
allocating, and without copying a single record.

- **Inscribing.** The module makes its consumer (`SlotConsumer`), says once what it wants
  (`ConsumerWants`: its key — the scene it feeds —, its module, the tracks it follows, whether it
  takes the lanes of the transforms, its channels), gives it a reserve (`ConsumerReserve`, made
  for the images the graphics card holds in flight and the slots an image takes), and deposits
  it on the board of the outputs (`OutputBoard::add_consumer`), from any thread, at its point of
  service. The loop inscribes it between two cycles, once the image of the stage is home, never
  during an image; the lease it gets back (`ConsumerLease`) says `Added`, or `Refused` with a
  code. When the queue of requests is full (`frame.consumers.requests_max`, 16 by default), or
  the loop closed, the consumer comes back whole: ask again at the next point of service.
  The host reads `frame.consumers.requests_max` and `frame.channels.max` at its start.
- **What it receives.** Once per image of its stage, even when the image takes no slot (the
  instant shown and the channel presented late change at each image): the number of the image,
  the instant shown, the channel presented late, and the slots taken — for each, its track and
  its steps (the number of each step, whether it is a complete publication, which replaces the
  whole state of the track, and its real anchor), the lanes of each step (the head lane first:
  the disappearance of an index always comes before the record of its new owner) and the values
  of each channel it wants, step by step.
- **The instant shown.** The head node of the image asks it once, by `ImageInput::place_image`,
  after `apply_settings`, and hands it to `ImageInput::feed_consumers`. It is the start of the image
  less the **delay of display**, in the simulated time of the main track; its `fraction` says where
  it falls in its step, and a consumer mixes the state before that step and the state after it by
  it. The delay is measured on the steps the images take (`frame.interpolation.delay_*`), so motion
  is even at any rate of the images. An image ahead of the newest step raises the delay by a step
  divided by `frame.interpolation.starved_raise_fraction`, once per step received: a scene at rest
  does not raise it. A paused track leaves the instant past the newest step: a consumer shows the
  end of that step, and goes on from it at the resume. A new speed or a new rate of the steps
  neither holds nor hurries what is shown: an image placed before the change goes on at the pace
  the track had then. Under `as_fast_as_possible`, `lockstep` or `external`, the steps do not
  follow the real time: the image shows the end of the newest step, with no delay and a fraction
  of 1. A new `frame.interpolation.delay_window_ticks` takes effect while the game
  runs: the ring of the delays is reserved anew between two images, and the delay is kept. Before
  the first step, the instant is 0 and the fraction 1. The delay, the fraction and the case are in the history of the images (`frame.history.read`, `kind: "image"`).
  `frame.interpolation.mode` is obeyed; `follow_sim`, which needs a display that allows it, keeps
  the case before, and the journal says it once. Not in effect yet: `frame.cadence.lock` and
  `frame.cadence.lock_tolerance_ppm`, the delay being always measured.
- **Nothing is copied.** The lanes the steps wrote are handed over whole: the vector of the
  lanes of a slot is exchanged against an empty one of the reserve, three words whatever the
  number of lanes. The consumer then holds them — its **packages** — until it gives them back
  (`ConsumerReserve::release_through`, with the last image the graphics card finished): their
  lanes are emptied and kept with their room, ready for the next exchange. Until then it reads
  them again by the number of their image (`ConsumerReserve::kept`), without a copy: a consumer
  whose image was lost before its passes copied them applies them again at a later one. Given
  back, they are read no more: the answer is `None`. A slot lent for its call only is not kept.
- **A short reserve makes nothing wait.** When a reserve has no empty package (more images in
  flight than it said), the slot is lent for the call only (`TakenSlot::held` is false): the
  consumer copies what it keeps of it. It is counted, said once per image
  (`frame.consumer_reserve_short`), and the reserve grows before the next image by
  `frame.consumers.reserve_margin_images` images of packages (1 by default; one image at least,
  even at 0). It never grows past `frame.consumers.reserve_growth_max_images` images more than its
  consumer said (4 by default), the margin of its inscription cut by it too: past them, its
  slots are lent and only counted (said once, as it reaches that bound), so that what a consumer
  that never gives its packages back holds stays bounded. A slot lent is had all the same: a
  consumer of the same key after it never takes it again; it stays the slot's own, so a trim
  gives back its memory as for any slot.
- **A panic in a call.** The packages a consumer was handed at the image its call panicked never
  reach its reserve: they are thrown when the image is home, and `frame.consumer.list` counts them
  (`packages_thrown`) and the calls that panicked (`consumer_panics`). The journal says the first
  panic of a consumer, and nothing more until one of its calls returns. The report of the image
  given to its stage says it too (`ImageReport::consumer_fault`). The consumers after it are not
  called at that image: each track gives a complete publication at its next step, so that none of
  them keeps a scene without the steps of the image lost. An image that fails before its consumers
  are called does the same.
- **One taking per key.** What a key took of a slot is no longer in it for the stages after: a
  consumer of the same key on another stage of the same device receives the numbers of the steps
  (`already_taken`) and nothing else, its scene having them already. A key takes the same on
  every stage: a consumer of a key held with other lanes or other channels is refused
  (`frame.consumer_conflict`). Two different keys that would take the same lanes on a track, or
  the same channel, are refused too (`frame.consumer_conflict`, the key that holds them named in
  the journal). The reserve of a consumer is made for the channels it wants, in any order: one
  made for others is refused (`frame.channel_type_mismatch`).
- **A consumer added while the game runs** receives a complete publication of each track it
  follows at the next step of that track, as a display just added; an asleep track wakes for it.
  That publication is the first step it is given of the track, whatever was published before it: it
  never shows a part of a scene.
- **The channel presented late** (`ImageInput::late_mut`) holds, at each image, a record per
  entity the stage presents late, reserved when the stage is added
  (`frame.consumers.late_reserve`, 16 records by default). Its version moves only when a record
  changes, so that a consumer skips rewriting it otherwise. The stage fills it through a bounded
  filler: a record past its reserve is refused, lost for this image and counted; the count is
  said when the image is home (`frame.late_overflow`), and the reserve grows before the next
  image, never past 65 536 records, the highest value of `frame.consumers.late_reserve`: there,
  what overflows stays refused and counted. Nothing grows in the image.
- **Leaving.** Dropping the lease takes the consumer out between two cycles, once the image of
  its stage is home; the consumer falls on the loop's thread, waiting for nothing. The stop of a
  module, its panic and a host dropped without a stop all drop the lease. A stage removed takes
  its consumers with it.

A stage holds at most `frame.consumers.max_per_stage` consumers (8 by default), and a consumer
takes at most `frame.consumers.max_channels` channels (8 by default); past them, the inscription
is refused (`frame.consumers_full`, `frame.channels_full`).

**Channels.** A module declares each channel it publishes beside the transforms once, by the
registry of the channels (`OutputBoard::channels`, with its module name, which
`frame.channel.list` shows): a name and the type of its values give a rank. The same name and type
give the same rank again, so a module that starts again finds its channels; the same name with
another type is refused (`frame.channel_type_mismatch`); past `frame.channels.max` ranks (64 by
default), a channel is refused (`frame.channels_full`). A module names a channel by a type of its
own (`ChannelValue`) and declares it by `ChannelRegistry::declare_value`: its point of service
(for its consumer) and the systems that write it then find the same rank, whichever declares
first.

### Writing a channel

A module writes a channel from a system of the phase `publish`, through the parameter
`ChannelOut`. The steps of each track then hand what it wrote to the consumers that want the
channel, without a copy.

- **The channel is a type.** `ChannelValue` gives its name, the memory account of its lanes, the
  type of its values (plain data), and the **shape** of what a system writes in it: at most
  `MOST_PER_ROW` values for each row it walks, `PER_REMOVAL` values for each removal, and `HEAD`
  values for the head of each step (where the system says, for instance, that the step is a
  complete publication). The room is reserved on that shape: nothing grows while the system
  writes.
- **After its query.** `ChannelOut` comes after the query whose blocks the system walks: it holds
  one **case per block** of that query, reserved before the step for the rows of a block of that
  archetype. The system writes each run of rows the walk gives into the case of its block,
  `fill(view.block(), |fill| …)` (or `push(view.block(), value)` for one value); a block given in
  several runs fills one case. The cases are handed over in the order of the blocks: the values
  come in the order of the rows, whatever the number of workers.
- **The head case.** `head(|fill| …)` writes the head of the step and the removals
  (`ChannelOut::removals`, the entities destroyed or their components removed since the last
  publication). It is taken by the task that starts at the first block. The system is called once
  even when its query has no block left (a world that emptied), so that the head always goes.
- **Two families of lanes.** In each slot a channel keeps its head lanes apart from the lanes of
  its blocks: a consumer reads, for each step, `TakenSlot::channel(channel, step)`, the head lanes
  first (`head`), then the lanes of the blocks in their order (`blocks`); `values()` walks them
  all. A burst of removals never swells the lanes of the blocks.
- **Since when.** `PublishSince` says since when the system publishes: `since()` is `None` for a
  **complete publication** — every row, which the system says in its head, even when there is no
  row — and `Some(version)` for the changes after that version, which its queries already read.
  A complete publication comes at the first step, when a consumer is added, when a hidden display
  shows again, and after a gap of the structure log. A late display has the changes since its
  last image published again (`PublishFeed::rejoin`), never a complete publication.
- **Only when it can be handed.** The system runs only at a step that has a slot to hand its
  values to (and, for a track that publishes only the last step of each lot, at that step), and
  only when something it reads changed, a removal happened, or a round must be written again.
  Rounds never lost: a step that failed after the system ran is written again at the next one.
- **A value past the room.** A system that writes more than its shape loses the values past the
  room of its case: they are counted, the loss is said once per run of losses in the journal by
  the loop between two cycles, and the next step is a complete publication, in cases grown by
  what they missed. Nothing is ever approximated.
- **Rules.** `ChannelOut` and `PublishSince` are refused outside the phase `publish`, in a family,
  in a system that changes the structure, and `ChannelOut` before the query that gives its blocks;
  each refusal says what to change; no exclusive system runs in the phase `publish`, where it
  would change the world at once (`frame.structure_in_publish`). A graph without the board of the outputs
  (`StepTemplate::with_channels`), or for a world that publishes nothing, builds them at rest:
  the system never runs, and the journal says it once (`frame.channel_out_idle`).

The memory follows the world: the cases hold the rows of the query rounded to the block, the head
case the removals of a step, and the trim of the point of service gives back the room of a burst.

| Command | What it tells |
|---------|---------------|
| `frame.consumer.list` | per stage (`output` for one), each consumer: its module, its key, the track it follows (all when absent), whether it takes the lanes of the transforms, its channels (rank, name, type), the images it was fed, the steps given to it, the packages it holds and the bytes its reserve holds (counted again at the image of its stage after each listing, so that no image pays for a count nobody reads), and the images a slot was lent to it; then the requests of inscription in flight, their bound, those refused and those cancelled, the state of each lease that waits (`waiting`: its case, the stage and the generation it names, and `waiting`, `added_unread`, `refused_unread` with its code, or `cancelled`), the packages thrown because a consumer panicked in its call (`packages_thrown`) and those calls (`consumer_panics`). A stage named that does not exist gives `frame.unknown_output` |
| `frame.channel.list` | each channel of the registry: its rank, its name, the type of its values, the module that declared it, the consumers that take it, and whether none does (what its module writes is then thrown when its slot is free again); the values it received at the last step that wrote it (`values_last_step`), the values its writers lost (`values_lost`, each repaired by a complete publication), the reserves of their cases (`cases_grown`), and the times they ran again (`rounds_redone`) |

Each consumer inscribed emits `frame.consumer_added {output, consumer, generation}`; each that
leaves `frame.consumer_removed {output, consumer, generation, cause}`, its cause
`lease_dropped` (0) or `stage_removed` (1); a reserve short at an image
`frame.consumer_reserve_short {output, consumer, image}`; a channel presented late past its
reserve `frame.late_overflow {output, image, records}`.

Each costs, per image: nothing without a consumer but two reads of a length; with one, the instant
shown (a record per step received, at most 65 counters read, no allocation); per consumer, one
call; per slot taken, an exchange of three words for the lanes and one per channel wanted, and
the copy of the index of its steps (a few numbers, never a record).

## Giving memory back

A track gives memory back only at a lot of service that trims. Four things ask it: the command
`memory.trim`; a rise of the memory pressure, as the settings say; a trim of the modules that
stopped before its end, taken again at the next lot of service; and a peak of publication gone
(below), which trims what the publication keeps and nothing of the world. A trim never runs in a
step or an image. What a track keeps is trimmed on a worker, never on the thread of the loop. Only the
empty packages of the slot consumers and the lanes they share are brought down on that thread, between
two images. A background worker frees their memory too, and that of the reserve of a consumer that
leaves. When its queue is full, the loop frees it and the journal says so.

The steps of the track wait for its lot of service. That lot only sets the buffers of the publication
aside: a background worker frees them, so that no step waits for the system to take them back. The
memory of the stores and of the world, when the trim asks them, goes to that worker too, and so
does the memory the modules give up at their trim (see the modules).

- **The stores of its world.** A graph of service compiled for the world of the track
  (`ServiceTemplate::for_world`, as the graphs of the modules are) holds one node per store of
  columns, run in parallel, which give back the emptied chunks past the spare ones. They run
  only in a lot that trims: in any other lot the scheduler ends them on the spot, with no plan
  and no task, so a lot of service without a trim allocates nothing and touches no store. The
  graph of service stays bound to the world without holding it: the mode of authority of the
  world still changes while it is bound.
- **The rest of the world** (queues, lists, the log, the resources, the pages of the keyed
  stores and of the links, the index), by `World::trim_after_store_nodes`. It does not walk
  the stores of columns again when each of their nodes ended its store in the same lot: each
  store is walked once per trim. Where the nodes do not run (memory given back never returns to
  the system, a graph of service without them, or a lot that failed before every node ended its
  store), it walks the stores of columns itself and gives back what passes the memory budget.
  The batch frees none of this memory, nor that of the stores, except the end of a list cut in
  place (above half of its block): when the allocator is not mimalloc, the batch gives that end
  back in the lot. Apart from that, a background worker does, so the
  steps of the track do not wait for it. The memory goes down once that worker has run.
- **The free slots of its ring.** The lanes of a slot keep the room of the largest lot they
  held. A trim keeps `frame.pipeline.trim_keep_permille` thousandths of the need of the last lot
  of each free slot and gives the rest back (1 000 by default: a lot of the same size allocates
  nothing after the trim). Lower it to give more back for a track set aside, to 0 to give
  everything back; it takes effect at the next trim.
  - The lanes of the placements and of the display sets go through **the reserve of lanes of the
    track** (below): the need is the most records one case held at that lot, noted by the closing
    node of each step (it stays when a consumer took the lanes); the trim gives each lane, each
    spare and each case of the publication back down to the power of two above the part kept,
    and makes again at that room the lanes the slot keeps. With the default, that is the power of
    two above the need: a step that publishes a few more records than the last lot raises
    nothing. At 500, each lane keeps the power of two above half its need.
  - The lanes of the channels of the modules go through the reserve too, each channel by its own
    need: the most values its writers reserved a case for.
  - A second trim before a lot uses the slot again gives nothing more at the same share, and
    down to the lower share of what the first kept when you lowered it. A slot whose last lot
    played no step (a lot refused, or failed before its first step) has no need measured: its
    room stands for it, so the default keeps all of it, and a lower share gives back down to that
    share of its room, 0 everything. In both cases the reserve of the track comes down with what
    the slot kept. Room made ahead for a slot is never read as its need; when no free slot has a
    need, the reserve comes down to that share of its own, 0 everything.
  - Where memory given back never returns to the system (`memory.returns_to_system` false, the
    web), the slots keep their room: giving it would return nothing.
- **The reserve of lanes of the track.** The publication keeps lanes ready so that no step
  allocates when a slot holds more steps than it ever did (a backlog, steps added to a slot
  published and not yet taken): spare buffers, made at the room of the publication (the largest
  case a step wrote, rounded up to a power of two), which such a slot takes instead of making a
  lane. `frame.publish.reserve_ticks` sets how many steps of lanes it keeps beyond the one step
  each slot keeps; empty, its rule `auto`, it is the steps a slot holds at most less one
  (`frame.pipeline.max_pending_ticks` − 1), so that no backlog allocates. When a step publishes
  more than the room, it also makes the lanes of one step for every slot of the ring, so that a
  slot that was away then allocates nothing when a late image makes a step take it. Several deep
  backlogs in a row allocate nothing either:
  - The reserve holds those steps of lanes for every backlog the ring may hold at once: one without
    a stage; two when every stage shows every step (one waits, one is read); when a stage may skip
    steps, one that waits and one per stage, never more than the slots.
  - The lanes of a backlog already read go back to the reserve when the next lot of steps starts.
  - The channels the modules write have a reserve of the same kind, one per channel. After a stage
    is added, the next step makes its added lanes, once.
  - **Its memory** is about `(max_pending_ticks − 1) × backlogs + slots` times the largest step
    published since the last trim, rounded up to a power of two. For a million entities published at
    each step (64 bytes each), a 16-step index and 3 slots, that is about 2.1 GB when every stage
    shows every step or for one window alone, and 3.1 GB for a window and another stage, whose ring
    holds 4 slots at least. These figures are computed, not measured.
    Any stage may skip by default, the phase master included.
  - Nothing is taken at the start: a step that publishes more than every step before takes the
    memory for its size. Opening a scene publishes its whole world in one step, so a large scene
    takes the reserve of its whole world too, and gives it back by itself once the peak is gone.
  - Lower `frame.publish.reserve_ticks` when your worlds publish many entities: a backlog deeper
    than it then makes its lanes in the step.

  The trim brings the reserve down with the slots it trims, never in a step. The lanes the
  consumers' packages are given are counted under the memory account `frame.consumer_lanes`; those
  of the publication under `frame.publish`.
- **After a peak**, such as the opening of a scene, the memory goes back by itself. The loop watches
  the steps by windows of `frame.publish.peak_release_ms` (10 000 by default). At the end of a
  window, it compares the memory the publication keeps with what the largest step of that window
  needs:
  - When the need is at most `frame.publish.peak_release_permille` thousandths of what is kept (250
    by default), and at least `frame.publish.peak_release_min_bytes` would go back (16 MiB by
    default), one lot of service brings the reserve down to the largest step of the window.
  - Otherwise nothing is given back, and another window opens. A load that comes back within a
    window keeps its memory: no trim at its troughs, nothing made at its peaks.
  - The memory goes back between one and two windows after the peak. A track where nothing moves any
    more gives it back too: the loop wakes once, at the end of the window.
  - A slot that an image still read during the trim gives its lanes back at a later window, once the
    track writes in it again. While nothing moves, a slot an image still holds keeps its lanes.
  - No step allocates while the load stays under the room kept. When a load of the size of the
    peak comes back later, the step that brings it takes the memory again, once.
  - The three settings `frame.publish.peak_release_*` are read when a window opens: a change takes
    effect at the next window.
  - Leave `frame.publish.peak_release_ms` empty to never give it back by itself. Lower it to free
    memory sooner; raise it when your peaks come back at longer intervals.
- **The reserves of the slot consumers** are not trimmed: they live with the stage, which only
  the head of an image reaches. A reserve holds at most the packages of the images in flight its
  consumer said, plus `frame.consumers.reserve_growth_max_images` images (4 by default, the
  margin included), times the slots an image takes, each of the size of the last lots; past that
  bound its slots are lent, never held. Its packages share the lanes of one deep backlog (15 steps
  for a 16-step index, about 1 GB for a million entities published at each step): while images in
  flight hold them, the next deep slot is lent too, and nothing is allocated. These shared lanes come
  down at the point of service of the stage, after a trim of the track or when you lower
  `frame.publish.reserve_ticks`. A consumer that follows several tracks keeps the lanes the
  largest of them asks, and comes down when that one does or is removed. Its vectors
  go back to the slots at the next images, where the trim reaches them. `frame.consumer.list` shows
  the bytes each reserve holds.

The journal says, at each trim, what the stores, the world and the free slots gave back, and,
apart, the bytes the reserve of lanes gave back and those it made again at its room: the total it
says, and the progress of the lot of service, are net (given back less made again).

## Tracks opened and closed while running

A track is a world with its own clock. Besides the main track, a running engine can open more
tracks and close them, without stopping the loop:

```sh
t3dd call world.track.open
t3dd call world.track.open --args '{"rate_hz":60,"name":"preview"}'
t3dd call world.track.close --args '{"track":1}'
```

`world.track.open` takes two arguments, both optional. `rate_hz` gives the steps per second of
the track, within the bounds of `frame.sim.rate_hz`; outside them the call is refused at once
(`world.track_rate_out_of_bounds`); without it, the track takes the rate of the main track.
`name` gives the name its settings are resolved under, and that `frame.track.list` shows; a name
a living track holds is refused (`world.track_name_taken`), and so is a name new to the process
once the births gave `engine.track_names` of them (4 096 by default, `world.track_names_full`);
without it, the track has no name and the list shows `track`. It answers at once with the number
of the birth (`ticket`). The world is then prepared in the background: it gets the types and the
rules of the main world, and its graphs are compiled off the loop. The next lot of service of the main track makes the
track, paused, in the step mode of the main track. As many births may wait as
`frame.tracks.limit`; past that the call is refused (`world.track_asks_full`). The event `world.track.opened` gives the
number of the birth, the track born (or `u64::MAX` when it was refused) and, for a refusal, the
head of the hash of its code; the journal says the code in clear. A world born runs no system of
a module. When one of its settings asks for a new graph of steps (`ecs.authority.check@<track>`,
or a common value such as `ecs.spatial.depth_passes`), its graph is compiled again, as the main
world's is.

`world.track.close` answers at once with whether the removal was asked by this call. The track
plays no lot more. It is removed once its last lot and the slots an image was reading are home.
Its world is freed on a worker of the background, its settings leave the registry, and its
number is free for the next track born. Once removed, its world holds back no other setting:
a common value is said in force without waiting for it. The event `world.track.closed` gives the
track, 1 when it was removed or 0 when it was refused, and the head of the hash of the code. The
main track is never removed (`frame.main_track_removed`), and a track the loop does not hold
gives `frame.unknown_track`.

Both commands exist in every host that runs modules. They act only when that host also runs
the frame loop; otherwise they answer `command.unavailable`. A host without modules does not
have them (`command.unknown_command`).

### Two worlds at once

`entity.move` passes entities from the world of a track to that of another (see
`world-commands.md`, "Moving between worlds"). The two worlds must be at home together, so the
loop lends them to the service of the main track:

1. A lot of service finds the call and names the tracks it needs. From then on those tracks are
   **held**: no new lot of them leaves, of steps or of service.
2. As soon as the last of them is home, one lot of service of the main track leaves with their
   worlds. Only pointers move, never the content of a world.
3. When that lot comes back, each world goes home before anything else leaves, and the tracks play
   the steps they owe, as after any delay (`frame.sim.max_backlog_ticks`).

A track held loses at most the return of the other tracks held and that one lot of service. The
main track plays on during the wait, and the wait launches no lot of service. A paused track is
lent at once and stays paused; an asleep track wakes. Between two loans in a row, every track plays
the steps due, those held included. A track held also plays when its settings fill its mailbox
(`frame.settings.mailbox_slots`), and while the service of the main track waits after a failure.
While no call needs a second world, nothing is held.

`frame.status` tells the tracks waited for (`lend_wanted`), the calls served (`lend_holds`) and the
longest time a track was held (`lend_held_ns_max`).

### Two worlds of one game

A program built with the option `paired-tracks` can play one game in two worlds at once: an
**authority**, which holds the truth, and its **mirror**, the world of the main track, which the
player plays. Both play the same steps with the same actions, so they stay equal. Use it to find, on
one machine, what would part two players on a network.

Start the program so, or form the pair by a command while the main track is paused before its first
step:

```sh
my-game --set=engine.role=local_pair
t3dd call frame.pairing.create
t3dd call frame.resume
t3dd call frame.pairing.status
t3dd call frame.pairing.destroy --args '{"pair":0}'
```

| Command | What it does |
|---|---|
| `frame.pairing.create` | asks a second world of the same seed and the same settings. Answers at once with the number of the birth (`ticket`). The event `frame.pairing.created` says that the pair formed, paused, or gives the head of the hash of the code of the refusal; the journal says the refusal in clear |
| `frame.pairing.status` | reads the pairs: the two tracks, the step each plays next, the steps the mirror leads by (`advance`, at most `lead`), the actions the authority applied from it (`copied`, `late`), and the actions refused or lost on one side (`differing`) |
| `frame.pairing.destroy` | removes the world of the authority; the main track plays on alone. It cannot be undone. Nothing is lost while the two worlds are equal. The event `frame.pairing.destroyed` says the end |

**Nothing is copied from one world to the other, and no module is installed twice.** Each world makes
its resources of the simulation itself: see [Systems](../world/systems.md). A module places its other
resources in the main world only.

**To find what parts the worlds**, set `frame.pairing.compare` to true for the session. The two worlds
are then compared at each step both began. `frame.pairing.status` gives the step (`compared.tick`) and
what differs (`compared.parted`: the name, and its fingerprint in each world). With `{"equal":true}` it
also gives what they share. It walks both worlds at each step: keep it for development. Off, it costs
nothing.

A pause stops both worlds at one step. `frame.resume` compares them first, and refuses two that
differ (`frame.pairing_out_of_step`), with their names. Form the pair again then: the world of the
authority is lost.

Rules:

- The pair waits until every module of the start is on.
- Send the game actions to the main track. The authority refuses them
  (`frame.pairing_input_to_authority`).
- The two worlds have one value of each setting of the simulation, that of the authority, and one
  `frame.time_scale`, that of the mirror. A change reaches both worlds at the same step. A write
  aimed at the other world is refused (`setting.imposed_by_authority`): write the common value.
- A new `frame.sim.rate_hz` waits while the pair plays. Pause the pair, then resume it: both worlds take
  the new rate at the step they paused at.
- Do not switch a module while the pair plays: the two worlds may take the change at two steps.
- If the pair is refused at the start, the main track stays paused. Read the journal, correct, then
  call `frame.pairing.create`, or call `frame.resume` to play alone.

### Changing the most tracks while running

`frame.tracks.limit` (256 by default, from 1 to 65 535) is the most tracks that may live at
once. You can change it while the engine runs, with `setting.set` or a project file. The new
value waits a few lots of service of the main track, then runs:

1. The next lot of service of the main track reads the new value.
2. When the loop needs room for another count of lots, the lot after reserves it on a worker.
3. The loop takes the new room and the new limit, and the value is in force at the lot after.

The value is in force only once the loop holds it: `setting.get` shows the value before until
then. Nothing stops a step or an image meanwhile, and the loop allocates nothing on its own
thread for it.

A raised limit lets more tracks be born at once, and more births wait for
`world.track.open`. A lowered limit removes no track: every track that lives plays on, even past
the new limit, and `world.track.close` can still close it. No track is born until fewer tracks
live than the limit; until then a birth is refused with `frame.track_limit`. As many births may
wait as the limit in force: births that already wait stay in the queue. Births asked by calls
that follow one another are taken in their order; two calls made at the same time from two
threads have no order between them.

The scheduler can refuse the new room, when its table of ports is full. Then the limit before
stays in force, and the journal of the channel `frame` says so with a warning
(`frame.tracks.limit stays at …: the scheduler refused the port of end of … lots`). The new
value stays waiting and never runs on its own. To try once more, write the value again, the
same or another, with `setting.project.set`: the new room is asked again. A file of the project
read again unchanged asks nothing, and a limit already in force, written again, asks nothing
either.

## Swapping the game code

When the game code is swapped while the game runs, the steps stop for the time of the swap.
Two settings cap that pause, each counted in steps of the track so that it follows its
rate: `frame.reload.max_pause_steps` (30 steps, 250 ms at 120 steps per second) for the
whole pause, and `frame.reload.snapshot_max_permille` (a whole step) for the photo of the
state taken before the swap. Their sources are `user` and `session`: an author sets them
for their own work, not for the project. A swap past a cap is said in the journal, with the part
that overran, and counted in `frame.status`.

## Which thread runs the conductor

Without a window, the conductor runs on the thread that calls `Engine::run`, as a tool, a
server or a test expects. When the module `window` is in the project and on at the start, and
the profile has a window (not `headless`), the system's window loop needs the main thread: the
engine then makes the conductor on a thread of its own, `t3dd-conductor`, at the class of
`task.conductor_class`, with a stack of `engine.conductor_stack_bytes` (8 MiB by default), which takes one place of
`task.max_dedicated_threads`, and `Engine::run` gives the calling thread to the window loop. Nothing else changes for the game:
the same steps, the same images, the same commands. `task.thread.list` shows the thread.

In that case the stop of the engine happens inside `Engine::run`: when the run ends (`engine.stop`,
a window closed, a stop on a panic), the modules stop while the window loop still runs, so that the
windows close in order; then the loop leaves, and `Engine::run` returns once the conductor's thread
has ended. A stop signal of the system (`SIGTERM`, Ctrl+C…) asks the same stop as `engine.stop` (see
"Stopped by the system" in `settings-host.md`). `Engine::stop` gives the report of that stop. If the
window loop ends on its own (the system quits the program), the engine stops the same way. If it
ends on a fault, the engine stops, `Engine::run` returns that fault and the exit code says the
failure (`LoopFailed`). If it panics, the engine stops before the panic goes on. A panic of the
conductor's thread asks the loop to leave too: `Engine::run` returns `engine.conductor_panicked`,
and the exit code says the failure. The journal file is closed once the loop has left, so that what
the loop says as it leaves is written. Once the conductor has left the main thread, it stays on its
thread for the life of the process, even when `window` is switched off.

`engine.stop` always gets through, even when the queues of the commands are full: a program in
the same process that calls without ever reading its answers fills them, and every other call is
then refused `command.busy`. The stop has a place of its own on its way, which no other command
takes, and a place kept for its answer: the engine stops in order all the same. The calls made
before the stop are still served before it, even when they wait for room: a program that reads
its answers slowly only delays the stop. The stop goes ahead of them only when none of them
moves on for `command.stop_wait_max_ms` (one second by default) — a time, however many turns the
engine runs meanwhile — as it does when nobody reads the answers. Each call before the stop that
moves on starts that time again; an answer read alone does not, so a reader that only takes the
answers of other tracks, which never make room for those calls, does not hold the stop back.
Reads asked before the stop are answered before it too: each step begins at least one waiting
read, however much of its budget the writes take (its answer may then wait for room like any
other), and the stop goes ahead of the reads still waiting only when none of them is answered
for `command.stop_wait_max_ms`. The engine does not spin while the stop waits: it sleeps until
an answer is read or the time is up. Set the setting to 0 for a stop that passes at once, or
longer for a reader that may pause for a while. One stop on its way is enough: another one, asked
meanwhile, goes the way of any call (`command.busy` while the queues are full, otherwise the
answer of the stop). The stop served first answers `asked: true`, the other `asked: false`; of
two stops asked at nearly the same time, either may be the one served first. The engine stops
once. The answer of the stop waits for room in the queue of answers; the engine does not wait
for it to be read.

## Stopping by itself

For a bench, a test or a capture, the loop can stop by itself, as if it were told to stop: the
lots out come back, the calls it holds are answered. `frame.run.stop_after_ticks` stops it once
its main track has played that many steps in this run; `frame.run.stop_after_ms` stops it that
many milliseconds after the run started, even when the value comes later. Each run counts from
its own start: a loop started again plays as many steps again. Both are 0 by default: never, and
then they cost the loop nothing. They are session settings, read in the copies of the main track
at the step a new value reaches it. A host that drives the loop itself, one image at a time, is
never stopped: the image at which the run ends says so (`run_ended`), once, and the next image
starts a new run. A stop asked while the loop sleeps ends it before another cycle.

```sh
t3dd call setting.set --args '{"name": "frame.run.stop_after_ticks", "value": "1200"}'
```

## A point of service that fails

A lot of service that fails pauses its track at its fault. Its next lot of service waits, so
that a fault that comes back every time never costs a lot at each cycle: the first wait is
`frame.service.fail_retry_ms` (0 by default: a step of the track or an image, whichever is
shorter; for a track with neither, `frame.service.fail_retry_max_ms` from the first failure), doubled at each failure in a row up to `frame.service.fail_retry_max_ms` (1 s by
default). The track is never given up: it is tried again at least that often, and a lot that
serves it starts the count over. `frame.status` says the failures in a row of each track
(`service_failures`); the journal says the first, each doubling, and the track served again.

## Following events

A host that runs the frame loop numbers the events of its topics itself, as a host without a
track does (see `settings-host.md`, "Following what changes"): an event emitted in a lot of
service of a track (`setting.changed` after a write, a track born) is readable when that lot comes
back; an event emitted elsewhere — by a step, by the scheduler, by a job that tells its progress,
by a request for a confirmation — is numbered at the end of the next cycle of the loop, which
launches no lot for it. The loop is woken for it only when it would otherwise sleep longer than
`event.sort_interval_us` (a millisecond by default, the same setting in every host) and no lot
out wakes it on its return: in play, an emitter costs no cycle the loop does not make anyway, and
a read with `wait_ms` waiting for such an event is answered at the latest when the lot out comes
back, or at the nearest due of the loop; at rest, within that interval, and an emitter that never
stops costs the loop about one cycle an interval. What a task the loop plays itself emits (with
`task.service_workers` at 0) is numbered before the loop sleeps again. What was emitted between two
runs is numbered as a run starts, what the last cycle of a run emitted as the run ends, and what
the stop reads at its last look (`engine.stopped_on_panic`) before the host lets its registry go.
A cycle that emitted nothing pays a read or two for all of this.

The loop says what it sees change on its tracks at the end of a cycle, once each, after its state
is written, so that whoever hears an event reads that state in `frame.status`:

| Topic | Said when | Words |
|-------|-----------|-------|
| `frame.tick` | a track played steps in the cycle: once per cycle, never once per step | `{track, first, last}` |
| `frame.paused` | a track paused; the event carries the call that paused it (none for a pause of the host or on a fault) | `{track, at, group, members}`: the step it is paused at, its group (2⁶⁴ − 1 for none), the tracks of its group paused |
| `frame.resumed` | a paused track plays again | `{track, at}` |
| `frame.slept` | a track fell asleep | `{track, since, until}` (until 2⁶⁴ − 1: until something wakes it) |
| `frame.woke` | an asleep track woke | `{track, at}` |
| `frame.rate_changed` | the rate of a track changed | `{track, num, den, from_tick}` |
| `frame.track.role_changed` | the role of a track changed: a pair forms or ends, or the track begins or ends to predict | `{track, role, authority}`: 0 authority, 1 mirror, 2 predicting, 3 view; the track its role follows (2⁶⁴ − 1 for none) |
| `frame.stepped` | the steps of a `frame.step` ended, said before the pause they end in, for a track alone and for each track of a group | `{track, from, to, cut_short}`: the step they began at, the step after the last one they played (where the control ended them, as its answer says, even when the track played on since), 1 when a pause or a resume ended them early |
| `frame.time_dropped` | a track fell behind past what it may catch up, and its steps due beyond its backlog were dropped | `{track, ticks, ns}`: the steps dropped and the real time they stood for, since it last dropped time |
| `frame.stage_failed` | a lot failed: a node of a step, of a point of service or of an image | `{kind, place, failures}`: 0 steps, 1 service, 2 image; the track or the stage; its lots of that kind that failed so far |
| `frame.reload_overran` | a swap of the game code passed its cap | `{swaps_overran}` |
| `frame.clock_source_lost` | the external source that drives the loop is lost: its tracks run in real time | `{kind}`: 0 test, 1 genlock, 2 timecode, 3 ptp, 4 xr_runtime, 5 audio |
| `frame.clock_source_restored` | the source came back | `{kind}` |
| `frame.phase_master_fallback` | `frame.output.phase_master` names no living stage, and the loop took another; written while the game plays, the name takes effect at the next boundary of the main track, and every track follows the new master as when a stage is added | `{output}`: the stage taken (2⁶⁴ − 1 for none) |
| `frame.cadence_changed` | the case of the cadences of a stage changed, as the head node of its image said it | `{output, period_ns, case, changes}`: the stage, the period of its images (2⁶⁴ − 1 without one of its own), the case (0 locked, 1 images_per_step, 2 steps_per_image, 3 measured, 4 follow_sim), its changes so far |
| `frame.state_published` | a `frame.wait` whose condition did not hold when it began asked the loop to publish its state: said once, at the end of the next cycle, after everything that cycle wrote; never said otherwise | `{cycle}`: the count of the cycles of the loop |

Nobody listening, a topic costs the loop one atomic read when something changed; a cycle where
nothing changed costs nothing. A track or a stage seen for the first time says nothing: nothing
has changed yet.

What changed in the structure of a world (`entity.created`, `component.changed`…) is said once per
boundary: at the start of each step, after the calls of its boundary. A track that plays no step,
paused or asleep, says it at the end of its lot of service.

`frame.wait` waits for a track (`track`, the main track by default) to reach a step
(`until_tick`, or `ticks` steps from its next one at the call), to fall asleep (`until_asleep`)
or to pause (`until_paused`): exactly one of them. With `wait_ms` 0, the default, it answers at
once whether the condition holds; longer (at most `event.read_wait_max_ms`), it answers as soon
as it holds, or at the end of the wait with what it reads then. The answer is `{reached, tick,
state, lost}`: never false, `lost` says the events lost while it waited, through which a short
pause may have passed unseen. A wait takes no subscription; it counts among the waits of its
caller (`command.max_waiting_calls`). It follows two topics: its own (`frame.tick`,
`frame.slept` or `frame.paused`) and `frame.state_published`. A wait whose condition does not
hold when it begins asks the loop to publish its state, waking it if it sleeps: the next cycle
says `frame.state_published`, and the wait judges the state again then, so that a change it
might have missed while it began is seen at that cycle, never at its deadline. Nobody waiting,
this costs the loop nothing: no barrier, no event.

```sh
t3dd call frame.wait --args '{"ticks":60,"wait_ms":2000}'
```

## Pausing, stepping, resuming

Three commands stop a track, play it step by step and let it play again. Each acts at the
boundary of the next step of the track it names (the main track when none is named), so a pause
falls on the same step on every machine and in a replay.

| Command | What it does |
|---------|--------------|
| `frame.pause` | stops the track at the boundary of its next step: that step is not opened, the track has played up to the one before. Answers at once with `paused_at`, the step it stops at; on a track already paused, `unchanged` with the step it is paused at. An asleep track is woken by the call and pauses where an awake one would. |
| `frame.step` | plays `steps` steps of a paused track, then pauses it again. The steps follow the clock mode of the track: at their time in real time, one after another as fast as possible, with the images in lockstep, with the beats of an external source. The call answers once the track is paused again, with `steps_played`, `last_tick` and `cut_short`. At most `frame.command.step_max` steps (100 000 by default); a script that wants more chains its calls. |
| `frame.resume` | lets a paused track play again from the step it stopped at, its next step due at once, with no burst of the steps the pause covered. On a track that plays, `unchanged`. |

A `frame.pause` or a `frame.resume` sent while the steps of a `frame.step` play stops them: the
`frame.step` answers first, `cut_short: true` with the steps it played (`false` when the last step
asked was already planned), and the track is paused there, or plays on from where it is. A track put
in a group while it plays such steps ends them the same way, paused. A second `frame.step` while one plays is refused
`frame.control_in_progress`, worth retrying.

A track in a group (the two tracks of a pair) is controlled with its group: the call on either
track acts on both, and its answer comes once the group is where the call asked.

- `frame.pause` stops every track of the group at one common step, the first step not yet
  begun by the track furthest ahead: each other track plays up to it at its own time. The answer
  gives that step, the group, and the step of each track (`members`, `aligned`). Two pauses sent
  at once share the same step and the same answer.
- `frame.step` and `frame.resume` need the whole group paused. A group whose tracks were left at
  different steps (after a failure) is first realigned: the tracks behind play up to the step of
  the one ahead, and the answer says where each was (`realigned_from`).
- A group with a check (the fingerprints of a pair) runs it on its worlds, off the loop, before
  it plays again; refused, the group stays paused and the call answers with the error of the
  check. A `frame.pause` that comes during the check wins: the group stays paused, the pause
  answers `unchanged`, and the resume or the steps it was checked for answer
  `frame.control_superseded`.
- A track that leaves its group during a control stops at its next step, and the calls it
  received answer `frame.control_group_changed`.
- A step, or a lot of service, that fails during a control ends it: every track of the group stops
  at its next step, and the calls answer `frame.control_lot_failed`. So does a new graph of steps
  the scheduler refuses as the mode of authority of a track changes, on a track alone too. Until
  the scheduler takes a graph, the track stays paused: a `frame.step`, a `frame.resume` or a
  `frame.idle.check` sent to it, or to its group, answers `frame.control_lot_failed` at once, the
  code of the refusal in `fault`. Once a graph is in place, that of another mode of authority
  included, `frame.resume` plays the track again. A call that comes with a new graph is judged on
  that one.
- While the mode of authority of a track changes, the track plays no step until the graph of the
  new mode is in place, and `due` of `frame.track.describe` says `graph`. The calls sent to it are
  still taken, one step later at most, or two lots later at most when its lots of service
  fail, each after a wait of at most `frame.service.fail_retry_max_ms`: a `frame.resume` ends the
  steps of a `frame.step` that
  waits, and so does a `frame.pause` on a track alone. In a group, a `frame.pause` first waits for
  the track to reach the step of the others; it ends `frame.control_stalled`, the tracks paused,
  when the graph does not come.
- A control whose tracks all wait for what will not come (an image no stage draws, the beat of
  an external source that is not there, the graph of steps of a new mode of authority), on a track
  alone or on a group, ends after `frame.command.hold_stall_ms` (5 000 ms by default): the tracks
  are paused where they are, and the calls answer `frame.control_stalled`.
  A slow control never stalls: waiting for the time of a step, at any time scale, is not a
  stall.

```sh
t3dd call frame.pause
t3dd call frame.step --args '{"steps":10}'
t3dd call frame.resume
```

## Replaying the values of a step

Two values of a step depend on the machine: the quota of a family of systems (how many units
its budget holds, from the time a unit took) and the duration of a variable step (the real time
since the step before). Both are recorded in the history of the track (`frame.history.read`,
kinds `quota` and `tick`). A replay gives them back, so that the world is the same on any
machine, through the resource `ReplayedValues` of the world of the track: `StepValue`
entries, each dated at its step (`StepValue::Quota { family, quota }`, `StepValue::Duration`).
At each boundary, node 1 applies the values due in place of computing them, in the order of
their steps among the versions of the settings dated for the track; they take no room in its
dated queue, so a full queue never puts one off. A quota stays in force until another value of
its family; given late, it holds from the first step it can. A duration replaces that of the
variable step it is dated at, and only that one: it waits while its step does not play (a lot
without a step, a step a pause cuts), and a duration given after its step has played is
dropped. The clock of the track goes on from the end of that step. A track at a fixed step
ignores a duration. A quota of `None` (`StepValue::Quota` with no quota) gives the family back
to its regulator.
The list is reserved once (`ReplayedValues::with_capacity`) and never grows: `push` gives a value
back when it is full. Nothing is allocated on the thread of the loop. For now, only the tests
fill `ReplayedValues`: the replay of a record by a script, which will fill it, does not exist
yet.

**Fingerprints of the world.** `frame.fingerprint.every_ticks` (per track; 120 in development, 0
in a shipped game) keeps a fingerprint of the world every that many steps, which
`frame.history.read` gives with `kind: "fingerprint"`. A world whose settings do not hold it
takes 0: no fingerprint. An interval that asks more fingerprints than the ring holds (a shorter
one, or one that leaves 0) asks the next service of the track, which reserves the ring anew off
the steps; until then the ring reaches back less far.

## Looking at it

Every reading is a command of the domain `frame`. They answer at once, on the caller's
thread, from the state the conductor writes at each of its cycles, and never slow a step
or an image down: a cycle writes again only what it changed, and what a reading computes —
the centiles of the precision of the wait — is computed by the reading, not by the loop.

| Command | What it tells |
|---------|---------------|
| `frame.status` | every track, the main one marked `main`; with `track`, that track alone. Per track: its role (`authority`, `mirror`, `predicting`, `view`) and its group, whether it plays (`awake`, `asleep`, `paused`) and since which step, its next step and its simulated time, its rate, step mode, clock mode and speed, the limits of its catching up in effect, the time it dropped, the steps it played and slept, the sleeps its clock mode held, the slots of its ring asked (`frame.pipeline.slots`) and in effect, its lots, how many entries wait in its dated queue, the rows its steps published sheared since its birth, each shown by the nearest position, rotation and scale (`sheared_rows`), when its next step is due, and, in lockstep, whether it waits for an output stage (`waits_for_output`: none is held, it plays no step); the control that holds it (`hold`: `none`, `stepping` or `idle_checking` for a track alone, `group_stopping`, `group_stepping`, `group_checking` or `group_failing` for its group), the step it pauses or stops at under it (`hold_until`) and the answers it holds for the calls the track received (`held_answers`); for a track of a group wholly paused, whether its tracks are paused at the same step (`aligned`: not after a control that failed or stalled, or a fault; the next step or resume realigns them); the values asked of the settings of its clock that may be `auto` (`max_ticks_per_job_asked`, `max_backlog_ticks_asked`, `max_pending_ticks_asked`, `max_step_ticks_asked`, `lockstep_substeps_asked`: none is the rule `auto`), beside the values in effect; the systems that kept it awake at the end of its last lot of steps (`awake_systems`: those present that run at each step, in the order they were placed, at most 16 named) and how many there were (`awake_system_count`); its lots of service that failed in a row, its next one held back by a wait while not 0 (`service_failures`). Per output stage: its name, the generation of its place, whether it leaves (its lease dropped, it goes once its image is home), its group of images, the times its graph was replaced and whether a new one waits (`graphs_replaced`, `graph_waiting`), its images, the steps it skipped to show newer ones, the load of its last image on the processor and the graphics card; for a stage that may skip, whether it counts as hidden now (`hidden`), and, per track, its run of publications (`runs`: `open`, it holds every change; `owing`, it lost something every step of the track publishes again until it reads it; `awaiting`, a complete publication is on its way to it; `closed`, hidden, it holds nothing sure and asks the whole scene when it draws again) with the complete publications that run opened on (`complete_publications`: one when the display is added, one more each time it comes back from hidden). The conductor: its cycles and wakes, the time its last cycle took (`cycle_ns`, when `frame.history.step_times` is on), the sleeps it skipped, the lots the scheduler refused or that failed, the times a mailbox held its service back, the main track, the stage that sets the phase and whether `frame.output.phase_master` fell back to `main`, or to the first stage, beside the name that setting asks (`phase_master_asked`, which may name no stage), the precision of its wait (the 99th and 99.9th centiles of the lateness of its wakes, computed when read) and how it waits, the external source, the swaps of the game code, the lots of service of the main track that overran their budget and what the last one took, the tracks born and the births refused, the graphs of steps refused, the reloads of the clocks of the tracks put in place and refused, the cycles that found an image asked for by the system, the requests of the system that woke it at rest, the lots of service of the main track that did nothing (`service_lots_idle`: a source of lots for nothing, the first of each series said in the journal with why the lot ran), the stages added and removed, the names of stages not kept (`stage_names_not_kept`), the requests of stages refused, cancelled and in flight with their bound (`stage_requests_max`), the graphs that replace the one of a stage, likewise (`graph_requests_refused`, `graph_requests_cancelled`, `graph_requests_in_flight`, `graph_requests_max`), and their exchanges put off (`graph_swaps_put_off`), the cycles a stage waited for its group (`group_waits`), and the worlds lent to a call that needs two of them (`lend_wanted`, the tracks waited for now; `lend_holds`, the calls served; `lend_held_ns_max`, the longest time a track was held, in nanoseconds). A stage removed is no longer listed. |
| `frame.track.list` | one line per track: number, name, role, group, state, next step, rate |
| `frame.track.describe` | one track, by its name or its number: what `frame.status` says of it. The track of that exact name comes first, then the track of that number, so a track named `7` is reached by its name even when track 7 exists; the same holds for the `track` of `frame.status` |
| `frame.history.read` | the history of the steps of a track (`track`, the main track by default), after a number (`after`, by default the oldest still kept), at most `limit` records (`frame.history.read_limit`, 240 by default; at most `frame.history.read_limit_max`, 16 000 by default). Each record: its `number`, the step, the instant it was due at (in real time), the instants it began and ended (when `frame.history.step_times` is on: by default in a development build, off in a game shipped), whether it wrote the world, whether settings were applied at it, the calls applied at its boundary, its lot and its rank there, the steps slept just before it, and its duration; a step a pause cut before it was played says `cut`; on the main track, each pass of the global commands is a record of its own (`service`). The answer gives `last`, the number to read after next time, and `lost`, the records the history no longer held: read again from `last` to follow it, nothing is ever skipped in silence. The history keeps `frame.history.span_ms` of steps (16 s by default), reserved when the track is born. A new `frame.history.span_ms` or `frame.history.image_rate_ceiling_hz` waits until every ring is reserved again for it: each track at its next point of service, the rings of the images of the stages with the point of service of the main track, never on the thread of the loop; then the value is in force. A new `frame.sim.rate_hz` reserves again the ring of that track alone, at the point of service where its clock takes the rate. The limits of a read are the same for every read, of a track, of its quotas or of a stage, whether or not a main track is there; the copies of the main track say them. The numbers go on from one ring to the next: a read that spans the change reads on, and what the smaller ring no longer holds is said `lost`. With `kind: "image"`, the history of the images of a stage (`output`, by its name or its number; the stage that sets the phase by default): each image that came back, with its `number`, the number of the image, the instant it started at, the steps it took (`first_tick`, `last_tick`, `slots`; `starved` when it took none) and those the stage skipped at it, its load (`cpu_ns`, with the part the processor worked, `cpu_work_ns`, and the part it waited, `cpu_wait_ns`, when the stage says them; `gpu_ns`, `period_ns`), and, when the head node of the image said them (`ImageInput::note_shown`), the delay of display it was placed by, where its instant fell in its step (`fraction`) and the case of its cadences (`case`). The ring of a stage is reserved once when the stage is added, for `frame.history.span_ms` of images at `frame.history.image_rate_ceiling_hz` (1 000 by default), so that no change of the rate of a display grows it: at a lower rate it reaches back further. With `kind: "quota"`, the quotas of the families of a track (`track`): a record each time the quota of a family changes, at its first step and after (`tick`, the rank of the `family` in the graph of the steps, `quota`), so that the quota in force at a step is the last one written before it. Every family is written again once each `frame.history.span_ms`, so that a family whose quota never changes stays in the history; a track without a family keeps an empty history, which grows when a graph of steps with families is bound, at most 65 535 families (a record names its family in 16 bits; the journal says when more are left out). With `kind: "fingerprint"`, the fingerprints of the world of a track (`track`): the fingerprint `layout` of its world (every entity, its generation and its values) at the end of each step whose number `frame.fingerprint.every_ticks` divides (120 by default in a development build, 0 in a game shipped: none), with its step (`tick`) and in hexadecimal (`fingerprint`). Two runs of the same replay give the same fingerprints at the same steps; the first that differs says where they parted. Its ring holds the fingerprints of `frame.history.span_ms` at the interval in force when the track is born or its history reserved again; a shorter interval set later reaches back less far until then. `track` with `kind: "image"`, or `output` without it, is refused. |

From a terminal:

```sh
t3dd frame status
t3dd frame track list
t3dd call frame.track.describe --args '{"track":"0"}'
t3dd call frame.history.read --args '{"track":"0","limit":120}'
```

Every host that runs the frame loop serves the four; a host without a frame loop does not have
them, and answers `command.not_found`. Before the first cycle of the loop they answer
`command.unavailable`; a track that no number nor name names gives `frame.unknown_track`.

## Errors

| Code | What it means |
|------|---------------|
| `engine.conductor_panicked` | the conductor's thread, made when the window loop took the main thread, ended on a panic: the loop was asked to leave and the engine stopped as the panic unwound; the panic's message is on the standard error |
| `frame.unknown_track` | no track has this number or this name: `frame.track.list` lists them |
| `frame.not_paused` | `frame.step` or `frame.idle.check` on a track that plays: pause it first with `frame.pause` |
| `frame.control_in_progress` | the steps of a `frame.step` play on the track, or its boundary already applied a pause, a step or a resume: retry after `retry_after_ms`, or stop them with `frame.pause` or `frame.resume`. Its details: `track`, `retry_after_ms`, and `hold`, what holds the track (a hold word of `frame.status`, `order_at_boundary` when its boundary already applied an order, `answers_full` when it holds all the answers it can) |
| `frame.control_lot_failed` | a step, or a lot of service, failed, or the scheduler refused the graph of steps of a new mode of authority, while a `frame.step` played, or while a group stopped; or the call asks a track whose graph is still refused to play: the track is paused at its fault. Its details: `track` and `tick`, the track and the step of the fault (its message says whether a lot failed or the scheduler refused the graph), `fault`, the code of the fault (absent for a lot that ended inside a step without one), for each track of the group at its rank `member_0_track`, `member_0_paused_at`, `member_1_track`, `member_1_paused_at`, and, for a `frame.step` or a `frame.idle.check`, `steps_played` |
| `frame.control_superseded` | a `frame.pause` came while the check of a group ran: the group stays paused, and the resume or the steps it was checked for do not happen. Its details: `track`, and `superseded_by`, the call of the pause that won |
| `frame.control_group_changed` | the track left its group, or the group was undone, during the control: the track is paused at its next step |
| `frame.control_stalled` | no track of the control advanced for `frame.command.hold_stall_ms`, each waiting for an image, a beat, a place or a graph of steps that does not come: the tracks are paused where they are; show a stage, give back the source, or raise the setting. Its details: `track`, `stall_after_ms`, for each track at its rank the step it is paused at and what it waited for (`member_0_waited`: `paused`, `place`, `beat`, `image` or `graph`), and `steps_played` for a `frame.step` or a `frame.idle.check` |
| `world.track_rate_out_of_bounds` | `world.track.open` asked steps per second outside the bounds of `frame.sim.rate_hz`: `setting.describe frame.sim.rate_hz` gives them |
| `world.track_name_taken` | `world.track.open` asked a name a living track holds: said by `world.track.opened` |
| `world.track_names_full` | `world.track.open` asked a name new to the process, past `engine.track_names` of them: take a name already given, or raise the setting and start the host again; said by `world.track.opened`, and the first time by a warning of the journal |
| `world.track_asks_full` | as many births wait as `frame.tracks.limit`: ask again once `world.track.opened` said the births before |
| `frame.pairing_exists` | the main track is of a pair already: end it first with `frame.pairing.destroy` |
| `frame.pairing_needs_fresh_track` | a pair forms before the first step of the main track, paused: start the program paused, or with the role `local_pair` |
| `frame.pairing_unknown` | the track is of no pair: `frame.pairing.status` lists them |
| `frame.pairing_settings_differ` | the two tracks need one rate, a fixed step and the same bounds of game actions |
| `frame.pairing_out_of_step` | the two worlds of the pair differ: the message names what parts them; the pair stays paused |
| `frame.pairing_input_to_authority` | a game action sent to the authority of a pair: send it to its mirror, the main track |
| `frame.main_track_removed` | `world.track.close` named the main track: it carries the service of the settings and the global commands, and is never removed |
| `frame.variable_step_in_lockstep` | said in the journal, never an error of a call: a track asks a variable step in `lockstep`, which runs at a fixed step; it plays fixed steps until it leaves `lockstep` |
| `frame.main_service_missing` | a track was made the main track, but its graph of service is not the main one: the main track carries the service of the settings, so it needs that graph |
| `frame.returns_full` | the first node of a step found the list of the settings it gives back full: a fault of the loop, never a version of the settings put off; the track pauses |
| `frame.node_input_not_lot` | a node of a step received something that is not the work of a track: a fault of the loop; the track pauses |
| `frame.activity_holders_full` | every place of activity of the stage is taken: the module draws by its requests; `frame.output.activity.list` shows who holds them |
| `frame.activity_modules_full` | the board of the outputs counts no more module: the activity of a module it never saw is refused |
| `frame.unknown_activity_holder` | no place of the stage has this holder of this module (or the place was given back and taken again since): `frame.output.activity.list` names each module and holder |
| `frame.activity_holder_taken` | the module already holds a place of the stage under this holder: a place is named by its module and its holder, once |
| `frame.unknown_output` | no output stage has this name or this number, or the stage of an activity left (its place may be held by another stage since); `frame.consumer.list` gives it for a stage named that does not exist, and an inscription for a stage gone |
| `frame.scheduler_refused` | the scheduler refused what the loop asked: a slot of graph, the installation of a graph, the port, a thread, at its start or when a track or a stage was added; the code of the scheduler is in the message |
| `frame.output_places_full` | every one of the 65 536 places of an output stage is held: the stage asked is refused, nothing of it kept |
| `frame.conductor_closed` | the loop closed: the stage asked, or the graph that waited to replace the one of a stage, is refused, and every stage it held left |
| `frame.output_graph_superseded` | the graph a module deposited for its stage gave way, before its exchange, to one deposited after it: the last one draws |
| `frame.board_of_another_wait` | the board of the outputs given to the loop was made with the wake of another wait: its requests would never wake the loop |
| `frame.board_served` | the board of the outputs given to the loop was served by another loop already: a board serves one loop, its requests closed with it; make one board per loop |
| `frame.consumer_conflict` | a consumer of another key already takes the same lanes on a track the consumer follows, or the same channel; or a consumer of its own key takes other lanes or other channels (a key takes the same on every stage): the inscription is refused, and the journal names the key. A consumer whose lease dropped holds nothing any more |
| `frame.consumers_full` | the stage holds `frame.consumers.max_per_stage` consumers already, every place of a consumer is held, or the reserve is made for more slots an image takes than `frame.tracks.limit` or more images in flight than a reserve holds (64): the inscription is refused |
| `frame.channels_full` | every rank of the registry of the channels is taken (`frame.channels.max`), or a consumer wants more channels than `frame.consumers.max_channels`, or a channel its reserve was not made for |
| `frame.channel_type_mismatch` | a channel declared again under its name with another type, or the lanes a consumer gives for a channel not of the type it is declared with, or a reserve made for other channels than the consumer wants (the order does not count) |
| `frame.structure_in_publish` | a system of the phase `publish` is exclusive, and would change the world at once under the systems of publication: the graph of the step is refused at its assembly; declare the system in `simulate` or `react`, or give it a deferred writer (its deferred changes wait for the next point of application) |

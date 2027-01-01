# The scheduler: workers, graphs, and what you can see of them

The engine runs all its processor work on one scheduler. It reads the machine at start —
how many cores the process may use, of which kinds, in which caches — and from that picks
how many threads work on the images of the game (the **frame** workers) and how many on
everything else (the **service** workers: loading, saving, timers, background jobs). It
follows the machine while the game runs: when the system takes cores away (a low power
mode, a container that shrinks), workers leave; when it gives them back, workers come back,
without a restart.

At start, each worker prepares its own memory before it lowers its priority, and the start
waits for the service workers to finish that, for `task.service.start_wait_ms` at most, so that
none of them asks the system for memory later, while the game runs. Past that bound, on a
machine too busy to run them, the start goes on and the journal says so once, at the level
`warn` on the channel `task`; a late worker then prepares its memory as soon as the machine
lets it run, or never if it never does. Within the same bound, the start then waits for the
waited workers to be ready, so that the first work a person waits for — the preparations of the
launch — finds one of them free, or the thread of the launch that helps. That second wait also
writes a `warn` on the channel `task` when the bound passes, and it is skipped when the wait for
the service workers already went past the bound. A waited worker counts as ready once its first
look for work ended, so that when the start returns it is free, or already playing the first
work it found. `task.worker.list` says how many waited workers came into their turns since the
start (`waited_entered`).

You rarely need to tune it. This page shows how to look at it from a terminal or an agent,
what you can change, and what the numbers mean.

## Looking at it

Every reading is a command of the domain `task`. They answer at once, on the caller's
thread, and never slow a frame down.

| Command | What it tells |
|---------|---------------|
| `task.status` | the workers of each family, asleep or searching; the counters (tasks run per band, steals, sleeps, wakes, overflows, blocking waits); the reserves in use; the background jobs paused for energy and why; the timers; the systems suspended after a panic; the threads whose class the system refuses now (`threads_class_refused`) |
| `task.topology.get` | the levels of cores, the numbers of the units the process may use (`permitted_unit_numbers`), the domains of cache, the facts the system did not give and why; the state of energy last given (low power mode, thermal level); the rule that picks the numbers of workers, its settings (`task.rule.*`), and what it gives on this machine; the speed probe, with how many probes it judged slower than its factor (on a machine that is not bridled, these are false alerts: raise `task.throttle.factor_margin`); the measure of the ratio of the levels, when it last ran, and whether it waits to run again |
| `task.worker.list` | one line per worker or attached thread: its role (`frame`, `service`, `waited`, `attached`, `main`), its state (`running`, `asleep`, `searching` for a worker awake without a task, `idle` for an attached thread awake without one, `leaving`), its class asked and read back, where it is placed, the memory of its queues, its own counters, whether a worker prepared its memory (`provisioned`); `family` keeps one family (the waited workers are of the service family); `waited_workers` counts the waited workers, `waited_entered` those that came into their turns since the start, `waited_absent` says why none runs, and `waited_growth_waits` says that fewer run than asked until the next change of `task.*` (see below) |
| `task.thread.list` | every thread the scheduler made or attached, by its place in the list, with its class; a class the system refused shows as `refused`, with why and the class it took; the waited workers show as `worker:waited` |
| `task.graph.list` | the graphs installed, by slot, and whether a run is in flight |
| `task.graph.get` | the nodes of one graph: band, what they read and write, successors, the batches run in the last run ended, the time of each node in the last run when that run was timed (`last_run_timed` says so: `task.node_timing` as the run read it at its start, while `node_timing` gives the setting now; a run that was not timed gives no time, even if the setting was turned on since; a node that did not run in a timed run has a time of 0), the cost learnt per row, the batches that overran their budget, whether the node is suspended, whether it is switched off, and its counts since its graph was compiled: `runs` (the steps it ran in), `skips` (the steps it did not: switched off, suspended, its module off, nothing to do, its bound thread gone, its task refused by every queue, its input taken, or the run failed or ended before it) and `total_ns` (its time summed over the timed runs it ran in, absent until one). `runs` and `skips` together are the steps the graph played; a reading made at the very moment a run ends may count that run's steps as skips for an instant. Each parallel node gives the work plan it last kept (blocks, rows, blocks per batch), or none. A plan is cleared when its step planned nothing and, at the end of a run, when the node ran no batch in it. Read while a run is under way, the plan may come from that run and the batches from the run before. |
| `task.lane.list`, `task.timer.list` | the ordered lanes and the timers armed |
| `task.priming.list` | the priming tasks enlisted (see below) |
| `task.probe.status` | whether the probe of allocations per task is built into this program (option `allocation-probe` of the scheduler, for a program of diagnosis), whether it counts, and the tasks it saw allocate — a task run inside another counts for itself, not for the other; it counts what a task asks of the heap on the thread that runs it, so an allocation of another thread meanwhile is never counted for the task, nor is one the task makes another thread do. The option alone counts nothing: the program must also link `allocation-counter`, which counts by thread, and give its measure to the scheduler: `t3dd_tasks::install_allocation_probe(\|work\| allocation_counter::measure(work).bytes_total)`; such a program does not install the counting allocator of `t3dd_alloc`, a program having one global allocator; until then `counting` is `false` and no task is listed. The probe names 256 tasks at most: `full` says its table is full, and `left_out` counts the runs that allocated of the tasks it could not name |
| `task.topology.simulate` | what the rule of the workers would give on another machine you describe: its levels, their cores, a quota; nothing is read nor changed |

From a terminal:

```sh
t3dd task status
t3dd task worker list --family frame
t3dd call task.graph.get --args '{"slot":"0v1"}'
```

A slot of graph is written `<index>v<generation>`, as `task.graph.list` gives it.

Three commands change the state of the session. Each takes a dry run, which says what would
change and changes nothing:

| Command | Effect |
|---------|--------|
| `task.system.resume` | runs again, from the next step, a system that was suspended after a panic, unless it is switched off; `slot` limits it to one graph. It needs the scope `admin`. |
| `task.counter.clear` | sets every counter back to zero |
| `task.topology.reread` | asks the engine to read the machine again now; the dry run reads it on the spot and says what would change. When the levels of the cores were given (`--fact cpu.levels=…`), the topology given is never read again: the call asks nothing and answers `asked: false`, and its dry run reads nothing and says why |

The scheduler also tells what changes, as topics you subscribe to with `event.subscribe`:
`task.system_suspended` and `task.system_resumed`, `task.thread.class_refused` (the system
did not give a thread the class asked; its first number is the thread's place in
`task.thread.list`, which shows why, and the class taken instead; told once per thread and per
class asked, as is its warning in the journal: a thread refused a class again, whatever was
asked between and whatever the reason, is not told twice), `task.topology.changed`,
`task.workers.changed`, `task.graph.installed`, `task.run.failed`, and, at most once per
`task.overflow_report_interval_ms` each, `task.batch_overran` (once per node and per run),
`task.step_overran` and `task.overflowed`. An event carries numbers only; the commands above
give the names. An event about a node of a graph replaced since names no node: all its
numbers but the slot are 0, its generation with them.

A class raised may be refused. On Linux, a thread does not get back, without the right
`CAP_SYS_NICE` or a limit `RLIMIT_NICE` that allows it, a priority it left: a class lowered
then raised again, or a worker made by a thread of a lower class, stays where it is. Linux
answers by keeping the thread's niceness, which the scheduler reads back lower than asked:
`task.thread.list` shows the thread `refused` with why, `taken_lower` (`not_permitted` when a
system rejects the call instead). The scheduler then goes on: the thread keeps the class it
has, `task.status` counts it (`threads_class_refused`), and the topic and a warning in the
journal tell it once for that class. The workers, the attached threads (the main thread
included, at their next call) and the thread of the timekeeper try a refused class again at a
change of `task.frame_class`, `task.service_class` or `task.waited_class`, without telling it
again; the attached threads and the timekeeper also try again when their own class
(`task.conductor_class`, `task.timekeeper_class`) changes: give the process the right, and the
next change takes it. A dedicated thread poses its class when it opens; its module may have it
pose another one later, from its own body (`DedicatedContext::pose_class`), as the threads of
presentation do when `present.thread_class` changes: the list of the threads then shows the new
class, and a refusal is said as for any other thread.

## Preparing every worker once

Some modules need each worker thread to make something once before it runs the game — a
small structure kept per thread, which would otherwise be made inside an image, the first
time the thread needs it. Such a module enlists a **priming task**, from code, when it is
turned on. Every thread that runs tasks plays it once and only once, never between two tasks
of an image: a worker already there plays it at its next rest (it is woken for that), a
worker added later plays it before its first task, an attached thread at its next wait or
pump. A thread the engine dedicates to one job (a device, a socket) is not primed: its module
prepares it itself. When the module is turned off, its enlistment goes with it.

A module enlists from two places only. Its preparation calls
`PrepareContext::enlist_priming`, and keeps the `Priming` it gets in its prepared value, then
in its running state. One of its dedicated threads calls `DedicatedContext::enlist_priming`,
at any time, and keeps the `Priming` or hands it to its module. Either way the enlistment
carries the name of the module, and dropping the `Priming` withdraws it. A dedicated thread
opened by no module may enlist too: its enlistment belongs to no module, and lasts until it is
dropped or the scheduler stops. Neither context can be kept or copied: the preparation's lives
for the call of `prepare`, the thread's for the run of its body, and the compiler refuses code
that sends one away or clones it. So no system, and no call of the module at its service
point (its installation, a change of its settings, its stop), can enlist.

`task.priming.list` shows each enlistment: its module and task, whether it is `pending`,
`played` by every worker, or `failed` (a fault or a panic: it is then withdrawn, the workers
go on, and the journal says why), how many workers played it, and its longest play.
`task.worker.list` shows the last priming each worker played and whether one waits for it;
`task.status` counts the enlistments live and pending. The topics `task.priming.played` and
`task.priming.failed` tell when an enlistment is played everywhere or fails, a fault on a
thread that plays it after it was told played included. Under a full
load of images, a frame worker that never rests may not play it for a while: the enlistment
stays `pending`, and nothing is wrong, only that worker may make its structure once, inside
an image. The table of enlistments is made at start: `task.priming.max_entries` (8 by
default) bounds them, and 0 refuses them all.

## Waiting from your code

A thread of yours that you attach to the scheduler (a tool, a test, the main thread) may
wait for a task or for a run of a graph; while it waits, it runs work. A task never waits:
inside a task, a wait — or attaching the thread — is refused at once with the error
`task.wait_inside_task`; declare a dependency, a child task or a milestone instead. A
worker thread is never attached: from code the scheduler calls on a worker outside a task
(your sink of the performance hint), attaching it is refused at once with
`task.wait_on_worker`. Neither refusal waits: the thread gets the error and goes on. The
same holds for `pump`: called from inside a task (a thread attached twice, pumping one
attachment from a task of the other), it runs nothing and answers `task.wait_inside_task` —
a task never runs other tasks inside it. Your sink of the performance hint, when an attached
thread serves it (no worker of service), is a task too: a wait it asks is refused the same
way.

A thread that waits for work of the service it posted itself — the launch waiting for its
preparations, a stop waiting for the application of a value of `task.*` — calls
`AttachedThread::pump_service` instead of `pump`. Attached as a `Participant`, it then also
takes every band of the service, the shelf of steps, the blocking shelves and the work a person
waits for (that work only when no waited worker is free, or, for the blocking part, when the
cap is full), whether workers of service exist or not: its wait never hangs on a service
worker the system keeps off the cores. A blocking task it plays takes no place of
`task.service.max_blocking` and gives none back: the cap keeps workers free, and a thread that
waits is no worker. For any other role, `pump_service` is `pump`.

To mark a boxed task of the service as work a person waits for, set `TaskTraits::waited`: while
a waited worker lives, it goes to the waited workers, and holds a place of
`task.service.max_blocking` only when it is also `blocking`; otherwise, or when their shelf is
full, it goes where `blocking` and `family` say (see "The work a person waits for").

To know whether the current thread is working for an image, call `calling_thread`: it answers
a frame worker, the conductor (a thread attached with the role `Conductor`), a task of the
frame bands running on any other thread, or another thread (dedicated threads, your own
threads, the main thread outside such a task); it only reads, on any thread, and no task
pays anything for it. A task of service the conductor plays itself, when the service has no
worker, reads as another thread, as on a worker of service; `on_conductor_thread` still tells
the conductor's thread, whatever it plays, so that a blocking wait is refused there.

Stopping or starting a scheduler from inside a task, or on one of its workers, never waits
either. A stop asked there returns at once: it writes the stop, wakes every worker and drops
what the stop drops, but waits for no worker — its report counts the workers still in place,
the calling one included — and each worker leaves at its next turn; the journal says it once
(level `info`). A start asked there returns as soon as its workers are made: the calibration
of the spinning finishes among them, and the loop of the speed probe is calibrated and the
ratio of the levels measured later, after it, at the first rest of a worker of frame
(`task.topology.get` shows the measure pending until then). Without a worker of frame, no worker
could do it later: the loop of the speed probe is calibrated at the start itself, on the thread
that asks it. The host
stops its scheduler from its own thread (`Scheduler::stop_here`), and that stop waits as
always for the tasks under way and the workers of frame, whatever other handles still live.
If the only stop so far came from a task, dropping the scheduler on a thread that may block
stops it again and waits: the workers never outlive the drop.

## Switching a system off

A system can be switched off and on again while the engine runs, without recompiling
anything: switched off, it plans nothing from its next step, exactly as a suspended one, and
the other systems run as usual. The commands `system.enable` and `system.disable` do it for a
system of a track ([Systems](../world/systems.md)); in Rust, `Scheduler::switch_system` does it
for a node.

Switching it on never resumes a system suspended after a panic, and `task.system.resume`
never switches on a system that was switched off: each has its own reason, and the system
runs again only when neither holds it. A node the engine itself poses (not one of your
systems) and a milestone cannot be switched off: the request is refused with
`task.node_not_a_system`. A skipped step costs the system nothing: its counts are read off the
steps of the graph, so `task.graph.get` shows how many steps it ran and skipped, and how much
time it took. A step counts as run only when the system really ran in it: one whose thread
left before it ran, whose task every queue refused, or that found the input of its run taken
is counted as skipped, and keeps no time for that step.

A milestone ends by its signal, never otherwise: a milestone cannot declare the presence of a
module (a milestone of a module that is off would end without its signal), and the
compilation of a graph that holds one is refused with `task.milestone_with_presence`.

## When a system panics

In a shipped game, a panic inside one of your systems does not stop the game. The system's
batch stops, the other systems of the step run as usual, and from the next step the faulty
system is **suspended**: it plans nothing, as if its module were off. `task.status` lists it
with its module and the step it failed at; the journal has the message.

Fix the cause, then call `task.system.resume` with the system's name. A system that runs in
several passes of a step is resumed whole: all its suspended passes run again from the same
step, the next one, even when the call comes in the middle of a step. The topic
`task.system_resumed` tells the subscribers, and a track that fell asleep meanwhile wakes.
A system of the engine itself (not one of yours) that panics stops the engine in order instead. With
`task.panic.capture_backtrace` (on by default), the journal also has the stack where the
panic happened, one line per record after the line of the panic: it is captured where the
panic happens and written, its names resolved, at the engine's next service point where no
image is running, never during the frame; a graph that runs in the background does not delay
it, and a graph replaced in the meantime keeps it. If an image, or another panic under way,
holds a stack back, the stack waits for the next service point: an engine at rest is not woken
for a stack, so that a task that panics again and again never keeps it awake. The stop of the
engine writes the stacks that still wait. Without the stop of an engine — a tool that runs a
scheduler of its own, a start refused — the scheduler writes them as it is dropped, and waits
for nobody: if another panic is under way at that moment, the stacks are lost, and the journal
says how many. To fail at the first panic — for a continuous integration — set
`task.panic.on_system = "stop"`.

A step of a background job that panics does not stop its worker either: the job ends in
failure and its step is never run again — its handle reads `Failed` with the code
`task.job_panicked`, even if it was cancelled, as long as its place has not run another
job since, and a job of a command answers its caller `command.internal` — and the worker
goes on with the next job. `task.panic.on_system` does not apply to the step of a job.

## When a task panics

A task of yours that panics on a worker — a task you posted, a timer, your sink of the
performance hint — does not take its worker with it. The scheduler gives back what the task
held (its place in the reserve, its place of blocking task, the timer's place in the table),
writes the panic to the journal (level `error`, with its stack when
`task.panic.capture_backtrace` is on; at most one line per worker every
`task.overflow_report_interval_ms`), and the worker goes on with its next task. Whoever waits
for that task gets `task.task_panicked`. If, before you read the outcome, a later task in the
same place of the reserve panicked too, you get `task.outcome_lost`: the task ended, but
whether it panicked is no longer known — keep the outcome in the task itself if you need it
longer. A wait that reads `Done` means the task ended; that includes a task dropped without
running, at the stop or when the thread it was bound to left. A task or a node bound to an
attached thread goes to that attachment only: once the thread left, it fails with
`task.bound_thread_gone`, even when another thread attached since took the same place.

A timer that panics stops no time: it is armed again (or its place is given back, for a timer
of one due), and the other timers keep firing. A sink of the performance hint that panics as
it opens or as it closes is never left said active: `task.status` gives the true state of the
hint, and no report goes to a sink closed or never opened; a sink you set in place of one that
panicked as it closed is not lost, and opens at a later rest. A sink that panicked as it closed
is let go: turning `task.perf_hint` on again never opens it in a state nobody knows; set a new
sink to have a session again. On an attached thread, a panic of a task it
runs comes out of the call that ran it (`pump`, `wait_task`, `wait`), for you to catch or not;
the thread stays attached and usable. An element of a lane that panics is not run again: it
is counted in `lost` (`task.lane.list`), the lane keeps its order and runs the next elements,
and the worker goes on, as for a task.

A graph replaced whose destructor panics as it is freed gives its place back too, and the other
graphs replaced are freed, by the worker or by the stop: `task.status` counts it in
`graph_retire_panics`. Keep to one such destructor per graph: Rust ends the process when a second
destructor of the same graph panics during the unwinding of the first.

Only a panic of your code is taken up. A panic of the scheduler itself, or one in a place the
scheduler cannot clean after, is not: the worker gives its place back and leaves, and the scheduler counts one worker less.
Under `task.panic.on_system = "stop"`, no panic is taken up: every worker that catches one
leaves. A graph replaced that panics as the stop frees it fails the exit too.
One freed later, by an attached thread that detaches after the stop, is only counted and written to the journal.

In both cases, when the worker that leaves was the last one of its family, a new worker takes its
place at once: the work of the family that waits still ends, such as the player's file the stop
writes or the steps of an image under way, even with `task.service_workers = 1` or
`task.frame_workers = 1`. A worker that panics before it played anything is
not replaced, so that a fault every worker meets never makes threads without end. The system may
also refuse the new thread. The family then has no worker, and its work waits. The journal says
each of these cases, the last two as errors.

With no worker in a family, a task of that family posted by another thread wakes the loop that sleeps:
the loop plays it at once, even when no lot is in flight. With `task.service_workers = 0`, a timer
another thread arms wakes it too, and it sleeps until the next timer at most.

With no worker in a family (`task.frame_workers = 0` or `task.service_workers = 0`), the loop that
plays its work catches the panic of a task in the same way, and goes on. Under
`task.panic.on_system = "stop"`, the engine then stops in order, and the player's file is written.

Each panic caught is counted, always, in `worker_panics` — `application` and `engine`
— per worker in `task.worker.list` and summed in `task.status`, and told by the topic
`task.worker_panicked` (its place, family, origin, the head of its message, and the count so
far).

When a panic stops the engine — a node of the engine's own step, a system under
`task.panic.on_system = "stop"`, or a worker that caught one under the same setting — the
engine tells `engine.stopped_on_panic` once (where it came from as its first word: 0 a node of
the engine's step, 1 a system, 2 a worker; then what panicked and where), writes it to the
journal at the level `error`, in clear (`template_node`, `system` or `worker`), and stops in
order; the program then ends in failure. A worker's panic is read by the loop of the engine,
however loaded the machine: in a program with a main track, at its next cycle where the main
track is home — at most the length of one batch of that track —; in a program without a track
(a service only), at its next batch. A program at rest is woken for it. A panic that comes while
the modules prepare, before the first cycle, is read at that cycle. A panic that comes
during the stop — a module's stop included, in a program with a main track, and one that comes
while the engine waits for its workers to leave — is read by the stop, in either kind of
program, and the program then ends in failure too. Whether a worker's panic stops the engine
is the setting in force when the worker caught it: a panic caught under
`task.panic.on_system = "suspend"` stops nothing, even once the setting becomes `"stop"`. Under
`"suspend"`, a worker's panic stops nothing and wakes nothing, so that a task that panics again
and again never keeps a program from its rest: a program at rest stays at rest, and the topic
`task.worker_panicked` tells the panic at the engine's next service point (a batch of commands,
or the scheduler's upkeep).

The scheduler tells your panics from its own by the hook of panics it installs at start. If
you set your own hook, chain the one before it (`std::panic::take_hook`, then call it from
yours): a hook that does not chain hides the panics from the scheduler, which then takes none
up — every worker that catches one leaves — and says so once in the journal.

## Is the machine slowing the game down?

Some systems slow a process down without saying so: a laptop on battery, a hot phone, a
process launched in the background. The scheduler checks it with a **speed probe**: a short
loop run by a frame worker about to sleep, never during a frame, compared with the best
time it ever took. The result is the fact `cpu.throttled`, which your settings and your game
can read, and the topics `task.throttled` and `task.unthrottled`.

`task.topology.get` shows the probe: its last ratio, its age, the factor it judges with, and
why it does not run when it does not (`clock_too_coarse` in a browser,
`level_ratio_unmeasured` when the speed between the kinds of cores is not known). On
machines whose system does not give the speed of each kind of core, the scheduler measures
it at start; you can give it yourself in the settings file of a platform,
`task.throttle.level_ratio`. The answer also lists the limits of the probe on this system:
for instance, on Apple systems, a process kept on the slow cores from its launch looks like
a healthy one.

The probe costs nothing when it is off: `task.throttle.probe = "off"`. Turned on later, it
calibrates its loop as the setting is applied, off the frame — or, while the scheduler still
calibrates its spinning at start, at the first rest of a frame worker after it. On a machine
whose levels need a measure, it also asks the measure of their ratio it never had while it was
off. Setting
`task.throttle.slowdown_factor` or `task.throttle.release_factor` to an empty value blocks
it too, and `task.topology.get` says `value_posed_empty`: no rule gives it a number back. An
empty `task.throttle.level_ratio` blocks it the same way, unless you set a slowdown factor
yourself; `task.topology.get` then shows the source of the ratio as `empty`.

## What you can change

Every value is a setting of the domain `task`, read and written with `setting.get` and
`setting.set`, or in your settings files. The ones you may want:

| Setting | Default | When to change it |
|---------|---------|-------------------|
| `task.frame_workers`, `task.service_workers` | the rule of the machine | to leave cores to another program, or to test the game on fewer cores; `auto` gives back the rule. At 0, the frame loop plays the work of that family itself, on a place of its own that never takes one of the `task.attached_participants_max` places (a second frame loop on the same scheduler finds that place taken and falls back on one of them), by slices of `frame.wait.play_slice_us`, looking for a finished image and for a stop between two; a task it plays may submit work to the graphics card, but never waits for it. In a program without a track, the loop of the engine plays the work of that family itself, by slices of `engine.service_only.lot_budget_us`, the stop included: the player's file is written |
| `task.frame_class` | `critical` | `fixed_realtime` gives the frame workers a fixed real-time priority: faster under foreign load on some machines, but the system no longer spares them for energy or heat |
| `task.service_class` | the rule of the machine; `prompt` under Windows, where a thread below the normal priority waits while other programs fill the cores, and the stop of the engine with it | the class of the service workers; a class below `task.service_class_floor` is lifted to it, and writing one answers the warning `setting.masked`, naming the floor and its value |
| `task.service_class_floor` | `economy` under macOS and the mobile systems of Apple, for every kind of host; `idle` (no floor) elsewhere | the lowest class the service workers take, whatever `task.service_class` says. On the systems of Apple, the lowest class (`idle`, the quality of service `background`) stays mostly on the efficiency cores: while the machine is busy with other programs, the work of the service workers — saving the journal, reading the cores again, the topics of the scheduler — has waited there at least 600 s, the bound of the test that saw it. So under Apple an `idle` you write for `task.service_class` is lifted to `economy`, in a tool or a server too, and the answer to the write says so; writing the floor above the class set answers `setting.outweighs`; and if you also set `task.waited_class` to `economy`, the host has no waited worker, since it would run no higher than the service workers. Lower the floor to `idle` to have `idle` back, or to measure what it saves |
| `task.spin_calibration.rest_us` | `50` | how long a thread sleeps before each wake the scheduler times at start, 0 to 1,000 µs. The cost of a wake decides how long an idle worker searches before it sleeps, and whether light tasks are worth waking another worker. `0` times two threads that answer each other at once: a shorter start, but a cost that can be far from a real wake |
| `task.waited_workers` | `1` | the waited workers (see below); `0` runs the commands a person waits for, and the work of the engine a person waits for, on the service workers, as before |
| `task.waited_class` | `standard`; `prompt` under Windows, where a thread below the normal priority waits while other programs fill the cores | the class of the waited workers; taken at the next wake of each; `prompt` gives them a higher class when a loaded machine still delays the work a person waits for. It also sets the class a dedicated thread marked `waited` is born at |
| `task.waited_job_budget_ms` | `2000` | how long a job a person waits for runs on the waited workers before its next steps go back to the service workers; raise it on a slow disk |
| `task.timekeeper_class` | `standard`; `prompt` under Windows, for the same reason | the class of the thread that keeps the time of the timers and fires them when they are due; a lower class saves energy, but the system may then fire your timers late. It has its own place: it never takes one of the `task.attached_participants_max` places of your attached threads. The thread is made once, with the first worker of service — at start when the host has one, or when you add the first one later, then with the class in force —; a change in play takes effect at its next wake |
| `task.node_timing` | on in development, off in a shipped game | times every batch and every exclusive node, for `task.graph.get`; read by each run at its start, so a change takes effect from the next run |
| `task.background.respect_energy`, `task.background.pause_at_thermal` | on, `hot` | background jobs of priority `background` pause in low power mode or when the machine is hot; the stop of the host lifts the pause |
| `task.panic.on_system` | `suspend` | `stop` to fail at the first panic of a system |
| `task.editor.class_while_playing` | `standard` | in the editor, the class of its own workers while your game runs in its own window |
| `task.service.start_wait_ms` | `100` | how long the start waits, at most, for the service workers to prepare their memory and the waited workers to be ready; raise it on a machine so busy that the journal says the start went on; `0` waits for none |
| `task.max_lane_capacity` | `1048576` | the most elements the queue of a lane may hold; raise it for a module that needs a longer queue; the lanes opened after a change take it |

A lane's queue is reserved whole when it opens, so a lane asked with more elements than
`task.max_lane_capacity`, or than the address space of the target holds, is refused with
`task.lane_too_large`, which says the most admitted, before anything is reserved. An output
ranged by block (`BlockOutput`) whose growth the target cannot give keeps its cases as they
were: its next round answers `task.output_needs_growth`, never a crash.

A setting whose default depends on the machine has a rule, not a number: `setting.get`
shows the rule and the facts it reads. The scheduler applies the same rules on the
topology it reads itself; it takes a value of yours only when you set one. A value of yours
that a combination refuses (more frame workers than the participants leave room for, say)
is not taken: the rule decides, and the refusal says why.

The full list of the settings and of the commands, with their bounds and units, is generated
from the engine's registries: see the reference of the settings and the reference of the
commands.

## The work a person waits for

A command declared `interactive` — saving a setting, reading one, a read of the graphics card
— runs its background work on a **waited worker**: a worker of the service family at
`task.waited_class` (`standard`; `prompt` under Windows), asleep while nothing is waited for, so that a save you asked
for is not held back by the low class the service workers run at to save energy (`economy`
with slower cores; under Windows they run at `prompt` too, and the waited worker then starts the
work you wait for while a long work holds them). The work of the engine a person waits for runs there
too: the preparations of the modules at the launch, while the thread of the launch helps them
itself, and in play the preparation of a module switched on, the compilation of its graphs, the
application of a value of `task.*`. A waited worker never takes work of the image,
never steals, never keeps time. Its blocking steps — a write, a read of a file — count among
the `task.service.max_blocking` blocking tasks; when that cap is reached, the step a person
waits for is the first served at the next free place. Its steps that do not block, such as the
compilation of the graphs, take no place of that cap: a write on the disk never delays them.
The two kinds are taken in turn: a long flow of steps that do not block never keeps a step that
blocks, such as the save of a setting, from a free place of the cap. When every waited worker
is busy (a long write, a wait on the graphics card), the service workers take the next such
step, at their class, as before: a step you wait for never waits longer than without the waited
worker. While one is free, a service worker never takes such a step: a low service worker could
hold it off the cores. The one exception is a brief instant: when a waited worker looks for
work and finds none, it reads as busy until it is free again, and a service worker searching at
that very moment may take a step posted then. The modules of one rank of the launch are
prepared at once by the waited workers (`task.waited_workers`) and by the thread of the launch,
which helps. A job that runs longer than `task.waited_job_budget_ms` on the waited workers goes
back to the service workers until its end, written once to the journal.

Each waited worker has a place of its own, beside the places of `task.max_participants`, reserved at start for the `task.waited_workers` of that moment: asking more in play makes none past them (`no_thread`), never one that would take the place of a frame or service worker.
None runs when the service family has no worker (`no_service_worker`), when
`task.waited_workers` is 0 (`none_asked`), when the service workers are not below
`task.waited_class` (`service_class_not_below`: a thread more would gain nothing; when they
are at `prompt`, the highest class under the threads of the image, the waited worker runs at
whatever class you gave it), when no thread could be made (`no_thread`), when the system read back a class not above that of the
service workers (`class_refused`: the worker leaves, and the change that wrote that class makes
no other when the refusal comes before it counts the workers — the journal says so, even while
other waited workers run; the next change of `task.*` applied from the start or from a thread at
`task.waited_class` or above makes a new one — unless the leaving worker still holds its place
when that change counts: it then says `no_thread`, and the change after it makes the worker,
in the editor too —, while a change that wrote no class it refused is not held back by its
refusal), or when the change
was applied from a thread whose class is below `task.waited_class`
(`waiting_for_a_higher_creator`: the next change applied from the start or from a thread high
enough makes it). A refusal of the class written by the change itself is said as
`class_refused`, even when that change was also applied from a thread too low.
`task.worker.list` says which, in `waited_absent`. The last case may leave fewer waited workers
than asked while one runs — a value of `task.*` is applied by a waited worker, which takes a
class raised in the same change only at its next wake —: `task.worker.list` then says
`waited_growth_waits`, the journal says it once — a change too low that follows a refusal says
it too —, and the next change of `task.*` applied from a
thread high enough makes them. `task.status` counts the steps and the tasks
the waited workers played (`waited_tasks_run`), the longest wait of a step of a job before it
started (`waited_start_delay_ns_max`; the tasks are not dated), and the jobs sent back past their budget
(`waited_jobs_demoted`); `task.workers.changed` carries the number of waited workers.

### A dedicated thread for a person who waits

A dedicated thread opened with `DedicatedSpec { waited: true, .. }` — the thread that opens the
graphics card, for one — is born at the highest of three classes: `task.waited_class`, the class
of its spec when one is given, and the class of the thread that makes it. That last class is
`critical` at most: such a thread is never born real-time unless a setting chose it. A maker the
engine never posed counts at the class the system reads back under Apple's systems and Android,
and as `prompt` elsewhere, the level a new thread starts at. Under Linux, a thread cannot rise
above the niceness of its maker without a right: the refusal is said and counted, and the thread
goes on at the class it has. `DedicatedThread::wait_end` waits, asleep, until the thread gave its
place back, so that a thread opened next never finds that place still counted; a body that never
ran gives its place back as it drops, and the wait ends then too.

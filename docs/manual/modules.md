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
| `prepare` | in the background, never with the world | reads files, builds tables, opens threads and timers; gives back its own prepared value |
| `install` | at the service point of the frame | places in the world what `prepare` built |
| `settings_changed` | at the service point | one of its sets of settings changed |
| `facts_changed` | at the service point | a fact it reads changed; a family is told by the pattern declared (`platform.a11y.*`), never by the name of a member |
| `serve` | at the service point | its service was asked, by one of its threads or one of its commands |
| `trim` | at the service point | gives back what it keeps in reserve |
| `stop` | at the service point | gives back what it took; it never waits |

A preparation may also say it cannot run yet (`PrepareContext::blocked`): the module waits,
blocked, and its preparation runs again when one of its threads asks its service.

## What a module is given

Its preparation hands it three handles. It clones them and keeps them in its prepared value,
its running state or one of its threads:

- `ModuleOpener` opens its lanes, dedicated threads, timers and tasks, under its own name;
- `FactOutbox` publishes the facts it gives;
- `ServiceRequester`, made by the opener, only asks its service.

Each handle belongs to one life of the module: from a switch-on to the stop that follows.
Once that life ended, an opening is refused with `task.owner_revoked`, and a publication with
`module.handle_revoked`. An opening that crossed the stop is closed again by the handle
itself. A request of service of a life that ended does nothing.

After `stop`, the host closes what the life still holds: it disarms its timers and asks its
threads to stop, and says what the module left (`module.stop_left_over`). It never waits for
a thread.

## Keeping a handle out of the world

`ModuleOpener` and `FactOutbox` can move to another thread, but cannot be shared between
threads. The compiler refuses them in a resource, a component or an event, since what the
world holds is shared by the systems of a step. `ServiceRequester` can be shared: the state
of a module in the world holds it, for its commands.

What makes a value shareable without the compiler seeing it — a lock, a queue, a cell set
once, a variable of a thread — is checked by the conformity step of `tools/check.sh`. That
check sees a handle written on the same line as such a container, as in
`Mutex<Option<ModuleOpener>>`. It does not see a container of a type of your own that holds
the handle, as in `Mutex<State>` where `State` holds the opener: that case is left to the
review of the code. Keep a handle in the value of the module, or on one of its threads.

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

**Switching on and off.** `module.enable` and `module.disable` are taken at the next service
point. A module switched on is prepared in the background and installed only once the graphs
of its new set of modules are in force, so its systems play from the first step after its
installation; a module switched off stops at once, its systems stop playing in the same lot.
A switch undone before it is taken — on then off, or off then on — leaves the module as it
was, and is said: `module.start_failed` with the code `module.start_cancelled`, or
`module.stop_cancelled`. Every switch-on that fails — its preparation, its installation, its
graphs, a module it requires — is said by `module.start_failed`, with the number of the
command that asked it (0 at the launch) and its code; the modules that require it go off
with it (`module.requirement_failed`). A module whose switch needs the scope `admin` is
refused by `module.enable` and `module.disable`, dry runs included, with
`command.permission_denied`: switch it at the launch, by its initial state.

**Following a switch.** `module.started` and `module.stopped` say each change: the place of
the module, the head of the hash of its name, the number of the command that asked it, the
instant, then a word whose low byte is the kind of the cause (0 the start of the host, 1 a
command, 2 a failure, 3 the stop of the host) and whose bit 8 says the state did not change —
a switch undone, a switch-on that ended before the module ran —, then the head of the hash
of the code of the change (`module.panicked`, `module.requirement_failed`,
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
rest at the next one. A step of yours that lasts past that share is said
(`module.service_overran`): keep long work on your threads.

**If your code panics** at the service point — in `install`, `settings_changed`,
`facts_changed`, `serve`, `trim` or `stop` — only your module goes off, after the modules that
require it. Your value is dropped without `stop`; what it wrote in the world before the panic
stays there; the engine goes on. A value of yours whose drop panics as the host drops it is
caught the same way: it is counted in `module.status` (`drop_panicked`) and written to the
journal (`module.drop_panicked`).

**After your stop.** Your facts go absent. Each thread of yours still running is watched: it
may take the time your setting named by `stop_wait` gives, plus `module.thread_stop_grace_ms`;
past that, it is said once (`module.stop_left_over`, kind `thread_outlived_stop`). A module
switched on again waits, within that time, for the threads and the leases of its life before,
then fails with `module.earlier_thread_alive` or `module.offer_held`.

**Reading the host.** `module.list` gives every module of the engine: its state (absent,
off, on, starting, stopping, blocked), its domains of commands, the modules it requires, the
facts it needs and, when it is blocked, the capability it misses. `module.describe` gives one
module: its state and the cause of its last change, its place and rank, what it requires and
what requires it, the systems, commands, settings, journal channels and memory accounts it
declares, and its load fingerprint. `module.list_changes` gives the changes of state and their
causes, from the history (`module.history_records` changes are kept). `module.status` gives
the generations of the set of modules wanted and in force, whether graphs are being compiled,
the last graphs refused and why, the mode of authority awaited with the track and the lots
its graphs were carried over, the lots that came without the host, the steps past their
share, the drops of your values that panicked, the threads still watched, and each module
blocked with the capability it misses.
`task.thread.list` gives, for each thread a module opened, the module, its life and its
index. A preparation that lasts past `engine.module_prepare_warn_ms` is said in the journal;
nothing is stopped.

## What is not there yet

- `module.enable` answers when the switch is accepted, not when it is done: read its end in
  `module.started` or `module.start_failed`.
- A module whose switch needs the scope `admin` cannot be switched by a command yet, whatever
  the scope of the caller: the check of that scope comes later.
- The facts a module needs are listed by `module.list`, not checked yet: a module waits,
  blocked, only when its preparation says so (`PrepareContext::blocked`).
- The copies of the settings of a module switched off stay in each world until a later
  version takes them out.
- A setting that has a value per world reaches `settings_changed` with its common value, at
  the installation as at every later change, even when the world of the module has a value of
  its own.
- The capabilities the engine says it has are those of the launch: a module that gives one,
  switched on or off later, does not change them yet.

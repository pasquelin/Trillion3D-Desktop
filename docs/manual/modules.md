# Modules

Every feature of the engine is a module that a project chooses. A module the project does
not choose is not in the game it builds. A module chosen and switched off costs nothing to
an image. This page says what a module implements and what it is given.

## The contract

A module is a crate that exposes `pub static MODULE`, whose type implements
`ModuleDefinition`. The host of the modules calls its steps, always in the same order:

| Step | Where it runs | What it does |
|------|---------------|--------------|
| `declare` | at the start of the program | says, by data, everything the module may bring: commands, settings, components, memory accounts, journal channels, systems, facts it gives and reads, capabilities, offers; pure, two calls give the same value |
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

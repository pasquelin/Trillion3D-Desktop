# Settings

Every value that changes how the engine behaves is a **setting**. It is declared once in the
code, with its default, its bounds, its unit, a description, the places it may come from, who
may change it in a shipped game, and when a new value takes effect. Nothing is hard-coded: if a
value matters, it is a setting, and this page lists them.

## Where a value comes from

A setting takes its value from the strongest place that gives one. From the weakest to the
strongest:

| Source | Where it lives | Who writes it |
|--------|----------------|---------------|
| default | the code of the engine or of the module | nobody: it is the declaration |
| `all_projects` (“Global” in the editor) | `t3dd/all-projects.toml` in your configuration folder, outside every project (`setting.all_projects_file`) | you, for all your projects on this computer |
| project | `settings/project.toml` | the author |
| platform | `settings/platforms/<name>.toml`, when its conditions hold on the machine | the author |
| scene | the root document of a world's scene (settings per world only) | the author |
| user | the player's file, `settings.json`, and one file per user profile | the player, in the game or by hand |
| session | the command line, the tools, the editor; lost when the program closes | whoever runs the program |

**Your choices for all your projects (“Global”).** The source `all_projects` holds what you
choose for every project you open on this computer: the preferences of the editor first, and
any setting a project may set. It sits under the project, which always wins, profiles
included: when the project chooses a level, the values of that level apply even where your
file sets one, and `setting.source.list` names the profile and the project's choice. It is
read only by a host of development (the editor, the tool and what they launch), never by a
shipped game, the export to the web, the CI, a bench or a server: they give the same result on
every machine. A headless host, the one that serves the settings to agents among them, does
not read it and says so: `setting.file.list` has no row of it, and every command aimed at it
answers `setting.all_projects_absent` with the profile of the host. A setting of the
simulation, a setting of the registry itself (`setting.*`) and a setting of the tooling
(`dev.*`) never take a value from it: a line of one of them is refused with its place and
stays in the file. The file holds values (`[values]`) and choices of profiles (`[select]`)
only; profiles and platforms belong to the project. It has no line naming a schema: write it
with `setting.all_projects.set` and `setting.all_projects.clear`; `setting.save {to:
all_projects}` moves values of the session there. The Settings window of the editor cannot
write it yet. Each write keeps the comments and the order
of the file, changes only its line, and keeps the version before; a file you changed by hand
since it was read is never written over: the write goes on the text on the disk, and answers
`setting.file_changed_on_disk`. A write under a value of
the project is kept, and answers `setting.masked`; its dry run says so first.
`setting.source.list` shows where a value comes from: `all_projects`, the path of the file,
and its line. A fault in this file never stops a start, even with `setting.strict_files`
on: the faulty line is said (its line and column, in the answer of the start, the journal and
`setting.file.list`), the others apply. `setting.list {winning_source: all_projects}` lists
the settings whose value comes from it: what a shipped game, which never reads the file, will
not have. An empty `setting.all_projects_file` (a system without a
configuration folder) means no such source; otherwise it is a path relative to your
configuration folder that ends with `.toml` (an absolute path such as `/a/b.toml` is refused). A
file that cannot be read at all (too big, not text, written by a newer engine) shows on its row
of `setting.file.list` with the state `unreadable` and why, and gives no value.

Writing to a weaker source is never refused because a stronger one is set: the value is kept,
masked, and the answer names what masks it. It takes effect as soon as the stronger value is
removed.

Some settings are bounded by another setting of the same module: a floor that lifts a value
under it, a ceiling that lowers a value over it. A value written past such a bound is kept
too, and the answer says so: the warning `setting.masked`, and the state read back names the
setting that acts in its place and its value (`outweighed_by`; `setting.set` and
`setting.user.set` also fill `masked_by`). Writing the bound itself past the value it bounds
answers `setting.outweighs`, and the state names the setting it now acts in place of
(`outweighs`); a bound that a stronger source masks acts in place of nothing, and its write
answers `setting.masked` instead. Clearing a bound, or a value, says the same of what shows
again. The dry run of `setting.set`, `setting.user.set` and `setting.project.set` says it in
its plan; that of a clear, and `setting.platform.set`, do not yet. `setting.get` shows both at
any time. Both settings of
such a pair have the same scope, and neither is per key, whatever their values: the module that
declares the pair answers for it. The check made when the module comes in sees only the default
values, and refuses a pair it finds across two scopes; a pair across scopes that only other
values would show is set aside, never said.

A write to a file is judged at the place it fills: a value of the project, of a platform
(ranked by the order of the platforms), or of the profile its selector chooses. A platform whose
conditions do not hold on this machine, or a profile its selector does not choose, fills no
place, and the write says nothing of it. A profile is placed by every source whose choice is
that profile or one that extends it: a write to it is masked when a losing choice alone reaches
it, or when a closer profile of the winning choice gives the value itself. A clear says what it
removed, and nothing of a value a stronger source holds.

Some settings only make sense together (a least value below a greatest one, for instance): the
module checks them as a whole, every time one of them changes, at the start of the program and
when a world or a user profile comes in, on the values they will hold once the change is in. A
combination the check refuses never stays in effect when a line can mend it: one line at a time
leaves, until the check passes. The line that leaves is one of the settings the refusal names,
or one that a named setting's rule reads when that setting holds the value its rule gives;
never a right line of a setting out of cause: the one the change just brought, the last written
in its file, else the one of the strongest source, the last written in it. A value given by
default alone never leaves: when only defaults, or a fact of the device a rule reads, are in
cause, the start of the program says so once, a world or a profile that comes in says so with
its refusals, and while it runs a note says so at the end of the change, once while it lasts.

When the change chooses another profile (a level, a free choice) and that profile breaks the
check, the choice itself is refused: the former profile stays, and the refused one keeps its
values for a later choice. A value imposed on a world by the one that decides for it wins over
the lines under it, which leave when they contradict it; when no line is left to leave and the
check still refuses, the values imposed on the settings of that set or on those in cause (what
the refusal names, and what the rules of the named settings read) are refused instead, as if
they had not been imposed: every value imposed before comes back for them, or none, every line
that left in the change that brought the imposition comes back, and the sets are checked again
with the values imposed that stay. The note of the change names each value that leaves, and
what comes back.

A write whose value leaves answers `setting.invalid_combination`, not `Done`. The refusals of a
write, a clear, a file read, or a world or profile that comes in are said in the answer of that
change, with `setting.invalid_combination` and, for a line read from a file, the file, the
line and the column of that line, which may be another file than the one read; a
value of a profile names the file of its profile, and a line a command wrote, or one an earlier
import put in the session, names no file. When a command gives a
source up on its own (the session after a save to the project, the starting values of a new user
profile), what it refuses is in its answer when the answer has a place for it, and a note of
the change otherwise. The refusals of a fact of the device that changes, or of a value imposed,
are notes of the change that applied them. A line that holds for every world but breaks the
check in one of them leaves for all, and the refusal names that world. The notes of a change
are written to the journal, one line each, under the domain `setting`, with the code of the
note first.

Each setting says which sources it accepts. In a shipped game, only the settings declared for
the player can be changed, and only through the user and session sources.

Some settings exist once per key of a set known at the start: one value per family of
systems, for instance, each named with its key (where the key goes in the name is said under
[The files](#the-files)). Each key takes the default of the declaration, unless the module
that brings the key gives it a default of its own. That default is checked at the start like
any value (its type, its choices, its bounds): a module that gives one outside them stops the
start, with the key and the module named. `setting.describe` says the
default of a key, the module that gave it in `default_module`, and in `default_origin` the
constant of that module that holds it, whose documentation says why; `setting.source.list` says
`module <name>` for the origin of that default. Clearing a key brings it back to its own
default.

## Profiles and platforms

A **profile** is a named set of values, chosen by a **selector**: a quality level, for
instance, chosen in the project, in a platform file or by the player. A profile may extend
another one. Profiles are written in `settings/profiles/*.toml` or in the project file, under
`[profiles.<selector>.<name>]`.

The selector in that header may be written two ways, and both read the same: by the group it
chooses (`[profiles.calls_tier.high]`, the usual form) or by the full name of the setting, in
quotes (`[profiles."calls.tier".high]`). The commands that edit a profile
(`setting.profile.set`, `setting.profile.clear`) write in the table the file already holds,
whichever form it uses, and keep its comments; a new profile is written under the name of the
group. If a file holds the same profile twice, only the one written first counts, whether it
is a header, dotted keys under `[profiles]` or an inline table (`setting.profile.check` reports
the other as `setting.profile_exists`): the commands write in that first one and never in the
one ignored. A profile whose first writing is an inline table is not edited: the command and
its dry run say so at once and ask for a table. A dry run names the table it would write, or every table it would
remove: its file and line, or the new table; a call that is refused names none.

The same rule holds when a profile is written in two files of the project: `settings/project.toml`
counts first, then the files of profiles in the order of their names, then the place in the
file. The first one counts: `setting.profile.describe` shows it and the commands edit it; each
other one is reported as `setting.profile_exists`, with its file and line, and extends no
profile. `setting.profile.remove` removes the profile from every file of the project and in
every form. A profile of the project always replaces a profile of the same name shipped with
the engine.

A **platform file** applies when its `[match]` conditions hold on the machine: an operating
system, an amount of memory, a number of cores. It may set values and narrow the device's
limits (`[limits]`); a second limit of the same setting in one file (its former name beside its
current one) is reported as an error, and the first one holds. The project lists its platform files in `[platforms] order`; the later
file wins.

## Limits of the device

A limit narrows the declared range of a setting on one machine. It never widens it, and never
empties it. It comes from two places; for each side, the narrower one holds. When a file asks for more than
the fact allows, the fact holds:

- the `[limits]` of a platform file that applies;
- a fact of the machine that the setting names. `memory.budget_bytes` is at most the fact
  `memory.allowed_bytes`, the memory the process may use here.

What a limit does:

| Case | Effect |
|---|---|
| a command writes a value past it | refused, `setting.beyond_device_limit`: the answer gives the value, the fact and its value here, and what is admitted. No file is written |
| `--set` gives a value past it | the same refusal; the host does not start |
| a file gives a value past it | the value stays in its file, and the machine uses the limit (`setting.clamped`). A project made for a large machine starts on a small one |
| a profile gives a value past it | `setting.profile_limit_policy` decides |
| the fact falls while the host runs | the value comes down at once, and the journal says it once (`setting.clamped`) |
| the fact rises | the value of the file comes back after `setting.fact_settle_ms` |
| the fact is missing | only the declared range holds; `setting.describe` names the fact in `fact_limits_missing` |

`setting.get` gives each side with where it comes from: `max 17179869184 (fact
memory.allowed_bytes)`. `setting.describe` gives `limit_min`, `limit_max`, `limit_min_from`,
`limit_max_from` and `fact_limits`. The schema keeps the declared range and names the fact in
`x-t3dd-fact-limit`. `setting.fact.list` reads the facts, `setting.machine.check` lists the values
each kind of machine brings to its limit.

## Defaults that follow the machine

A default that depends on the machine (a number of threads, a size of memory) is a **rule** on
the facts of the machine, never a number measured on one computer. In any file, the value
`"auto"` asks for the rule at that place: a platform file can go back to the rule even when the
project fixed a value.

A value you write is yours, even when the rule gives the same one: it stays when the machine or
the settings the rule reads change. Clear it, or write `"auto"`, to go back to the rule. When only
this origin changes, the engine keeps the value: nothing reloads, and no `setting.changed` is sent. The answers that show
the origin (`setting.get`, `task.preparation.status`, `task.topology.get`) follow it at once.

The topic `setting.origin.changed` says it to a client that follows it. A value keeps its value
and changes where it comes from: a value written equal to its default, a level cleared that held
the default's value, `"auto"` over a rule that gives the same value. Its event carries the words of
`setting.changed` (the key, the source, the cause, the version, the target, the call), without a
value: read the value with `setting.get` if you need its whole origin.

The source in the events of both topics is not always the whole origin. A value a profile gives
has the source where its selector is chosen; a value of a platform does not name the platform; a
value a world imposes counts as the session. The event marks these cases
(`SettingChangedEvent::told_by_source` is false; in the raw words, the highest bit of the byte of
the source is set). Read the value with `setting.get` then: its position names the profile, the
platform or the world.

## The files

The author's files are TOML, one key per line, the full name of each setting in quotes:

```toml
format = "t3dd.settings.v1"

[values]
"setting.strict_files" = true
```

Unless `setting.schema_directive` is off, an author's file (TOML) the engine writes starts
with a comment that names the schema of the settings: a TOML editor that reads that line
colours, completes and checks the file as you type. An unknown name, or a value of the wrong
kind or out of its bounds, is reported with its line and column; with `setting.strict_files` on
(in the CI), it stops the start.

The player's file is JSON, so that a shipped game does not carry a TOML reader. It is written
back whole, one key per line. An entry the engine did not apply (an unknown name, a refused
value) is copied back as it was, never lost. A whole number past 9007199254740992 (2^53) is
written between quotes, so that no reader of JSON rounds it; the engine reads both forms. A
number too small to be told from zero (`1e-400`) is refused, as one too great is. A file written by a newer engine is neither read
nor written.

Each time a file is written, the previous version is kept: a removed line can always be
restored, by `backup.restore` with the arguments the answer gives in `way_back`
(see [Undo what a command took away](../commands-and-automation/commands.md#undo-what-a-command-took-away)).
`backup.restore` puts the file back, and the engine reads it again at once.
`setting.file.reload` itself keeps a copy of the version it replaces when another tool changed the file.

A value of the session, of the player or of a simulated fact has no file of its own yet. `way_back`
then gives the call that puts the values back: `setting.set`, `setting.clear`, or `setting.import`
with `clear` for the values that were not there. A value past the limit this machine gives cannot be
written back: the answer says so, and names no way back for it alone; with others, `way_back` gives
the others, and the answer warns with `setting.beyond_device_limit`. `setting.save` takes values out of the session too:
restore the file, then give `left_session` of its result to `setting.import`.

If another program writes the file while a command edits it, the command answers
`command.conflict` and the text of that program stays: call the command again. If a file
cannot be put back, the others still are. The answer is then the error of the storage, and it names
each file not put back and the kept copy that holds its text. The same rule holds for a file that a
command removes (`setting.platform.remove`), and for the file a merge writes (`setting.file.merge`
with `out`): one of its three versions (`base`, `ours` or `theirs`), under any name of that file,
or another file. If the disk fails while `setting.platform.remove` runs, the file of the platform
and the project file come back together.

`setting.file.reload`, `setting.file.migrate`, `setting.file.check` and `setting.diff` know a file
the engine reads under any spelling the disk takes for it: another case, where the disk ignores
it, or a symbolic link. The engine asks the disk; it never assumes that the disk ignores the case.
The argument `file` of `setting.profile.create` and `setting.profile.set` follows the same rule. A
settings file that is a symbolic link stays a link: a write changes the file that it names.
A write never leaves the folder of the project by a link. When a file of the project, or a folder
that holds it, is a link whose target lies out of the folder of the project, a write, a migration
or a removal of that file is refused before it touches anything
(`command.link_outside_project`); the message names the file and the target. A dry run is refused
the same way. A project received from elsewhere may hold a link to one of your own files: that
file stays as it was. The file for all the projects lives in your own folder, and a write through
its link still goes to the file the link names.

A setting per key has one name per key: the key takes the place of the `*` of its declared
name, at the end (`journal.level.*` gives `"journal.level.render"`) or in the
middle. For instance, a game whose set of settings has the domain `game` could declare
`game.team.*.max_players`, which gives `"game.team.red.max_players"` for the key `red`. A
module places the key where it wants in the declaration of the setting,
`#[setting(name = "game.team.*.max_players", keys = "teams", …)]`: the full name, starting
with the domain of the set, with one `*` that holds a whole segment, and ending with the name
of the field once the `*` is taken out. Without `name`, the key goes at the end. Any other form
does not compile, and the error says what to write. A former name of such a setting
(`renamed_from`) holds its `*` too, wherever it is; its replacement (`deprecated`) holds one,
or none. The schema of the settings shows that replacement as written, its `*` included, on
the entry of each key: unlike a former name, which a file may still use key by key, it is not
filled in with the key. A default that follows a rule reads a family by its prefix, its `*` last:
`game.team.*` reads every setting whose name starts with `game.team.`, each key of
`game.team.*.max_players` among them; a read with its `*` anywhere else does not compile.

## On the command line

- `--set name=value` sets a value in the session; `name@world=value` aims at one world.
- `--settings-file path.toml` or `path.json` reads a file into the session.
- `--fact name=value` replaces a fact of the machine, to try another kind of machine;
  `name=null` takes it away. `cpu.quota` is a share of the available hardware threads, between 0
  and 1, not a count of processors: 0.5 allows half of them. The levels of the cores, `cpu.levels`, are written as an array of
  objects, each with `name`, `available`, `max`, `l1d_bytes`, `l2_bytes` and `cores_per_l2`,
  and optionally `threads_per_core`, `available_cores` and `frame_workers`.
  `available` and `max` count hardware threads. `threads_per_core` says how many of them each
  core of that level has; each level says its own. Left out, each one counts as a core.
  `available_cores` says on how many cores the `available` ones lie; left out, it is the fewest
  cores that hold them. `frame_workers` gives the workers of the frame loop on that level (at
  most `max`).
  In a host that runs the frame loop, the engine writes `frame_workers` itself, from the workers
  its scheduler placed on each level, at the start and whenever they change; levels given
  without `frame_workers` (or with 0 on every level) are filled this way, on the levels given.
  Give `frame_workers` above 0 on one level at least and the counts given win: the engine never
  writes them over. Two levels given under one name are refused (`engine.fact_invalid`). Levels
  given are never read again from the machine (`task.topology.reread` answers `asked: false`):
  `--fact 'cpu.levels=[{"name": "big", "available": 4, "max": 4, "l1d_bytes": 65536,
  "l2_bytes": 4194304, "cores_per_l2": 4, "threads_per_core": 1, "frame_workers": 3}]'`.
  `setting.fact.list` gives
  each fact in the form `--fact` reads, the optional fields included: given back to `--fact`, it
  gives the same fact.

## User profiles

A game may have several local players, each with a **user profile**. A profile starts from the
platform's accessibility settings (text size, contrast, reduced motion, captions), which are
written into the profile when it is made and then stay as the person leaves them.

With `setting.user.follow_platform` on, the values the person has not chosen follow the
platform while the game runs. When the person turns it off, the values of the moment are kept
in their profile. A session value (a test, the CI) changes nothing in the profile.

## When a new value takes effect

- **next step**: at the next step of each world, and at the next image of the renderer;
- **reload**: when the named resource, the scene or the module is loaded again, or when the
  program restarts; until then the setting reports both the running and the waiting value.
  When the reload was refused, write the value again, the same or another: it is asked once
  more. Every command that writes a value does so (`setting.set`, `setting.user.set`,
  `setting.project.set`, `setting.all_projects.set`, `setting.platform.set`,
  `setting.profile.set`, `setting.save`), as long as the waiting value is the one written. The
  same choice of a selector, written again, does so for every waiting value its profile gives, and
  the same limit of a platform for the waiting value it bounds. A value already in force, or
  hidden by a stronger one, asks nothing;
- **build**: fixed when the program is built; it is read, never written while the program runs,
  and no file can set it. `setting.get` and the editor show the value this program was built
  with, read-only. When it is not the default, its position is `default, by the build`;
  `setting.describe` still gives the default.

## In the Settings window

The Settings window of the editor changes every setting that a command changes. The field
follows the kind of the value:

- **a list**: one field per line. Three buttons move a line up, move it down or remove it. The
  button « Add » puts a new line at the end;
- **a list of known choices**: one box per choice;
- **a rate**: a whole number, or a fraction such as `24000/1001`, in Hz;
- **a color**: a swatch that opens the color picker. A light brighter than 1 also has a number
  for its strength;
- **a value that may be absent**: a box « None » before the field, or « None » as the first
  choice of a list.

The bounds are written in small under the field. When the engine would refuse a value of these
kinds, the line says why before the value is written. The button at the end of the line puts the
default back.

The keyboard reaches all of it, as in every window of the editor:

| Key | Effect |
|---|---|
| Tab, Shift+Tab | go to the next or the previous part: field, box, swatch, switch, list, button |
| Space, Enter | press the part that has the outline |
| Left and Right arrows, Up and Down arrows | change the choice or the slider that has the outline |
| Escape | close the open list, then leave the field, then close the window |

A program reads the open windows with `editor.window.get`, and plays one of their parts with
`editor.window.part.run`. The program gives the words of the part (`name`). The editor asks you before
each part that a program plays, also in a batch. If another part has that place when you agree, the
editor plays nothing. No program plays the line of a setting marked admin, nor Apply and OK while the
value of such a setting waits. To write a value, a program uses `setting.set`.

## Settings marked admin

Some settings decide what a caller may do: they grant scopes (`mcp.grants`), lift a
confirmation (`mcp.confirm_classes`), decide which file or which facts these values come from
(`setting.user_file`, `setting.dev_user_dir`, `setting.facts_override`, the limits of the files
of settings), choose a program the engine runs (`project.cargo.program`, `project.rustc.program`,
`project.vcs.program`), a folder whose files the engine reads back (`persist.backup_dir`,
`job.checkpoint_dir`) or a file it writes at a path no command shows (`journal.file`,
`session.calls_file`, `setting.schema_path`). They are **marked admin**: `setting.describe`
answers `admin: true`, the schema carries `x-t3dd-admin`, and the reference below says it under
each of them.

A command writes such a setting only with the scope `admin` of its caller. Without it (an agent
connected through MCP, a connection of the socket out of a terminal, a host launched with a
`--grant` that does not hold `admin`), the call **waits for a person, even when its class is
granted**: it answers `command.needs_confirmation`, with a token and a plan that names the
setting, the value asked and what the setting decides. A person approves it at the moment
(`confirmation.approve` with its token, from the editor or a terminal of the host) or refuses it
(`confirmation.reject`); nothing changes until then, and no setting and no scope other than
`admin` removes that wait. It counts for every command that sets, clears or moves the value, in
any source (`setting.set`, `setting.clear`, `setting.user.set`, `setting.user.clear`,
`setting.save`, `setting.import` with values, `setting.project.set`, `setting.project.clear`,
`setting.platform.set`, `setting.platform.clear`), for a prefix or `all` that covers such a
setting (the plan names the settings marked it covers: name the others, or give a narrower
prefix, to leave them out), and for `setting.fact.simulate` or `setting.fact.clear` of a fact
their defaults read. `setting.fact.clear` without names gives back every simulated fact, so it
waits for a person whenever a setting marked admin has a default that reads a fact, whichever
facts were simulated: name the facts to give back, and it waits only for those such a default
reads. A dry run of such a call says, for each setting marked admin it covers,
its value before and after (`name: before to after`, or `name: stays value`), whether the call
writes it by name, clears it or moves the facts its default reads; nothing is written, and no
person is asked for a dry run.

Who writes without a confirmation: a connection from a terminal of the host, which holds
`admin` by default, the editor, and a host launched with `--grant admin`. When no person is
there (a host without a window, a CI), the call waits `confirmation.ttl_ms`, then answers
`command.confirmation_expired`, nothing changed.

A setting marked admin takes no value from a profile: the line of a profile that sets one is
refused when the profiles are read (`setting.profile_admin_setting`, which
`setting.profile.check` lists) and kept as refused; `setting.profile.create` and
`setting.profile.set` refuse such a value with the same code, their dry runs too, for every
caller, one with `admin` included, and write nothing. Its value is written in the player's file,
the session, `--set` or by a command. A script that holds such a write, called without
`admin`, is refused before anything plays: call that write alone, and a person confirms it.
This holds for the write on a line of its own, called by `command.call`, or held by a script
that a line plays, at any depth; a dry run of it through `command.call` writes nothing, asks
no one, and lets the script play.

When a person confirms a script given whole, its replay holds the classes its lines ask,
those of a script given whole that one of them plays included: nothing waits a second time.
A script that plays another read from a path is the exception: the person saw only the path,
so its replay holds only the class of each line that waits, never what the reading of the file
or the lines in it would ask. The classes a replay holds count for every line it plays, those
of the file included: a line of the file whose class a line the person saw had granted plays
without a person, and a line of the file that would wait for a person refuses that file. When
the reading of the file would itself wait for a person, the replay pauses at that line and a
person is asked: `confirmation.list` shows the request with the job of the replay and its line,
and `job.status` of the replay shows the token it waits for. Approved, the line plays and the
replay goes on; refused or not confirmed in time, the line fails, and the replay stops there
unless `stop_on_error` is off. The job of the replay stays running meanwhile; cancelling it
(`job.cancel`) withdraws the request. To
have every line seen by the person who confirms, give the script whole, not its path.

The files read when the program starts and the `--set` of its launch are applied as written:
they are those of the person who launches it.

The files that hold these values are guarded too. Without the scope `admin`, a command that writes or
puts back a file at a path you give waits for a person when that path reaches one of them:

- `settings/project.toml` and `settings/platforms/`;
- every file of the user (`user:`), every kept copy (`backup:`) and every checkpoint (`checkpoint:`);
- each file given with `--settings-file`.

Another root, another case or another spelling of the name does not get around it. A link that leads
there is refused (`command.link_outside_project`), for every caller. `backup.restore` with `group`,
and `persist.pending.resume`, always wait: their arguments do not say which files they write.

When `setting.import` or `setting.file.reload` reads a file without `admin`, the line of a setting
marked admin is refused and the former value stays. The file keeps the line as it is: a later save of
the player's file does not lose it.

## Commands

Every setting is read and written by the same commands, from the terminal (`t3dd call`), MCP
or UTCP; there is never one command per setting. `command.describe` gives the arguments of
each command; `setting.describe` gives everything about one setting.

**A value is written as on the command line**: JSON when it is JSON (`4`, `true`, `"fast"`,
`[1, 2]`), a plain text otherwise (`fast`, `24000/1001`), and `auto` for the rule of a default
that follows the machine. The empty value of a setting that may hold nothing is written
`null` in a command and in the player's file, and `{}` in a file of the author; `auto` is not
the empty value. Answers give values back in the same form, as the player's file writes them,
so an answer can be given back to a command or written in a file as it is.

```
t3dd call setting.set --args '{"name": "setting.list_page_size", "value": "50"}'
t3dd call setting.get --args '{"names": ["setting.list_page_size"]}'
```

| To | Commands |
|----|----------|
| find a setting | `setting.search` (by its words), `setting.list` (a page at a time), `setting.describe` (its declaration, its default and why) |
| read its state | `setting.get` (effective and running value, source, limits; `name@world` for one world; a `prefix` a page at a time, `next` giving the `cursor` of the next page), `setting.source.list` (every source that gives a value), `setting.pending.list` (values waiting for a reload) |
| try a value | `setting.set` and `setting.clear`: the session, lost when the program closes |
| keep a player's choice | `setting.user.set`, `setting.user.clear`; user profiles: `setting.user.create`, `setting.user.list`, `setting.user.remove`; `setting.user.save` writes the file now |
| change the project | `setting.project.set`, `setting.project.clear`; `setting.save` moves values of the session to a file |
| keep your choices for all your projects (“Global”) | `setting.all_projects.set`, `setting.all_projects.clear`; `setting.save {to: all_projects}`; `setting.list {winning_source: all_projects}`; `setting.diff` with `all_projects` as a side |
| describe a device | `setting.platform.list`, `setting.platform.create`, `setting.platform.set` (a value, or a limit of the device), `setting.platform.clear`, `setting.platform.remove`, `setting.platform.match.set` and `setting.platform.match.clear` (its conditions), `setting.platform.order.set` |
| edit the levels | `setting.selector.list`, `setting.profile.list`, `setting.profile.describe`, `setting.profile.diff`, `setting.profile.check`, `setting.profile.create`, `setting.profile.set`, `setting.profile.clear`, `setting.profile.remove` |
| check another machine | `setting.fact.list` (each fact in the form `--fact` reads back), `setting.machine.check` (what each synthetic machine would run), `setting.get` with `facts` (what another device would run: the facts you give in place of this machine's, nothing changed), `setting.fact.simulate` and `setting.fact.clear` (development only) |
| look after the files | `setting.file.list`, `setting.file.check`, `setting.file.reload`, `setting.file.migrate`, `setting.file.merge`, `setting.schema.generate`, `setting.get_schema` |
| compare and move values | `setting.export`, `setting.import`, `setting.diff` |
| check the declarations | `setting.coverage.check`; `setting.get_fingerprint` for the values that change what a world simulates |

**When a command applies.** A read or a write of the session is applied at the next service
batch of the main track, in the order the calls arrived, among the other commands that act on
the whole program: a command that turns a module on, followed by a write of one of its
settings, keeps that order. The search, the schema and the coverage report answer at once.

**The schema is made once.** Its longest text and its longest list are the most
`setting.max_text_bytes` and `setting.max_list_items` can be raised to; `x-t3dd-capped-by` names
the setting that limits a value. A value past the limit in force passes the schema, and the engine
refuses it: the answer says the limit and names its setting.

**A prefix is a text, not a domain.** It means every name that begins with this text: `ridge`
also reaches `ridgeline`. End it with a full stop (`ridge.`) to keep to one domain.

**The player's file is written shortly after.** `setting.user.set` changes the value at once
(the volume changes while you drag the slider); the file is written
`setting.user_save_delay_ms` after the last change of the profile, once, its former version
kept; a file that already holds what would be written is left as it is. A script replayed
never writes the player's file, and a `setting.user.remove` it replays removes nothing. A
player's file that cannot be read (too big, not text, no JSON) is set aside under the suffix
`setting.unreadable_user_file_suffix` and the date, then written anew; if another program takes
that name meanwhile, nothing is written over and the answer is `command.conflict`. `setting.user.remove`
removes the file of the profile first, its last version kept, then the profile: if the file
cannot be removed, the profile stays and the answer says why. `setting.file.reload` gives the
player's values back as the file says them: a change not written yet is dropped, as it is by
`setting.file.migrate` of a player's file. A user profile that never had a file is not read
again: its values stay, and its first write makes the file. A change made while the file is
being read again or migrated wins: that file is not taken in, its write stays due, and the
answer warns `setting.changed_during_read`.

**Checks that take time run in the background.** `setting.machine.check`, `setting.profile.check`
and a preview by `setting.get` with `facts` work on a copy, away from the frame; the answer
comes when the work is done.

**The files of the author keep their form.** A command that writes `settings/project.toml`, a
platform file or a file of profiles edits only the lines it changes, keeps the comments and the
order of the file, and keeps the former version (`backup.restore` gives it back). Its value is
checked by the registry before anything is written, as a dry run checks it: in its place among
the sources, with the other values in effect, so that a value the session masks is not refused,
`auto` by the value its rule gives, a common value checked again in each world, output or user
profile that keeps its own copy of the settings, and each set once however many of its
settings the command writes. A value for a platform file that does not apply on this machine
takes no part in the values in effect here: only its kind and its bounds are checked, and its
combination is judged on the machines where that file applies. If the file was changed by hand
and not read again, both changes are taken in, and the answer warns
`setting.file_changed_on_disk`. If the registry refuses the value once the file is written (its
state changed meanwhile), the answer is `setting.written_not_applied`: the line stays in the
file, read as refused. Two commands on the files of the author never run at the same time: the
second waits for the first.

**A dry run** of any of them answers what the call would do and writes nothing, files
included. A dry run of `setting.set` gives the verdict of the write: admitted or refused alike,
with the same code. Its check of a combination uses the values the write would put in effect,
values waiting for a reload included, and `auto` by the value its rule gives; a common value is
checked in each world, output or user profile that keeps its own copy of the settings, as the
write is. A value a stronger source masks is answered done and masked. A refusal differs only
in its form: the write names the lines that left, the dry run the error of the check, since
nothing left. The rules of the defaults of the set checked that read the setting written are
played again on it, in the order they read each other, so the check sees the defaults the write
would give. What it does not play again, which only the write decides: another line that would
leave in place of the one written, and a rule of a default of another set, or of a default of
the set reached only through another set.

A system of a game never sends these commands: something the game changes while it plays is a
data of the world, not a setting.

## Reference

The table below is generated from the schema of the engine's settings; it lists the settings
of the registry itself. Each module adds its own.

<!-- BEGIN GENERATED: settings reference, from the schema; do not edit -->
### `setting`

| Setting | Type | Default | Unit | Scope | Sources | Writer | Takes effect |
|---|---|---|---|---|---|---|---|
| `setting.all_projects_file` | text, at most `setting.max_text_bytes` | rule on `os.user_config_dir` | — | global | session | author | reload of the settings files |
| `setting.author_files` | boolean | `true` | — | global | build only | author | build |
| `setting.delta_capacity` | integer 64 to 1048576 | `4096` | fields | global | project | author | restart of the program |
| `setting.dev_user_dir` | text, at most `setting.max_text_bytes` | rule on `os.user_config_dir` | — | global | session | author | reload of the settings files |
| `setting.event_values` | boolean | `true` | — | global | session | author | next step |
| `setting.fact_settle_ms` | integer 0 to 60000 | `2000` | ms | global | project, session | author | next step |
| `setting.facts_override` | text, at most `setting.max_text_bytes` | `""` | — | global | project, session | author | restart of the program |
| `setting.file_max_bytes` | integer 65536 to 1073741824 | `16777216` | bytes | global | project, session | author | reload of the settings files |
| `setting.file_max_depth` | integer 16 to 1024 | `128` | levels | global | project, session | author | reload of the settings files |
| `setting.freeze_warn_ms` | integer 1 to 60000 | `100` | ms | global | project, session | author | restart of the program |
| `setting.list_page_size` | integer 1 to 10000 | `100` | entries | global | project, user, session | player | next step |
| `setting.max_list_items` | integer 1 to 1048576 | `1024` | items | global | project | author | next step |
| `setting.max_profile_depth` | integer 1 to 64 | `8` | profiles | global | project | author | reload of the settings files |
| `setting.max_text_bytes` | integer 16 to 1048576 | `4096` | bytes | global | project | author | next step |
| `setting.profile_limit_policy` | one of `"clamp"`, `"refuse"` | `"clamp"` | — | global | project, session | author | reload of the settings files |
| `setting.queue_capacity` | integer 16 to 65536 | `1024` | entries | global | project, session | author | restart of the program |
| `setting.reader_kept_bytes` | integer 0 to 1073741824 | `1048576` | bytes | global | project | author | next step |
| `setting.schema_directive` | boolean | `true` | — | global | project | author | next step |
| `setting.schema_path` | text, 1 to 4096 characters, at most `setting.max_text_bytes` | `".t3dd/schema/settings.schema.json"` | — | global | project, session | author | next step |
| `setting.search_page_size` | integer 1 to 10000 | `100` | entries | global | project, user, session | player | restart of the program |
| `setting.strict_files` | boolean | `false` | — | global | project, session | author | reload of the settings files |
| `setting.suggestion_max_distance` | integer 0 to 8 | `2` | edits | global | user, session | player | next step |
| `setting.suggestions` | integer 0 to 16 | `3` | names | global | user, session | player | next step |
| `setting.unreadable_user_file_suffix` | text, 1 to 32 characters, at most `setting.max_text_bytes` | `".unreadable"` | — | global | project | author | next step |
| `setting.user_file` | text, at most `setting.max_text_bytes` | rule on `os.user_config_dir` | — | global | project, session | author | restart of the program |
| `setting.user_save_delay_ms` | integer 0 to 60000 | `500` | ms | global | project, user, session | player | next step |

- `setting.all_projects_file`: The file of the values of the person for all the projects on this computer (shown « Global »), a path in the user's storage, outside every project; read by a host of development alone. Empty: no such source, nothing read nor written. Its place comes from the session alone: a project never moves the file of a person, and the file cannot say where it is itself. A path relative to the folder of configuration, its folders separated by `/` alone, none empty nor `.` nor `..`, that ends with `.toml`; or empty. Why this default: it follows the machine (`os.user_config_dir`): outside every project, one file for all the projects of the person. Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.author_files`: Whether this build reads and edits the author's TOML files. Off in a shipped game, which reads only its prepared table and the player's file. Why this default: measured, reading the author's TOML files against reading the prepared table.
- `setting.delta_capacity`: How many changed fields the buffer of one world holds without growing. Why this default: a first choice, to be measured.
- `setting.dev_user_dir`: The folder, in the user's storage, that holds one user file per project for a development host, never inside the project. Empty when the system has no configuration folder. Why this default: it follows the machine (`os.user_config_dir`): outside the project, one file per project. Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.event_values`: Whether `setting.changed` carries the former and the new value of a scalar. Why this default: a client that follows the changes need not read each value again.
- `setting.fact_settle_ms`: How long a fact that gives back resources (more cores, more memory) must hold before it applies; a fact that takes resources away applies at once. Why this default: a first choice, to be measured.
- `setting.facts_override`: A file of facts read instead of the machine (tests, another kind of machine); empty to read the machine. Why this default: the facts are read on the machine unless a file is given. Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.file_max_bytes`: The largest settings file, checked before its text is parsed. Why this default: a file of the player holds some hundreds of settings, tens of kibibytes; 16 MiB is past any file of settings and keeps a task from parsing without end. Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.file_max_depth`: How deep objects and lists may nest in a settings file, checked before any value is read. Why this default: the depth serde_json accepts by default, 128, with which the commands read their arguments. Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.freeze_warn_ms`: Past this time, the journal names the slow steps of building the settings registry. A warning threshold, not a budget. Why this default: what a person perceives as immediate.
- `setting.list_page_size`: How many entries a page of `setting.list`, of `setting.get` by prefix and of `setting.export` holds when a call gives no limit; `setting.search` has its own, `setting.search_page_size`. Why this default: a page an agent reads in one call without filling its context.
- `setting.max_list_items`: The longest list a setting holds; a longer list is data, not a setting. Why this default: past a thousand items a list is data, not a setting. Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.max_profile_depth`: The longest chain of parents of a profile. Why this default: past eight parents an author no longer reads a chain.
- `setting.max_text_bytes`: The longest text a setting holds; a longer text is data, not a setting. Why this default: PATH_MAX of Linux, 4096 bytes: the longest path of the systems aimed at. Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.profile_limit_policy`: What happens to a profile value beyond a device limit: brought to the limit with a warning, or refused. Why this default: a profile written for a big machine stays usable on a small one, and says so.
- `setting.queue_capacity`: How many entries (facts, reloads) may wait for the settings task between two service batches; past it, a caller is told to try again. Why this default: a first choice, to be measured.
- `setting.reader_kept_bytes`: The most memory a reader of values keeps from one value to the next, to read the next one without asking the system for memory. Past it, the largest pieces are given back as soon as the value is read. At 0, nothing is kept. Why this default: holds the longest list setting.max_list_items admits by default, 1024 items, at 1024 bytes each; a larger value is rare, and reading it costs far more than asking for its memory again.
- `setting.schema_directive`: Whether an author's file (TOML) the engine writes names its schema on its first line, so that any TOML editor colours, completes and checks it. The player's file, in JSON, has no such line. Why this default: one line of comment gives the schema to any editor of TOML.
- `setting.schema_path`: The schema an author's file (TOML) names on its first line, and where `setting.schema.generate` writes it when a call names no path: a path of the project, relative, without a control character, folders separated by `/` alone, none empty nor `.` nor `..`, its greatest length counted in bytes too, since its text is written after `#:schema` at the head of every new file of the author. Why this default: one schema for every file of the author, kept in the folder the engine keeps in the project, apart from the files it describes. Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.search_page_size`: How many hits a page of `setting.search` holds when a call gives no limit. The index of the search is made once, when the registry freezes: a new value applies at the next start of the host. Why this default: the page of setting.list, which it replaces for the search.
- `setting.strict_files`: Whether a wrong line in a settings file stops the start. Off for a game, which starts with the other lines; the CI turns it on with `--set`. Why this default: a game must not refuse to start for one wrong line; the CI must refuse it.
- `setting.suggestion_max_distance`: How many edits of one letter still make a name a typo of another. Why this default: one forgotten letter and one swap of two neighbours.
- `setting.suggestions`: How many names close to an unknown name an answer proposes, at most. Why this default: enough for a typo and a rename, read at a glance.
- `setting.unreadable_user_file_suffix`: What an unreadable user file is renamed with, before the date: it is set aside, never read again, never removed. Why this default: the name of a file set aside says why: never read again, never removed.
- `setting.user_file`: The player's file, in JSON, a path in the user's storage. Empty when the system has no configuration folder: nothing of the player is then written. Why this default: the folder of configuration of the user each system defines (Application Support on macOS, the known folder APPDATA on Windows, XDG_CONFIG_HOME of the XDG Base Directory specification on Linux). Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked.
- `setting.user_save_delay_ms`: How long the player's values stay unchanged before their file is written: dragging a slider writes once, at the end of the gesture. Why this default: a first choice, to be measured.

### `setting.user`

| Setting | Type | Default | Unit | Scope | Sources | Writer | Takes effect |
|---|---|---|---|---|---|---|---|
| `setting.user.follow_platform` | boolean | `false` | — | user | platform, user, session | player | next step |

- `setting.user.follow_platform`: Whether the accessibility settings of a profile follow the platform while the person has chosen nothing. Off, they are written into the profile when it is made, then stay as they are; turned off by the person, the values of the moment are kept. Why this default: a value of accessibility that changes alone during a game surprises: the platform gives the starting values, then the person decides.

<!-- END GENERATED: settings reference -->

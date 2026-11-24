# Settings

Every value that changes how the engine behaves is a **setting**: declared once in the code,
with its default, its bounds, its unit, a description, the places it may come from, who may
change it in a shipped game, and when a new value takes effect. Nothing is hard-coded: if a
value matters, it is a setting, and this page lists them.

## Where a value comes from

A setting takes its value from the strongest place that gives one. From the weakest to the
strongest:

| Source | Where it lives | Who writes it |
|--------|----------------|---------------|
| default | the code of the engine or of the module | nobody: it is the declaration |
| project | `settings/project.toml` | the author |
| platform | `settings/platforms/<name>.toml`, when its conditions hold on the machine | the author |
| scene | the root document of the scene of a world (settings per world only) | the author |
| user | the file of the player, `settings.json`, and one file per user profile | the player, through the game or by hand |
| session | the command line, the tools, the editor; lost when the program closes | whoever runs the program |

A stronger source never refuses a weaker one: a value written in a weaker source is kept,
masked, and the answer says what masks it. It takes effect again as soon as the stronger value
is removed.

A setting says which sources it accepts. In a shipped game, only the settings declared for the
player can be changed, and only through the user and session sources.

## Profiles and platforms

A **profile** is a named set of values, chosen by a **selector**: a quality level, for
instance, chosen in the project, a platform file or by the player. A profile may extend
another one. Profiles are written in `settings/profiles/*.toml` or in the project file, under
`[profiles.<selector>.<name>]`.

A **platform file** applies when its `[match]` conditions hold on the machine: an operating
system, an amount of memory, a number of cores. It may set values and narrow the limits of
the device (`[limits]`). The project lists its platform files in `[platforms] order`; the
later file wins.

## Defaults that follow the machine

A default that depends on the machine (a number of threads, a size of memory) is a **rule** on
the facts of the machine, never a number measured on one computer. In any file, the value
`"auto"` asks for the rule at that position: a platform file can come back to the rule above a
project that fixed a value.

## The files

The files of the author are TOML, one key per line, the full name of each setting in quotes:

```toml
#:schema ../.t3dd/schema/settings.schema.json
format = "t3dd.settings.v1"

[values]
"setting.strict_files" = true
```

The first line names the schema of the settings. The engine writes it into the project, at
`.t3dd/schema/settings.schema.json`; any editor of TOML that reads that line colours,
completes and checks the file as you type. An unknown name, a value of the wrong kind or out
of its bounds is reported with its line and column; with `setting.strict_files` on (in the
CI), it refuses the start.

The file of the player is JSON, so that a shipped game does not carry a TOML reader. It is
written back whole, one key per line; any entry the engine did not apply (an unknown name, a
value refused) is copied back as it was, never lost. A file written by a newer engine is
neither read nor written.

Every write of a file keeps the previous version: a removed line can always be restored.

## On the command line

- `--set name=value` sets a value in the session; `name@world=value` aims at one world.
- `--settings-file path.toml` or `path.json` reads a file into the session.
- `--fact name=value` replaces a fact of the machine, to try another shape of machine.

## User profiles

A game may have several local players, each with a **user profile**. A profile starts from
the accessibility settings of the platform (text size, contrast, reduced motion, captions),
which are written into the profile when it is made and then stay as the person leaves them.
With `setting.user.follow_platform` on, the values the person has not chosen follow the
platform while the game runs; turning it off keeps the values of the moment.

## When a new value takes effect

- **next step**: at the next step of each world, and at the next image of the renderer;
- **reload of a target**: when the named resource, the scene, the module or the program is
  loaded again; until then the setting reports both the running and the waiting value;
- **build**: fixed when the program is built; it is read, never written at run time.

## Reference

The table below is generated from the schema of the settings of the engine; it lists the
settings of the registry itself. Each module adds its own.

<!-- BEGIN GENERATED: settings reference, from the schema; do not edit -->
### `setting`

| Setting | Type | Default | Unit | Scope | Sources | Writer | Takes effect |
|---|---|---|---|---|---|---|---|
| `setting.author_files` | boolean | `true` | — | global | project | author | build |
| `setting.delta_capacity` | integer 64 to 1048576 | `4096` | count(fields) | global | project | author | reload of host |
| `setting.dev_user_dir` | text | rule on os.user_config_dir | — | global | session | author | reload of resource(settings_files) |
| `setting.event_values` | boolean | `true` | — | global | session | author | next step |
| `setting.fact_settle_ms` | integer 0 to 60000 | `2000` | ms | global | project, session | author | next step |
| `setting.facts_override` | text | `""` | — | global | project, session | author | reload of host |
| `setting.file_max_bytes` | integer 65536 to 1073741824 | `16777216` | bytes | global | project, session | author | reload of resource(settings_files) |
| `setting.file_max_depth` | integer 16 to 1024 | `128` | count(levels) | global | project, session | author | reload of resource(settings_files) |
| `setting.freeze_warn_ms` | integer 1 to 60000 | `100` | ms | global | project, session | author | reload of host |
| `setting.list_page_size` | integer 1 to 10000 | `100` | count(entries) | global | project, user, session | player | next step |
| `setting.max_list_items` | integer 1 to 1048576 | `1024` | count(items) | global | project | author | next step |
| `setting.max_profile_depth` | integer 1 to 64 | `8` | count(profiles) | global | project | author | reload of resource(settings_files) |
| `setting.max_text_bytes` | integer 16 to 1048576 | `4096` | bytes | global | project | author | next step |
| `setting.profile_limit_policy` | one of `"clamp"`, `"refuse"` | `"clamp"` | — | global | project, session | author | reload of resource(settings_files) |
| `setting.queue_capacity` | integer 16 to 65536 | `1024` | count(entries) | global | project, session | author | reload of host |
| `setting.schema_directive` | boolean | `true` | — | global | project | author | next step |
| `setting.strict_files` | boolean | `false` | — | global | project, session | author | reload of resource(settings_files) |
| `setting.suggestion_max_distance` | integer 0 to 8 | `2` | count(edits) | global | user, session | player | next step |
| `setting.suggestions` | integer 0 to 16 | `3` | count(names) | global | user, session | player | next step |
| `setting.unreadable_user_file_suffix` | text, 1 to 32 characters | `".unreadable"` | — | global | project | author | next step |
| `setting.user_file` | text | rule on os.user_config_dir | — | global | project, session | author | reload of host |
| `setting.user_save_delay_ms` | integer 0 to 60000 | `500` | ms | global | project, user, session | player | next step |

- `setting.author_files`: Whether this build reads and edits the files of the author, in TOML. Off in a shipped game, which reads only its cooked table and the file of the player. Default from measure: bench/resultats/P1/prep-reglages-formats.json.
- `setting.delta_capacity`: The fields of a version a buffer of one world holds without growing. Default from to_measure: bench/reglages, scenario profile.
- `setting.dev_user_dir`: The folder, in the storage of the user, that holds one file of the user per project for a host of development, never inside the project. Empty when the system gives no folder of configuration. Default from fact: os.user_config_dir: outside the project, one file per project.
- `setting.event_values`: Whether `setting.changed` carries the former and the new value of a scalar. Default from reasoning: a client that follows the changes need not read each value again.
- `setting.fact_settle_ms`: How long a fact that gives means back must stay before it applies; a fact that takes means applies at once. Default from to_measure: prep-ordonnanceur, part E.
- `setting.facts_override`: A file of facts read instead of the machine (tests, another shape of machine); empty to read the machine. Default from reasoning: the facts are read on the machine unless a file is given.
- `setting.file_max_bytes`: The most bytes of a file of settings, checked before its text is parsed. Default from reasoning: a file of the player holds some hundreds of settings, tens of kibibytes; 16 MiB is past any file of settings and keeps a task from parsing without end.
- `setting.file_max_depth`: The most objects and lists nested in a file of settings, checked before any value is read. Default from standard: the depth serde_json accepts by default, 128, with which the commands read their arguments.
- `setting.freeze_warn_ms`: Past this time, the journal names the slow steps of the freeze of the registry. A threshold of warning, not a budget. Default from reasoning: what a person perceives as immediate.
- `setting.list_page_size`: The entries of a page of `setting.list` and `setting.search` when a call gives no limit. Default from reasoning: a page an agent reads in one call without filling its context.
- `setting.max_list_items`: The longest list a setting holds; a longer list is data, not a setting. Default from reasoning: past a thousand items a list is data, not a setting.
- `setting.max_profile_depth`: The longest chain of parents of a profile. Default from reasoning: past eight parents an author no longer reads a chain.
- `setting.max_text_bytes`: The longest text a setting holds; a longer text is data, not a setting. Default from standard: PATH_MAX of Linux, 4096 bytes: the longest path of the systems aimed at.
- `setting.profile_limit_policy`: What happens to a value of a profile beyond a limit of the device: brought to the limit with a warning, or refused. Default from reasoning: a profile written for a big machine stays usable on a small one, and says so.
- `setting.queue_capacity`: The entries that wait for the settings task between two service batches (facts, reloads); past it a caller is told to wait. Default from to_measure: bench/reglages, scenario burst.
- `setting.schema_directive`: Whether a file of settings the engine writes names its schema on its first line, so that any editor of TOML colours, completes and checks it. Default from reasoning: one line of comment gives the schema to any editor of TOML.
- `setting.strict_files`: Whether a wrong line of a file of settings refuses the start. Off for a game, which starts on the other lines; the CI turns it on with `--set`. Default from reasoning: a game must not refuse to start for one wrong line; the CI must refuse it.
- `setting.suggestion_max_distance`: How many edits of one letter still make a name a typo of another. Default from reasoning: one forgotten letter and one swap of two neighbours.
- `setting.suggestions`: How many names close to an unknown name an answer proposes, at most. Default from reasoning: enough for a typo and a rename, read at a glance.
- `setting.unreadable_user_file_suffix`: What an unreadable file of the user is renamed with, before the date: it is set aside, never read again, never removed. Default from reasoning: the name of a file set aside says why: never read again, never removed.
- `setting.user_file`: The file of the player, a path in the storage of the user, in JSON. Empty when the system gives no folder of configuration: nothing of the player is then written. Default from standard: the folder of configuration of the user each system defines (Application Support on macOS, the known folder APPDATA on Windows, XDG_CONFIG_HOME of the XDG Base Directory specification on Linux).
- `setting.user_save_delay_ms`: How long a profile of the player stays unchanged before its file is written: a slider dragged writes once, at the end of the gesture. Default from to_measure: bench/reglages, scenario burst.

### `setting.user`

| Setting | Type | Default | Unit | Scope | Sources | Writer | Takes effect |
|---|---|---|---|---|---|---|---|
| `setting.user.follow_platform` | boolean | `false` | — | user | platform, user, session | player | next step |

- `setting.user.follow_platform`: Whether the settings of a profile that start from the facts of accessibility of the platform follow them while the person has chosen nothing. Off, they are written into the profile when it is made, then stay as they are. Default from reasoning: a value of accessibility that changes alone during a game surprises: the platform gives the starting values, then the person decides.

<!-- END GENERATED: settings reference -->

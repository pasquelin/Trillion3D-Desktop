# Workspace tools

Two tools help you work on the engine's own workspace: `cargo xtask`, which times builds
and checks the crate graph and the benches, and `tools/check.sh`, which runs every check of
the workspace in one go.

| Tool | What it is for |
|------|----------------|
| `cargo xtask build-time` | time a build of the workspace, four ways, and write a JSON result |
| `cargo xtask build-time series` | run one measure alone on a quiet machine, and write it with the conditions it ran in |
| `cargo xtask bench-check` | check the projects of `bench/`, outside the workspace |
| `cargo xtask crate-graph` | check the rules the crates keep between them: layers and cycles, modules, features tied to a platform, refused dependencies, the graph of each game, one stable compiler |
| `cargo xtask features-list` | print the features a system may turn on, for the steps that build with every feature |
| `cargo xtask target-check` | compile crates for the phone and web targets |
| `tools/check.sh` | run every check of the workspace: format, lints, tests, documentation, rules, licences, crate graph, release build |

Run every command from the root of the workspace.

## `cargo xtask`

`xtask` is a small Rust crate of the workspace. Its one dependency is `bench-runner`
(`bench/shared`), the machine side of the benches, which its series takes. Neither is built
by a plain `cargo build`, so they never take part in the build they time.

```
cargo xtask help
cargo xtask build-time <cold|incremental|no-change|fresh-tree> [options] [-- <cargo build arguments>]
cargo xtask build-time series <name> <measure> [options] [-- <cargo build arguments>]
cargo xtask bench-check [--project <DIR>]...
cargo xtask crate-graph
cargo xtask features-list [--platform <macos|linux|windows>]
cargo xtask target-check <socle|web>
```

Every command runs without interaction. The measures and the checks answer in JSON on
standard output. The help is text. Progress, warnings and errors go to standard error.

| Exit status | Meaning |
|-------------|---------|
| `0` | success |
| `1` | the command ran and failed, or `crate-graph` found a violation |
| `2` | the command line was not understood, or what its options ask cannot be (a measure: see [When a measure refuses to run](#when-a-measure-refuses-to-run)) |
| `3` | the command refused to run; the reason ends the message (a series, see [Run a series](#run-a-series-build-time-series); a measure whose build directory another measure holds) |

The benches of `bench/` exit with the same statuses.

`--help` and `-h` also print the help. They work as the first argument, after
`crate-graph`, and after the name of a measure.

## Time a build: `build-time`

`build-time` runs `cargo build` several times on a copy of the workspace and reports the
median time. It never builds in your working tree.

### The four measures

| Measure | What each trial times |
|---------|-----------------------|
| `cold` | a build that starts from an empty build directory |
| `incremental` | a build after a one-line change in a leaf crate |
| `no-change` | a build right after a build, with nothing changed |
| `fresh-tree` | the first build of a working tree just made, at a path of its own, after an untimed preparation chosen by `--seed` |

```
cargo xtask build-time cold
cargo xtask build-time incremental
cargo xtask build-time no-change
cargo xtask build-time fresh-tree --seed none
```

The result goes to standard output. To keep it in a file:

```
cargo xtask build-time cold --output results/cold.json
```

### Options

| Option | Meaning | Default |
|--------|---------|---------|
| `--trials <N>` | number of timed builds, a whole number, at least 1 | `5` |
| `--profile <NAME>` | Cargo profile of the measured build | `dev` |
| `--modified-crate <NAME>` | crate changed before each trial; `incremental` only | `t3dd_engine` |
| `--allow-dependents` | accept a modified crate that other crates depend on; `incremental` only | off |
| `--seed <none\|clone:<DIR>\|wrapper>` | what prepares each tree of `fresh-tree`, untimed: nothing; the build directory `<DIR>` of a tree already built, cloned into the new tree; or a compiler wrapper with a cache, which the priming build fills (give it after `--`: `--config build.rustc-wrapper=<program>`). `fresh-tree` only | `none` |
| `--cargo-color <never\|always\|auto>` | the color Cargo writes the timed builds in | `never` |
| `--trial-timeout-seconds <N>` | longest time of a timed build; a build past it is stopped, with what it started, and the measure fails: a build stopped gives no figure. `0` for none | `0` |
| `--build-dir <DIR>` | where the measure copies and builds the workspace | `<target directory>/xtask/build-time` |
| `--keep-build-dir` | keep the directory of the measure when it ends | off |
| `--output <FILE>` | write the result to a file instead of standard output | standard output |

Notes on the options:

- Write an option as `--name value` or `--name=value`. A value that starts with `-` must
  use the second form: `--output --release` is read as a forgotten value.
- An option may be given once. A value may not be empty.
- `--modified-crate` and `--allow-dependents` are refused but with `incremental`, `--seed`
  but with `fresh-tree`.
- `--color` is refused after `--`: the measure sets the color of the timed builds, with
  `--cargo-color`, so that the color of your terminal or of the CI never changes what is
  timed.
- A path option that contains the label `<home>` is refused. See
  [Replay a measure](#replay-a-measure).
- Everything after a lone `--` goes to the measured `cargo build`:

```
cargo xtask build-time cold --trials 3 -- --locked
```

### What a measure does

1. It loads the workspace and checks that it can run, before it builds anything. See
   [When a measure refuses to run](#when-a-measure-refuses-to-run).
2. It takes the lock on the build directory, then reads where and on what it runs: the
   commit, the machine, the toolchain. It prints a warning if the machine runs on battery
   or in its low-power mode, and goes on.
3. It copies what git tracks or would track into its own directory. Files that git
   ignores are left out. Your working tree is only read, never written, whether the
   measure ends, fails or is interrupted.
4. It runs one **priming build**. It is announced and **not timed**. It lists the units
   Cargo compiles, downloads the dependencies, and puts the first trial in the same
   conditions as the next ones. Cargo writes there each command of the compiler, from
   which the tool reads the linker the build links with.
5. For `incremental`, it runs a second untimed build that adds a small function, the probe,
   to the modified crate. Before each trial, it changes the one line of that function.
   Every trial then times the same change.
6. It runs the trials. Before each one it sets the copy up, untimed: for `cold` it empties
   the build directory; for `fresh-tree` it copies the workspace to a new path,
   `fresh/<trial>/`, and prepares it as `--seed` says. Only the `cargo build` itself is on
   the clock. A `fresh-tree` tree is deleted after its trial.
7. After each trial it checks what the build compiled, untimed. See
   [What is checked after each trial](#what-is-checked-after-each-trial).
8. It reads the thermal state of the machine before the first trial and after the last.
9. It writes the result, then deletes its directory unless you passed `--keep-build-dir`.

The measured build is the one you would type, pointed at the copy:

```
cargo build --profile <profile> --manifest-path <copy>/Cargo.toml --target-dir <target> --config build.build-dir="<target>" --color <color> <your cargo arguments>
```

It runs from the workspace root, so Cargo reads the same configuration it reads for your
own builds. Cargo is not asked for machine-readable messages during a trial, since they
would cost time.

Progress goes to standard error, one line per step, and each trial is announced with its
time when it passes its check.

### What is checked after each trial

A trial must have done the work its measure is about. The tool tells what a build
compiled from the files Cargo rewrote for each unit.

| Measure | A trial passes when |
|---------|---------------------|
| `cold` | every unit of the priming build was compiled |
| `no-change` | no unit was compiled |
| `incremental` | the modified crate was compiled, and nothing else, except the crates that depend on it when `--allow-dependents` is given |
| `fresh-tree` | with `--seed none`, every package of the priming build was compiled. With another seed, any work passes: the trial says which packages it compiled |

A trial that does other work stops the measure and names the units. Nothing is published
from it. For `fresh-tree`, what a trial compiled is read from its log, the packages Cargo
says it compiles: the tree of a trial is new, and its files have no earlier version to
compare.

### When a measure refuses to run

A measure stops and tells you what to do. These refusals come from its options, and exit
with status `2`, as an option not understood, for a measure alone as for a series; another
measure holding the same build directory exits with status `3`, its reason
`build_directory_in_use` at the end of the message. The refusals are:

| Refusal | What to do |
|---------|------------|
| the crate named by `--modified-crate` is not a member of the workspace | name a member |
| the modified crate has dependents | name a leaf crate, or pass `--allow-dependents` to time the rebuild of its dependents too |
| the modified crate is not built by a plain `cargo build` | name a crate the measured build covers, or pass arguments after `--` that build it |
| the modified crate has no library or binary target | name another crate |
| the priming build did not build the modified crate | change `--modified-crate` or the cargo arguments |
| the priming build built nothing | fix the cargo arguments |
| the build directory holds files and no measure created it | remove it, or choose another `--build-dir` |
| git tracks or lists files under the build directory | choose another `--build-dir`: a measure deletes what it creates there |
| the build directory is in a git work tree that does not ignore what a measure writes | add a `.gitignore` that holds `*`, or empty the directory, or choose another `--build-dir` |
| `--build-dir` is the workspace root | name a directory of its own |
| `--build-dir` names a file, or goes through one, or is not text (status `2`: an option to correct) | name a directory, written as text |
| `--output` names a directory, no file, or a file inside the build directory | write the result elsewhere |
| the working tree holds an entry that is not a regular file, such as a link | the copy carries regular files only |
| `--seed clone:<DIR>` names no directory | name the build directory of a tree already built |
| `--seed clone:<DIR>` holds the directory of the measure, or lies in it (`clone:target`, for example): the measure deletes that directory when it starts, and makes its trees there | name a build directory elsewhere |
| `--seed wrapper` and no compiler wrapper given | give one after `--` (`--config build.rustc-wrapper=<program>`), or by `RUSTC_WRAPPER` |
| `--color` after `--` | give the color of the timed builds with `--cargo-color` |
| `-q` or `--quiet` after `--`, alone or among other short options (`-vq`): it would silence the log the measure reads (the packages each build compiles, the linker) | leave it out |
| another measure holds the same build directory | wait for it, or choose another `--build-dir` |

### The build directory, the logs and the lock

The measure works in `<build directory>/<measure>/`, for example
`target/xtask/build-time/cold/`. It holds a marker file, the copy of the workspace
(`workspace/`), the build output (`target/`) and the logs (`logs/`).

- A directory is taken over only if it is empty or holds the marker. Anything else is
  refused.
- A build directory the tool creates, or finds empty, receives a `.gitignore` that holds
  `*`.
- The logs are one file per build: `priming.log`, `priming.json`, `probe.log` for
  `incremental`, and `trial-1.log`, `trial-2.log` and so on. They hold what Cargo printed
  on its error stream.
- When a build fails, the error shows the last 20 lines of its log and names the file.
- When a measure fails, it deletes the copy and the build output and **keeps the logs**.
  The last progress line says where they are. With `--keep-build-dir`, nothing is deleted.
- When a measure succeeds, it deletes its whole directory, logs included, unless you
  passed `--keep-build-dir`. If the directory cannot be deleted, you get a warning and the
  result is still written.
- A lock file in the build directory keeps two measures apart. A second measure in the
  same build directory is refused. The system releases the lock when the process ends,
  however it ends. Measures with different `--build-dir` values do not share a lock, but
  see [When a figure can be published](#when-a-figure-can-be-published).
- With `--output`, the file is written beside its place and then moved, so it holds either
  what it held before or the whole result. If it cannot be written, the result is printed
  on standard output and the command fails.

### The result: `t3dd.build-time.v2`

The result is one JSON document. A program that reads it should check `format` first.
Version 2 adds, to the fields of version 1, the linker the build links with
(`toolchain.linker`, `linker_program`, `linker_source`), `parameters.cargo_color` and
`parameters.trial_timeout_seconds`, the measure `fresh-tree` and its `parameters.seed`.
The results of version 1, published before, stay as they are.

The example below shows the shape only. Its values are placeholders, shortened, and not a
measure.

```json
{
  "format": "t3dd.build-time.v2",
  "measure": "incremental",
  "command": "cargo xtask build-time incremental --trials=5 --profile=dev --modified-crate=t3dd_engine --cargo-color=never --trial-timeout-seconds=0 --build-dir=target/xtask/build-time",
  "measured_command": "cargo build --profile dev --manifest-path ... --target-dir ... --config ... --color never",
  "paths_relative_to": "workspace root",
  "date": "2000-01-01T00:00:00Z",
  "commit": "0000000000000000000000000000000000000000",
  "tree_changes": [ { "path": "...", "fingerprint": "fnv1a-64:0000000000000000" } ],
  "machine": {
    "model": "...", "chip": "...", "architecture": "...", "logical_cpus": 0,
    "memory_bytes": 0, "system": "...", "system_version": "...",
    "power_source": "mains", "low_power_mode": false, "energy_mode_setting": "..."
  },
  "toolchain": {
    "cargo": "...", "compiler": "...", "host": "...", "llvm": "...",
    "linker": "...", "linker_program": null, "linker_source": "system", "c_compiler": "..."
  },
  "environment": { "CARGO_HOME": "<default>" },
  "cargo_configuration_files": [
    { "path": ".cargo/config.toml", "in_commit": true, "fingerprint": "fnv1a-64:0000000000000000" }
  ],
  "parameters": {
    "trials": 5, "profile": "dev",
    "modified_crate": "t3dd_engine", "modified_file": "...",
    "modified_crate_dependents": [], "allow_dependents": false,
    "cargo_color": "never", "trial_timeout_seconds": 0,
    "keep_build_directory": false, "build_directory": "...", "cargo_arguments": []
  },
  "workspace": { "members_total": 0, "members_built": 0, "units": 0 },
  "trials": [
    { "seconds": 0.000000, "compiled_units": 0, "rebuilt_units": ["..."] }
  ],
  "thermal_state": { "before_trials": ["..."], "after_trials": ["..."] },
  "seconds": { "median": 0.000000, "min": 0.000000, "max": 0.000000 }
}
```

#### Fields

| Field | Meaning |
|-------|---------|
| `format` | the name and version of the format: `t3dd.build-time.v2` |
| `measure` | `cold`, `incremental`, `no-change` or `fresh-tree` |
| `command` | the command that asks for the same measure again, every option spelled out, written as `cargo xtask ...`. The output file is left out. See [Replay a measure](#replay-a-measure) |
| `measured_command` | the `cargo build` command that was timed, written as `command` is (quoted for a POSIX shell, the temporary folder through its variable). For `fresh-tree`, the command of trial 1: each trial builds a tree of its own |
| `measured_command_tree` | **`fresh-tree` only**: where each trial builds, an object of two paths, `workspace` (`.../fresh/<n>/workspace`) and `target` (`.../fresh/<n>/target`), under the directory of the measure, `<n>` the number of the trial; the home directory written `<home>` |
| `paths_relative_to` | what the paths of the result are relative to: `workspace root` |
| `date` | when the measure started, in UTC, RFC 3339 to the second (`2026-11-20T01:30:00Z`) |
| `commit` | the commit checked out |
| `tree_changes` | the paths that differ between the working tree and the commit, empty for a committed tree. Each one has a `path` and a `fingerprint` of its content, or `null` for a path that is not a file |
| `machine` | the machine, see below |
| `toolchain` | the tools that built the workspace, see below |
| `environment` | the environment variables that are set and that change what a build does or how long it takes. This covers the variables Cargo, the compiler, the linker and the C compiler read, among them `CARGO_BUILD_*`, `CARGO_PROFILE_*`, `CARGO_TARGET_*`, `RUSTFLAGS`, `RUSTC_WRAPPER` and `CI`. A variable that is not set is not listed |
| `cargo_configuration_files` | each Cargo configuration file merged for a build of the workspace: its `path`, whether the commit holds it (`in_commit`), and a `fingerprint` of its content. The content itself is not recorded |
| `parameters` | what the measure was asked, see below |
| `workspace` | `members_total`: members of the workspace. `members_built`: members the measured build covers. `units`: units of a full build |
| `trials` | one object per trial, in order, see below |
| `thermal_state` | what the system printed about the machine's thermal state, as lines of text, before the first trial (`before_trials`) and after the last (`after_trials`). `null` where it is not read |
| `seconds` | `median`, `min` and `max` of the trials, in seconds |

`machine`:

| Field | Meaning |
|-------|---------|
| `model`, `chip` | the model and the processor, `null` if unknown |
| `architecture` | the CPU architecture the tool was built for |
| `logical_cpus` | number of logical CPUs, `null` if unknown |
| `memory_bytes` | memory in bytes, `null` if unknown |
| `system` | the operating system |
| `system_version` | its version and build, `null` if unknown |
| `power_source` | `mains`, `battery`, or the name the system gives; `null` if unknown |
| `low_power_mode` | `true` when the system's low-power mode is on, `null` if unknown |
| `energy_mode_setting` | the setting that selects the energy mode, as the system prints it, `null` if unknown |

`toolchain`: `cargo` is the Cargo version line. `compiler` is the first line of the Rust
compiler's version, `host` its host target and `llvm` its LLVM version. `c_compiler` is the
first line of the version of the system C compiler. A fact that cannot be read is `null`,
never guessed.

The linker is the one the build links with, read from the commands of the compiler the
priming build ran: the last `-C linker=` the compiler receives, wherever it came from.

| Field | Meaning |
|-------|---------|
| `linker` | the first line of the linker's version; the system linker's when no `-C linker=` is given |
| `linker_program` | the program named by `-C linker=`; `null` for the system linker |
| `linker_source` | where it comes from: `system`, `CARGO_ENCODED_RUSTFLAGS`, `RUSTFLAGS`, `CARGO_TARGET_<TARGET>_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`, `CARGO_TARGET_<TARGET>_LINKER`, `--config` (an argument of the measured build that gives this same linker), or `configuration file of Cargo`. `<TARGET>` is the target `--target` gives after `--`, else `CARGO_BUILD_TARGET`, the host otherwise. A `--config` counts when it gives the same program, or, for a path, its end: Cargo makes a relative path absolute, and a string of TOML doubles its backslashes. The commands are read as Cargo writes them on the system: quoted for a POSIX shell, or by the rules of Windows |

`parameters`:

| Field | Meaning |
|-------|---------|
| `trials`, `profile` | the options of the same names |
| `modified_crate`, `modified_file` | the crate modified and the source file that received the probe, relative to the workspace root. **`incremental` only** |
| `modified_crate_dependents` | the members that depend on the modified crate and that the build covers. **`incremental` only** |
| `allow_dependents` | the option of the same name. **`incremental` only** |
| `seed` | the option of the same name, the home directory written `<home>`. **`fresh-tree` only** |
| `cargo_color` | the color of the timed builds |
| `trial_timeout_seconds` | the longest time of a timed build, `0` for none |
| `keep_build_directory` | the option of the same name |
| `build_directory` | the build directory, relative to the workspace root when it lies under it |
| `cargo_arguments` | the arguments given after `--` |

Each object of `trials`:

| Field | Meaning |
|-------|---------|
| `seconds` | the time of the build, to the microsecond |
| `compiled_units` | number of units the build compiled. For `cold`, it is every unit |
| `rebuilt_units` | the labels of the units the build compiled. Not written for `cold` nor `fresh-tree`. For `no-change` it is always empty |
| `compiled_packages` | the packages the build compiled, as its log names them. **`fresh-tree` only**, in place of the two above |

#### How the median is taken

The trials are sorted by time. With an odd number of trials, the median is the middle one.
With an even number, it is the mean of the two middle ones. It is never the best trial.
`min` and `max` are the shortest and the longest.

#### Labels in a result

A result is meant to be committed, so it must not carry the name of the person who ran it
or the place of their files. Three labels stand in for those:

| Label | Stands for |
|-------|------------|
| `<home>` | your home directory, wherever a path of the result would show it |
| `<cargo home>` | the home of Cargo, in the path of a configuration file kept there |
| `<default>` | the value of `CARGO_HOME` in `environment` when it is the default place, the `.cargo` directory of your home directory |

### Replay a measure

The `command` field is the command to run from the workspace root. It spells out every
option, so a replay does not depend on today's defaults. The output file is not part of
it, so a replay never overwrites the result it replays.

1. Copy the `command` value.
2. If it contains `<home>`, replace each one with your home directory. The tool refuses a
   path option that still holds the label.
3. Run it from the workspace root, on the same commit.

To compare, also look at `tree_changes`, `toolchain`, `environment` and
`cargo_configuration_files`: a different fingerprint means a different input.

The command is quoted for a POSIX shell. A path under the system's temporary folder is
written through its variable (`"${TMPDIR:-/tmp}"/...`; on macOS the fallback is the
user's own temporary folder), so the line still runs once its personal paths are hidden.

### When a figure can be published

A figure is only worth publishing if it was timed under the right conditions:

- the machine runs on **mains power**;
- it is in its **highest-performance energy mode**;
- **nothing else is compiling**, and nothing else is running that weighs on the machine;
- **one measure at a time** runs on the machine, including measures in other build
  directories;
- the working tree is **committed**: `tree_changes` is empty.

The tool records these conditions in the result, but does not enforce all of them:

| Condition | What the tool does |
|-----------|--------------------|
| mains power | records `power_source`; prints a warning before the measure if it is not mains, and goes on |
| highest-performance energy mode | records `energy_mode_setting`; prints a warning if the low-power mode is on, and goes on. It does not check that the highest-performance mode is the one in use |
| nothing else running | not checked. `thermal_state` shows whether the system recorded a thermal warning |
| one measure at a time | only measures in the same build directory are refused, by the lock |
| committed tree | records `tree_changes`; no warning, no refusal |

Do not publish a figure whose result does not meet them. A series
([Run a series](#run-a-series-build-time-series)) enforces what the measure alone does not:
one bench at a time on the machine, nothing compiling, a committed tree, a quiet machine,
and it records the load and the thermal pressure before and after.

## Run a series: `build-time series`

A series runs one measure **alone on a quiet machine**, and writes its result with the
conditions it ran in. It is the command of the build-time bench: published figures come
from a series, never from a plain `build-time` run.

```
cargo xtask build-time series <name> <cold|incremental|no-change|fresh-tree> [options] [-- <cargo build arguments>]
```

```
cargo xtask build-time series moteur-cold cold
cargo xtask build-time series socle-incremental incremental --modified-crate t3dd_base --allow-dependents
cargo xtask build-time series exemple-cold cold -- --package p0-profilage --features instrumentation
```

`<name>` is the name of the files of the series: a file name, without a separator. The
options are those of the measure, but `--output`, plus these:

| Option | Meaning | Default |
|--------|---------|---------|
| `--results-dir <DIR>` | folder of the files of the series; it must be one git ignores, or outside the repository | `bench/resultats/brut/temps-de-build/<date>/` |
| `--trial` | a trial: it proves the series runs and is not a measure. No wait; a tree with changes and a compiler running are accepted, and listed | off |
| `--load-limit-percent <auto\|N>` | total load of the other programs under which the series starts, in percent of one core. `auto` is the rule on the levels of cores of the machine: one core for each logical core of every level but the fastest, one core on a machine of one level. On a chip of 8 performance and 4 efficiency cores, `auto` gives 400. On the systems of Apple, the levels are read from `hw.nperflevels`. On Linux, by the type of each core where the system gives it, otherwise by steps of highest frequency (values within 10 % one level), online cores only. On Windows and elsewhere, the levels are not read: one level, so 100 | `auto` |
| `--wait-limit-seconds <N>` | longest wait for that; past it, the series starts and its result says the machine was not at rest | `600` |
| `--poll-seconds <N>` | pause between two looks at the load, at least 1 | `10` |
| `--allow-compilers` | a compiler or Cargo running does not stop the series; the result says so | off |
| `--compilers <a,b>` | programs that stop a series unless allowed | `rustc,cargo,clippy-driver` |
| `--tools <a,b>` | programs that always stop a series: another bench | `xtask` |
| `--listed-processes <N>` | busiest programs written in the conditions | `7` |
| `--thermal-pressure-limit <N>` | highest thermal pressure (0 is nominal) a machine at rest may show before and after. On macOS, the level the system publishes, 0 to 4. On Linux and Android, 1 when a thermal zone of `/sys/class/thermal` reaches the lowest of its `passive` trip points, 0 otherwise; a zone counts only when a cooling device is bound to one of its passive points at least (a file `cdev<m>_trip_point` of the zone holds the number of the point), and it is then compared to its lowest passive point, bound or not (on ARM, the first passive point starts the power regulator of Linux and has no device bound to it; the next has one). A zone with no device bound to any of its passive points, as on the package zone of Intel processors, gives thresholds of alert and is left aside. A reading that fails (on macOS, or on Linux and Android when no temperature of such a zone reads) leaves the machine not at rest. On Windows and every other system, or on Linux and Android without such a zone, the pressure is not read: the result says so in `not_read`, and the machine is not held to be busy for it | `0` |

These settings of the machine are the same as those of the benches, with the same defaults;
a bench outside the workspace reads them from its `T3DD_BENCH_*` variables. A series refuses
those variables: give the options.

What a series does, in order:

1. It reads its arguments and settings, and checks the measure as the measure checks itself
   (the modified crate, the build directory, the seed, the cargo arguments). Each of these
   stops it with status `2`, before any lock, any wait and any file written:
   - a command line or a setting it does not understand;
   - any refusal of the measure listed in
     [When a measure refuses to run](#when-a-measure-refuses-to-run) that comes from its
     options (a crate that is not a member, `--seed wrapper` without a wrapper, a seed that
     holds the directory of the measure, `-q` after `--`...), with the same status `2` as
     for a measure alone;
   - a `T3DD_BENCH_*` variable set in the environment: a series reads its settings from its
     options only. The message names the option that replaces each one (`--poll-seconds`
     for `T3DD_BENCH_POLL_SECONDS`, and so on); unset the variable.
     `T3DD_BENCH_COOLDOWN_SECONDS`, the pause after the builds of a bench, which a series
     does not make, is left alone.
2. It refuses (status `3`) a file of the series that exists already, and a results folder
   that git sees: the measure copies the tree as git sees it, and would copy the results.
3. It takes the **lock of the machine**, shared by every bench: the file `t3dd-bench.flock`
   in the system's temporary folder (`TMPDIR` on macOS and Linux, the user's temporary
   folder on Windows). It refuses when another bench, a compiler (unless allowed) runs, or
   when the working tree has changes. Two runs exclude each other when they see the same
   temporary folder: leave `TMPDIR` as the system sets it.
4. It waits for a quiet machine, then refuses again what step 3 refuses. There is no pause
   before the wait: no build comes before it.
5. It reads the conditions of the machine, runs the measure in the same process, and reads
   the conditions again.
6. It reads the commit, the tree and the programs again. If something changed, the result
   is set aside.
7. It writes `<name>.json` and `<name>.log`, and answers with the path of the result: from
   the root of the repository when it lies under it, its personal paths hidden otherwise.

| File | What it holds |
|------|---------------|
| `<name>.json` | the result of the series: format `t3dd.bench-run.v1`. It holds the command that runs the series again (every option and every setting of the machine spelled out; `--results-dir` only when it was given, so that a replay into the default folder takes a folder of a new date and is never refused with `result_exists`), whether the machine was at rest and why not, what the system does not give (`not_read`: a thermal pressure not read, and on which system), the settings in force (with the levels of cores read), the conditions before and after (load, thermal pressure and how it was read, power, energy mode, busiest programs), the date in UTC (RFC 3339), and, in `result`, the result of the measure in `t3dd.build-time.v2` |
| `<name>.log` | what the measure said while it ran |
| `<name>.failed.json` | the result set aside, when the measure failed or something changed during the series |

Every file has the home directory written `<home>`, the user's name `<user>` and the
system's temporary folder `<temp>`. In the command of the series, a path under the temporary
folder is written through its variable, and a word that holds the home or the user's name is
quoted: no label stands bare where a shell would read it. Nothing is ever written over a file.

| Exit status | Meaning |
|-------------|---------|
| `0` | measured |
| `1` | the measure failed, or its result was set aside |
| `2` | a command line or a setting not understood, a refusal of the measure from its options, or a `T3DD_BENCH_*` variable set; always before any lock |
| `3` | refused; the reason ends the message: `machine_locked`, `compiler_running`, `tree_changed`, `result_exists`, `results_dir_seen_by_git`, `load_unreadable`, `build_directory_in_use` |

A series stopped by Ctrl-C gives the status of the system, and the system releases the lock.
The timed build stays in the group of processes of the series, so Ctrl-C reaches Cargo and
the compilers too. A trial past `--trial-timeout-seconds` is stopped with every process it
started: they are read from the list of processes, frozen, then stopped together.

To publish a result, take it from its folder and commit it under `bench/resultats/P1/`.

### Measure more of the build

- **The unification of the features of the dependencies.** Pass `-- --timings` to the
  measured build: Cargo writes a report of each unit, which shows a dependency compiled
  several times with different features.
- **The `wild` linker, on Linux only.** `wild` (Apache-2.0 OR MIT) is an option, never a
  default and never in the CI. Install it yourself, then give it to the measured build:
  `-- --config 'target.x86_64-unknown-linux-gnu.linker="clang"' --config
  'target.x86_64-unknown-linux-gnu.rustflags=["-C","link-arg=--ld-path=wild"]'`. The
  result names the program the compiler links with (`toolchain.linker_program`, here the C
  compiler that drives `wild`) and keeps the arguments of the measured build
  (`parameters.cargo_arguments`). These series are written without being measured until a
  Linux machine runs them.
- **A cache shared between working trees.** The measure `fresh-tree` times the first build
  of a new working tree, with no seed, with a build directory cloned from a tree already
  built (`--seed clone:<dir>`), or with a compiler wrapper whose cache a first build filled
  (`--seed wrapper`, the wrapper given by `-- --config build.rustc-wrapper=<program>`).
  A clone copies a link of the build directory as a link; on Windows, making one may need
  the developer mode, and the clone fails without it. This has not been run on Windows yet.

## Check the benches: `bench-check`

```
cargo xtask bench-check
cargo xtask bench-check --project bench/prep-ecs
```

The projects under `bench/` are outside the workspace: each has its own `[workspace]`, and
no step of the workspace reaches them. `bench-check` checks each one, or those named with
`--project`. A member of a workspace of `bench/` (a folder that the `members` of the nearest
`[workspace]` above it lists, as the leaves of `prep-commandes-compilation/leaves`) is
checked with its workspace, not once more on its own: its lints are read from its manifest
and refused as a project's would be, and the refusal names the member. For each project:

1. its format (`cargo fmt --check`);
2. the lints its manifest declares, since a project outside the workspace does not inherit
   them. Refused: a `[lints.cargo]` table without `unused_dependencies = "deny"`
   (`bench-lint-missing`), and a lint of `[lints.rust]` or `[lints.clippy]` less strict than
   the same lint of the root `[workspace.lints]`, or missing (`bench-lint-weaker`). A
   refused project is not built;
3. its dependencies, read with `--locked`;
4. its lints, warnings refused in its own code, not in its path dependencies;
5. its tests;
6. its licences, with the root `deny.toml`. The maths library of Trillion3D is left out:
   it is read by a preparatory bench and never part of the engine.

A project that lacks its link to the maths library of Trillion3D (the loops of
`prep-maths`: the bench's command makes the link) has its format checked, then is reported
**not verified**. It does not count as verified and does not fail the check. Any other
failure to read the dependencies fails it.

The answer is JSON on standard output: `verified` (the projects), `unverified` and `failed`
(each a `project` and a `reason`). The exit status is `1` when a project failed. The check
needs `cargo-deny`; `tools/check.sh --cargo-deny-install` prints the command that installs
it. `bench/shared`, the machine side of the benches, is a member of the workspace: the
steps of the workspace check it.

## Check the crate graph: `crate-graph`

```
cargo xtask crate-graph
```

It checks the rules the crates of the workspace keep between them:

- the engine's crates are layered and acyclic, and nothing is taken from outside the
  workspace;
- what a manifest declares about modules and the foundation, in
  `[package.metadata.t3dd]` and `[package.metadata.t3dd.module]`;
- the features a manifest ties to some platforms;
- no member depends on a crate the maintainer refuses, and only `t3dd_math` depends on
  the maths crates;
- every entry of `[workspace.dependencies]` is cited by a design;
- the graph of each game of the workspace;
- no Cargo configuration file replaces crates through its `paths` key;
- one stable compiler for the whole workspace.

Dependencies of every kind are looked at, normal, build and development: a test that
reaches up one layer couples two crates as surely as the library does.

The layer of an engine crate is declared in three places that must agree:

- the table `tools/crates.tsv`, which is the authority;
- the manifest of the crate, in `[package.metadata.t3dd]`, under the key `couche`;
- the generated map `docs/architecture/crates.md`.

A crate may depend on a crate of its own layer or of a lower layer. Engine crates live in
`crates/`. A member that lives elsewhere, such as tooling, has no layer: it may depend on
any engine crate, and no engine crate may depend on it.

The command prints a JSON document on standard output and each violation on standard
error. It exits with `0` when there is no violation and `1` otherwise.

```json
{
  "members": 0,
  "engine_crates": 0,
  "dependencies": 0,
  "games_checked": [],
  "games_absent": ["examples/p1-simulation"],
  "passed": true,
  "violations": [ { "kind": "...", "message": "...", "fields": { "crate": "..." } } ]
}
```

This is the shape only; the values are placeholders.

| Field | Meaning |
|-------|---------|
| `members` | members of the workspace |
| `engine_crates` | members that are engine crates |
| `dependencies` | dependencies the members declare on one another |
| `games_checked` | the games of the workspace whose graph was read |
| `games_absent` | the games the check looks for that are not in the workspace yet |
| `passed` | `true` when there is no violation |
| `violations` | one object per violation: its `kind`, a `message` that says what is wrong, and its `fields`: the crate, the dependency, the key, the file… as they apply |

The games are those of `dev.crate_graph.game_workspaces`, `examples/p1-simulation` by
default. The domains no module may own are those of `dev.crate_graph.socle_domains`: the
domains of the foundation, of the `t3dd` tool and of the tooling. Both take their default
until the settings registry reaches the tooling.

### Violations

| `kind` | What it means | How to fix it |
|--------|---------------|---------------|
| `missing-from-table` | a crate in `crates/` has no line in `tools/crates.tsv` | add its line |
| `missing-from-workspace` | the table lists a crate that is not in `crates/` | remove the line, or add the crate |
| `manifest-disagrees` | the manifest declares another layer than the table, or none | make the manifest match the table |
| `malformed-layer` | the manifest declares a layer that is not a number | write a layer number |
| `map-disagrees` | the map lists the crate in another layer than the table, or not at all | regenerate the map from the table |
| `map-names-unknown-crate` | the map lists a crate the table does not know | regenerate the map from the table |
| `upward-dependency` | a crate depends on a crate of a higher layer | remove the dependency, or move the code the crate needs down |
| `engine-depends-on-tooling` | an engine crate depends on a member outside `crates/` | remove the dependency |
| `path-outside-workspace` | a member depends on a path where no member lives | make that crate a member, or take it from a registry |
| `path-package-outside-workspace` | the lock file lists a package taken from a path that is not a member, by a dependency, a `[patch]` or a `[replace]` | make that crate a member, or take it from a registry |
| `cycle` | crates depend on one another in a circle; the message lists them | break the circle |
| `malformed-metadata` | a key of `[package.metadata.t3dd]` holds a value of another type than it takes | write the value with its type |
| `socle-depends-on-module` | a crate of `kind = "socle"` reaches a crate of `kind = "module"` through its dependencies | the foundation never depends on a module: move the code down, or make it a module |
| `requires-not-a-dependency` | a module `requires` a module whose crate it does not depend on | add the dependency, or remove the module from `requires` |
| `requires-unknown-module` | a module `requires` a module no crate declares | correct the name |
| `domain-owned-twice` | a domain of commands is owned by two modules, or by a module and the foundation | give the domain one owner |
| `public-dep-not-a-dependency` | `public-deps` names a crate the crate does not depend on | correct the list |
| `build-script-unjustified` | a crate of the workspace has a build script and no `build-script = "<design>#<section>"` | write the key, pointing at the section of the design that justifies the script |
| `justification-not-found` | a `build-script` key, or the `design` of a feature tied to a platform, names a file or a section that does not exist | point at an existing design and heading |
| `tool-in-game` | a crate of `kind = "tool"` is in the graph of a game | remove the dependency from the game |
| `editor-module-in-game` | a module whose only host is `editor` is in the graph of a game | remove it from the game, or mark it for development |
| `module-not-on-server` | a module whose `hosts` do not name `server` is in a program built for the server: a program whose graph holds the module `server` | remove it from that program |
| `effects-on-server` | a crate of the visual effects is in a program built for the server | remove it from that program |
| `only-in-widens` | a game keeps a module in more outputs than a module it requires: `all` requiring `test` or `development`, `test` requiring `development` | give both modules the same mark, or widen the one required |
| `default-only-in-invalid` | `default-only-in` is not `all`, `test` or `development` | write one of the three |
| `needs-not-a-fact` | `needs` holds a name that is not the name of a fact: at least two segments joined by `.`, a domain then a name, of lowercase letters, digits and `_`, 64 characters at most | correct the name |
| `mechanic-without-module` | the crate of a game mechanic (`t3dd_camera`, `t3dd_save`, `t3dd_inventory`, `t3dd_dialogue`, `t3dd_quest`, `t3dd_ability`) has no module table | declare it as a module |
| `platform-feature-unknown` | `[package.metadata.t3dd.platform-features]` names a feature the crate does not have | correct the name |
| `platform-unknown` | a feature is tied to a platform other than `macos`, `linux` or `windows` | correct the platform |
| `platform-feature-leaks` | a feature turns on a feature tied to some platforms without being tied to them or fewer | tie it to the same platforms |
| `platform-dependency-leaks` | a crate declares a dependency for more platforms than a feature tied to some platforms it turns on, by its `features` or its default features | declare the dependency under `[target.'cfg(…)'.dependencies]` for those platforms or fewer |
| `refused-dependency` | a member depends on a crate the maintainer refuses (`trillion3d-math`) | remove the dependency |
| `reserved-dependency` | a member other than `t3dd_math` depends on `glam`, `wide` or `ultraviolet` | go through `t3dd_math` |
| `workspace-dependency-uncited` | an entry of `[workspace.dependencies]` is cited by no design, nor by the stack table of a work package whose designs are not validated | remove the entry, or have a design cite it |
| `cargo-paths-override` | a Cargo configuration file, in the workspace, above it or in the home of Cargo, sets the `paths` key | remove the key |
| `second-toolchain-file` | a file other than the root's `rust-toolchain.toml` pins a compiler | remove it |
| `unstable-feature-attribute` | a source of a member turns on a feature of a nightly compiler, `#![feature(…)]`, or under a condition, `#![cfg_attr(<cfg>, feature(…))]` | remove it: the workspace builds with the stable compiler |

The command needs `Cargo.lock`, `tools/crates.tsv`, `docs/architecture/crates.md`, the
designs of `docs/design/` and `docs/regles/04-stack-imposee.md`. If one is missing or
cannot be read, or if no design has the section where dependencies are cited, the command
fails with an error instead of reporting a pass.

The graph of a game is the one Cargo resolves for it on each of the three systems, with
`cargo metadata --locked`: the lock file must be up to date. Cargo resolves the features of
the whole workspace at once, so a dependency another member turns on counts too.

A value given by `--config` on the command line of a build is not seen by the check of the
`paths` key.

### Features tied to a platform

A feature that only one system can build is marked in its crate's manifest, with the
section of a design that justifies it:

```toml
[package.metadata.t3dd.platform-features]
metal-capture = { platforms = ["macos"], design = "docs/design/gpu.md#4.2" }
```

`platforms` takes `macos`, `linux` and `windows`. Every feature without a mark is built and
tested on the three systems. A crate that turns such a feature on through a dependency
declares that dependency for the same systems or fewer:

```toml
[target.'cfg(target_os = "macos")'.dependencies]
t3dd_gpu = { path = "../t3dd_gpu", features = ["metal-capture"] }
```

The check reads `cfg(unix)`, `cfg(windows)`, `cfg(target_vendor = "apple")` (macOS),
`cfg(target_os = "…")`, `cfg(any(…))` of these, and the target of each system. A
`target_os` other than `macos`, `linux` or `windows`, `ios` or `android`, names none of
the three systems. Any other condition, `not(…)`, `all(…)` or another key among them,
counts as every system.

## List the features of a system: `features-list`

```
cargo xtask features-list
cargo xtask features-list --platform linux
```

It prints one argument, `--features=<crate>/<feature>,…`: every feature of the workspace,
but those tied to other systems and those that turn such a feature on. With no platform,
it lists those of the system it runs on. When the workspace has no feature, it prints an
empty line. The steps of `tools/check.sh` that built with `--all-features` pass this
argument instead.

## Compile for other targets: `target-check`

```
cargo xtask target-check socle
cargo xtask target-check web
```

| Selection | What it does |
|-----------|--------------|
| `socle` | compiles the crates of `kind = "socle"` for `aarch64-apple-ios` and `aarch64-linux-android`, without linking |
| `web` | compiles the crates marked `web-target = true` in `[package.metadata.t3dd]` for `wasm32-unknown-unknown`, then analyses them with the configuration of `tools/clippy-web/`, which refuses what compiles for the web and fails when it runs: the clock and the date of the standard library, its threads, its files, its processes, its sockets and the resolution of a name into addresses, the directories and the executable of its environment |

This is the command `dev.target.check`, with its argument `selection`, written for now as
`cargo xtask target-check <selection>`.

The targets must be installed. They are not installed by the tooling; only the CI installs
them. A target that is missing is said before anything is compiled, with the command
that installs it, and the command fails. When no crate is selected, the command says so
and succeeds. A refusal names the step that refused: `check`, the compilation, or
`clippy`, the analysis for the web.

The phone targets are compiled without linking, but a build script of the foundation
compiles C: `t3dd_collections` depends on `t3dd_alloc`, whose allocator, mimalloc, is
written in C. For iOS, the compiler of Apple's kit serves. For Android, the C compiler and
the archiver of the Android kit must be named by two variables:

| Variable | What it names |
|----------|---------------|
| `CC_aarch64_linux_android` | the clang of the Android kit for the target: `<kit>/toolchains/llvm/prebuilt/<host>/bin/aarch64-linux-android<API level>-clang` |
| `AR_aarch64_linux_android` | its archiver: `<kit>/toolchains/llvm/prebuilt/<host>/bin/llvm-ar` |

When one of them is not set, `target-check socle` stops before it compiles anything,
names both, and fails (`c_compiler_missing`), instead of a build script failing in the
middle of the compilation. The CI sets them from the Android kit its macOS runner holds,
for API level 21.

## Run every check: `tools/check.sh`

```
tools/check.sh
```

One script runs every check of the workspace. Run it before you hand work over. A failed
step does not stop the others: the script runs them all, prints `== <step>: passed` or
`== <step>: FAILED` for each, and lists the failed steps at the end.

| Exit status | Meaning |
|-------------|---------|
| `0` | every step that ran passed |
| `1` | at least one step failed |
| `2` | the command line was not understood, for instance a step that does not exist |

Warnings are refused. The script sets `CARGO_BUILD_WARNINGS=deny`, so a warning from the
compiler, Clippy, the documentation tool or Cargo's own lints, such as an unused
dependency, fails its step.

### Default steps

Without an argument, the script runs these steps in this order:

| Step | What it checks | Command |
|------|----------------|---------|
| `fmt` | format of every crate | `cargo fmt --all --check` |
| `clippy` | lints, default features | `cargo clippy --workspace --all-targets` |
| `clippy-all-features` | lints, every feature permitted on this system on | `cargo clippy --workspace --all-targets $(cargo xtask features-list)` |
| `test` | tests, default features | `cargo test --workspace` |
| `test-all-features` | tests, every feature permitted on this system on, without `xtask` | `cargo test --workspace --exclude xtask $(cargo xtask features-list)` |
| `doc` | documentation of the workspace's crates, every feature permitted on this system on | `cargo doc --workspace --no-deps $(cargo xtask features-list)` |
| `profiling-full` | lints and tests of the profiler recording from the start: with every feature on, it records on demand | `cargo clippy --all-targets`, then `cargo test`, `--package t3dd_profiling --package p0-profilage --features p0-profilage/instrumentation`: the feature of the example turns on the profiler's, and runs the example's test of the exchange with a profiler |
| `conformity` | rules of the project, licences and sources included | `tools/check-conformite.sh` |
| `deny` | licences, sources and bans of the dependencies | `cargo deny check bans licenses sources` |
| `crate-graph` | the rules of the crate graph | `cargo xtask crate-graph` |
| `release` | the release profile compiles | `cargo build --workspace --release` |

`deny` needs `cargo-deny`. If it is missing, the step fails and prints the command that
installs the pinned version. To print that command:

```
tools/check.sh --cargo-deny-install
```

### Steps that run only when named

Six steps are left out of a plain run:

| Step | What it checks | Why it is left out |
|------|----------------|--------------------|
| `advisories` | security advisories and yanked releases: `cargo deny check advisories` | it reads live data through the network, so it can fail without any change in your tree |
| `build-time-tool` | the build-time tool works from end to end | it builds a copy of the workspace three times and holds the machine |
| `bench` | the projects under bench/, outside the workspace: `cargo xtask bench-check` (format, lints of their manifests, lints, tests, licences) | they are not in the workspace, and the loops of prep-maths need a link to the maths library of Trillion3D that only the bench command makes: a project without it is reported not verified and does not fail the step |
| `web-target` | `cargo xtask target-check web`, then the test that shows the analysis refuses a crate that reads the clock or a file | it needs the `wasm32-unknown-unknown` target, which only the CI installs |
| `mobile-targets` | `cargo xtask target-check socle`, then the test that shows the compilation refuses a call of one system left unguarded | it needs the phone targets, which only the CI installs, and the C compiler and archiver of the Android kit, named by `CC_aarch64_linux_android` and `AR_aarch64_linux_android`, which the CI sets: without them, the step says so and names both |
| `profiler-capture` | in a build of the example of P0 that records on demand, a capture by `tracy-capture` started once the run is under way receives `frame` zones, and fewer than the run had: what came before the capture is not kept | it needs `tracy-capture` and `tracy-csvexport` on the PATH, which the tooling does not install |

`build-time-tool` runs `cargo xtask build-time` once for each measure, with `--trials 1`.
Its results are not measures. It builds in `$T3DD_BUILD_TIME_TOOL_DIR/build` and writes
`$T3DD_BUILD_TIME_TOOL_DIR/results/<measure>.not-a-measure.json`. If the variable is not
set, the folder is `t3dd-build-time-tool` in the system's temporary folder. It runs the
three measures even when one fails, and says which ones failed and where their logs are.

### Choose steps

Name the steps you want. They run in the order given, and a named on-demand step runs too:

```
tools/check.sh fmt clippy
tools/check.sh advisories
tools/check.sh build-time-tool
tools/check.sh bench
tools/check.sh --help
```

`--help` lists every step with its command.

### In the CI

The CI calls this script one step at a time, so the command lines are written once. It
runs on a push to `main` and on a pull request.

| Steps | Where |
|-------|-------|
| `clippy`, `clippy-all-features`, `test`, `test-all-features`, `doc`, `profiling-full`, `release`, `build-time-tool` | macOS, Linux and Windows |
| `fmt`, `conformity`, `deny`, `crate-graph`, `advisories`, `web-target` | Linux |
| `mobile-targets` | macOS |

`advisories` runs in a job of its own, so a new advisory does not block the other steps.
`bench` does not run in the CI: it needs the machine of the maintainer. `profiler-capture` does
not run in the CI either: it needs the capture tools of Tracy.

## Good to know

- **A figure timed by the CI is not a measure.** The CI runs `build-time-tool` with one
  trial on shared machines, and it publishes no figure. Its result files say so in their
  names.
- **The result is complete only on macOS.** `machine.model`, `chip`, `memory_bytes`,
  `system_version`, `power_source`, `low_power_mode` and `energy_mode_setting`,
  `toolchain.linker` when it is the system's, `toolchain.c_compiler`, and `thermal_state`
  are filled on macOS only. The conditions of a series are read with tools of macOS too.
  On another system they are `null`.
- **The replay command is written for a POSIX shell.** On Windows, run it from Git Bash,
  or adapt the quoting to your shell.
- **A new run starts clean.** A measure deletes what a previous run of the same measure
  left in its directory, provided a measure created it.
- **Files git ignores are not in the copy.** What a fresh checkout does not hold is not
  built. A new untracked file that git does not ignore is copied.
- **A change the tool cannot see.** The tool tells what a build compiled from the files it
  rewrote. A build script that runs again without rewriting a file of its unit goes
  unseen.
- **The build directory must stay out of git.** Keep the default, or a directory git
  ignores.

# Workspace tools

Two tools help you work on the engine's own workspace: `cargo xtask`, which times builds
and checks the crate graph, and `tools/check.sh`, which runs every check of the workspace
in one go.

| Tool | What it is for |
|------|----------------|
| `cargo xtask build-time` | time a build of the workspace, three ways, and write a JSON result |
| `cargo xtask crate-graph` | check that the engine's crates stay layered and acyclic, and that nothing comes from outside the workspace |
| `tools/check.sh` | run every check of the workspace: format, lints, tests, documentation, rules, licences, crate graph, release build |

Run every command from the root of the workspace.

## `cargo xtask`

`xtask` is a small Rust crate of the workspace. It has no dependency. It is not built by a
plain `cargo build`, so it never takes part in the build it times.

```
cargo xtask help
cargo xtask build-time <cold|incremental|no-change> [options] [-- <cargo build arguments>]
cargo xtask crate-graph
```

Every command runs without interaction. The measures and the check answer in JSON on
standard output. The help is text. Progress, warnings and errors go to standard error.

| Exit status | Meaning |
|-------------|---------|
| `0` | success |
| `1` | the command ran and failed, or `crate-graph` found a violation |
| `2` | the command line was not understood |

`--help` and `-h` also print the help. They work as the first argument, after
`crate-graph`, and after the name of a measure.

## Time a build: `build-time`

`build-time` runs `cargo build` several times on a copy of the workspace and reports the
median time. It never builds in your working tree.

### The three measures

| Measure | What each trial times |
|---------|-----------------------|
| `cold` | a build that starts from an empty build directory |
| `incremental` | a build after a one-line change in a leaf crate |
| `no-change` | a build right after a build, with nothing changed |

```
cargo xtask build-time cold
cargo xtask build-time incremental
cargo xtask build-time no-change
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
| `--build-dir <DIR>` | where the measure copies and builds the workspace | `<target directory>/xtask/build-time` |
| `--keep-build-dir` | keep the directory of the measure when it ends | off |
| `--output <FILE>` | write the result to a file instead of standard output | standard output |

Notes on the options:

- Write an option as `--name value` or `--name=value`. A value that starts with `-` must
  use the second form: `--output --release` is read as a forgotten value.
- An option may be given once. A value may not be empty.
- `--modified-crate` and `--allow-dependents` are refused with `cold` and `no-change`.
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
   conditions as the next ones.
5. For `incremental`, it runs a second untimed build that adds a small function, the probe,
   to the modified crate. Before each trial, it changes the one line of that function.
   Every trial then times the same change.
6. It runs the trials. Before each one it sets the copy up, untimed: for `cold` it empties
   the build directory. Only the `cargo build` itself is on the clock.
7. After each trial it checks what the build compiled, untimed. See
   [What is checked after each trial](#what-is-checked-after-each-trial).
8. It reads the thermal state of the machine before the first trial and after the last.
9. It writes the result, then deletes its directory unless you passed `--keep-build-dir`.

The measured build is the one you would type, pointed at the copy:

```
cargo build --profile <profile> --manifest-path <copy>/Cargo.toml --target-dir <target> --config build.build-dir="<target>" <your cargo arguments>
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

A trial that does other work stops the measure and names the units. Nothing is published
from it.

### When a measure refuses to run

A measure stops with exit status `1` and tells you what to do. The refusals are:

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
| `--output` names a directory, no file, or a file inside the build directory | write the result elsewhere |
| the working tree holds an entry that is not a regular file, such as a link | the copy carries regular files only |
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

### The result: `t3dd.build-time.v1`

The result is one JSON document. A program that reads it should check `format` first.

The example below shows the shape only. Its values are placeholders, shortened, and not a
measure.

```json
{
  "format": "t3dd.build-time.v1",
  "measure": "incremental",
  "command": "cargo xtask build-time incremental --trials=5 --profile=dev --modified-crate=t3dd_engine --build-dir=target/xtask/build-time",
  "measured_command": "cargo build --profile dev --manifest-path ... --target-dir ... --config ...",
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
    "linker": "...", "c_compiler": "..."
  },
  "environment": { "CARGO_HOME": "<default>" },
  "cargo_configuration_files": [
    { "path": ".cargo/config.toml", "in_commit": true, "fingerprint": "fnv1a-64:0000000000000000" }
  ],
  "parameters": {
    "trials": 5, "profile": "dev",
    "modified_crate": "t3dd_engine", "modified_file": "...",
    "modified_crate_dependents": [], "allow_dependents": false,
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
| `format` | the name and version of the format: `t3dd.build-time.v1` |
| `measure` | `cold`, `incremental` or `no-change` |
| `command` | the command that asks for the same measure again, every option spelled out, written as `cargo xtask ...`. The output file is left out. See [Replay a measure](#replay-a-measure) |
| `measured_command` | the `cargo build` command that was timed |
| `paths_relative_to` | what the paths of the result are relative to: `workspace root` |
| `date` | when the measure started, in UTC, ISO 8601 |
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
compiler's version, `host` its host target and `llvm` its LLVM version. `linker` and
`c_compiler` are the first line of the version of the system linker and of the system C
compiler. A fact that cannot be read is `null`, never guessed.

`parameters`:

| Field | Meaning |
|-------|---------|
| `trials`, `profile` | the options of the same names |
| `modified_crate`, `modified_file` | the crate modified and the source file that received the probe, relative to the workspace root. **`incremental` only** |
| `modified_crate_dependents` | the members that depend on the modified crate and that the build covers. **`incremental` only** |
| `allow_dependents` | the option of the same name. **`incremental` only** |
| `keep_build_directory` | the option of the same name |
| `build_directory` | the build directory, relative to the workspace root when it lies under it |
| `cargo_arguments` | the arguments given after `--` |

Each object of `trials`:

| Field | Meaning |
|-------|---------|
| `seconds` | the time of the build, to the microsecond |
| `compiled_units` | number of units the build compiled. For `cold`, it is every unit |
| `rebuilt_units` | the labels of the units the build compiled. Not written for `cold`. For `no-change` it is always empty |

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

The command is quoted for a POSIX shell.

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

Do not publish a figure whose result does not meet them.

## Check the crate graph: `crate-graph`

```
cargo xtask crate-graph
```

It checks that the engine's crates are layered and acyclic, and that nothing is taken from
outside the workspace. Dependencies of every kind are looked at, normal, build and
development: a test that reaches up one layer couples two crates as surely as the library
does.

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
  "layered_and_acyclic": true,
  "violations": [ { "kind": "...", "message": "..." } ]
}
```

This is the shape only; the numbers are placeholders.

| Field | Meaning |
|-------|---------|
| `members` | members of the workspace |
| `engine_crates` | members that are engine crates |
| `dependencies` | dependencies the members declare on one another |
| `layered_and_acyclic` | `true` when there is no violation |
| `violations` | one object per violation: its `kind` and a `message` that says what is wrong |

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

The command needs `Cargo.lock`, `tools/crates.tsv` and `docs/architecture/crates.md`. If
one is missing or cannot be read, the command fails with an error instead of reporting a
pass.

A crate replaced through the `paths` key of a Cargo configuration file is not seen.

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
| `clippy-all-features` | lints, every feature on | `cargo clippy --workspace --all-targets --all-features` |
| `test` | tests, default features | `cargo test --workspace` |
| `test-all-features` | tests, every feature on, without `xtask` | `cargo test --workspace --all-features --exclude xtask` |
| `doc` | documentation of the workspace's crates, every feature on | `cargo doc --workspace --no-deps --all-features` |
| `conformity` | rules of the project, licences and sources included | `tools/check-conformite.sh` |
| `deny` | licences, sources and bans of the dependencies | `cargo deny check bans licenses sources` |
| `crate-graph` | layers and cycles of the crate graph | `cargo xtask crate-graph` |
| `release` | the release profile compiles | `cargo build --workspace --release` |

`deny` needs `cargo-deny`. If it is missing, the step fails and prints the command that
installs the pinned version. To print that command:

```
tools/check.sh --cargo-deny-install
```

### Steps that run only when named

Three steps are left out of a plain run:

| Step | What it checks | Why it is left out |
|------|----------------|--------------------|
| `advisories` | security advisories and yanked releases: `cargo deny check advisories` | it reads live data through the network, so it can fail without any change in your tree |
| `build-time-tool` | the build-time tool works from end to end | it builds a copy of the workspace three times and holds the machine |
| `bench` | the projects under bench/, outside the workspace: format, lints, tests, and licences with the root deny.toml, the maths library of Trillion3D left out | they are not in the workspace, and the loops of prep-maths need a link to that library that only the bench command makes: a project without it is reported NOT VERIFIED and does not fail the step |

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
| `clippy`, `clippy-all-features`, `test`, `test-all-features`, `doc`, `release`, `build-time-tool` | macOS, Linux and Windows |
| `fmt`, `conformity`, `deny`, `crate-graph`, `advisories` | Linux |

`advisories` runs in a job of its own, so a new advisory does not block the other steps.
`bench` does not run in the CI: it needs the reference machine.

## Good to know

- **A figure timed by the CI is not a measure.** The CI runs `build-time-tool` with one
  trial on shared machines, and it publishes no figure. Its result files say so in their
  names.
- **The result is complete only on macOS.** `machine.model`, `chip`, `memory_bytes`,
  `system_version`, `power_source`, `low_power_mode` and `energy_mode_setting`,
  `toolchain.linker`, `toolchain.c_compiler`, and `thermal_state` are filled on macOS only.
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
